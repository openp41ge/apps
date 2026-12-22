//! A diagram (plans/2026-12-19-cards-schemas-topics.md, step 6): one of the library's documents, of
//! kind "diagram", written by the AI as data and drawn by the app (diagram.js), as SmartSpec's were.
//! Nothing about where things go is kept: the app lays each kind out itself. Six kinds (the user's
//! choices, 2026-12-22, from the wireframes): flow, sequence, mind map, timeline, tree and quadrant.
//! Each draft is kept as docs/<id>.diagram, which is JSON: { kind, <its own fields>, <its lists> },
//! each list's items with ids kept for good, so two drafts are compared item by item.
//!
//! It's read, not drawn by hand: changing it is the AI's, which writes its next draft, as with
//! Markdown and tables. `apply` makes its changes, all or none.
use serde_json::{json, Map, Value};

pub const EXT: &str = "diagram";
pub const MOST: usize = 2 << 20;
/// The most items a diagram holds, all its lists together.
const MOST_ITEMS: usize = 2000;

/// What a field holds.
#[derive(Clone, Copy)]
enum F {
  /// Words, needed or not, at most so many characters.
  Text(bool, usize),
  /// One of these, the first if it's left out.
  Pick(&'static [&'static str]),
  /// Another item's id, in that list, needed or not.
  Ref(&'static str, bool),
  /// Yes or no.
  Flag,
  /// From 0 to 1.
  Share,
}
struct List { name: &'static str, prefix: &'static str, fields: &'static [(&'static str, F)] }
struct Kind { name: &'static str, top: &'static [(&'static str, F)], lists: &'static [List] }

const LABEL: F = F::Text(true, 300);
const ABOUT: F = F::Text(false, 1000);
const KINDS: &[Kind] = &[
  Kind { name: "flow", top: &[], lists: &[
    List { name: "nodes", prefix: "n", fields: &[("label", LABEL), ("description", ABOUT), ("shape", F::Pick(&["step", "decision", "start", "end"]))] },
    List { name: "links", prefix: "l", fields: &[("from", F::Ref("nodes", true)), ("to", F::Ref("nodes", true)), ("label", F::Text(false, 120))] },
  ] },
  Kind { name: "sequence", top: &[], lists: &[
    List { name: "participants", prefix: "p", fields: &[("label", LABEL), ("role", F::Text(false, 40)), ("shape", F::Pick(&["system", "person"]))] },
    List { name: "messages", prefix: "m", fields: &[("from", F::Ref("participants", true)), ("to", F::Ref("participants", true)), ("label", LABEL), ("reply", F::Flag)] },
    List { name: "activations", prefix: "a", fields: &[("participant", F::Ref("participants", true)), ("from", F::Ref("messages", true)), ("to", F::Ref("messages", true))] },
  ] },
  Kind { name: "mindmap", top: &[("center", LABEL)], lists: &[
    List { name: "branches", prefix: "b", fields: &[("label", LABEL)] },
    List { name: "points", prefix: "t", fields: &[("branch", F::Ref("branches", true)), ("label", LABEL)] },
  ] },
  Kind { name: "timeline", top: &[], lists: &[
    List { name: "events", prefix: "e", fields: &[("when", F::Text(true, 60)), ("label", LABEL), ("description", ABOUT)] },
  ] },
  Kind { name: "tree", top: &[("subject", LABEL)], lists: &[
    List { name: "nodes", prefix: "n", fields: &[("parent", F::Ref("nodes", false)), ("label", LABEL)] },
  ] },
  Kind { name: "quadrant", top: &[("x_axis", F::Text(true, 120)), ("y_axis", F::Text(true, 120)), ("top_left", F::Text(false, 60)), ("top_right", F::Text(false, 60)),
    ("bottom_left", F::Text(false, 60)), ("bottom_right", F::Text(false, 60)), ("focus", F::Pick(&["", "top_left", "top_right", "bottom_left", "bottom_right"]))], lists: &[
    List { name: "points", prefix: "q", fields: &[("label", LABEL), ("x", F::Share), ("y", F::Share)] },
  ] },
];
pub const KIND_NAMES: [&str; 6] = ["flow", "sequence", "mindmap", "timeline", "tree", "quadrant"];

fn kind_of(d: &Value) -> Result<&'static Kind, String> {
  let name = d["kind"].as_str().unwrap_or("");
  KINDS.iter().find(|k| k.name == name).ok_or_else(|| format!("{} isn’t a kind of diagram: they’re {}", json!(name), KIND_NAMES.join(", ")))
}
fn list(d: &Value, what: &str) -> Vec<Value> { d[what].as_array().cloned().unwrap_or_default() }

/// An empty diagram of a kind.
pub fn empty(kind: &str) -> Result<Value, String> {
  let k = kind_of(&json!({ "kind": kind }))?;
  let mut d = json!({ "kind": kind });
  for l in k.lists { d[l.name] = json!([]); }
  Ok(d)
}
/// A diagram as it's kept, or why it isn't one.
pub fn parse(text: &str) -> Result<Value, String> {
  let d: Value = serde_json::from_str(text).map_err(|_| "it isn’t a diagram")?;
  kind_of(&d).map_err(|_| "it isn’t a diagram")?;
  Ok(d)
}
pub fn to_text(d: &Value) -> Result<String, String> {
  let text = serde_json::to_string_pretty(d).map_err(|e| e.to_string())?;
  if text.len() > MOST { return Err("that’s too big to keep".into()); }
  Ok(text + "\n")
}

/// The next id of a list, after every one there's been: n1, n2… (`last` keeps the highest of each,
/// so an id that's gone is never given again).
fn next_id(d: &Value, prefix: &str) -> String {
  let mut most = d["last"][prefix].as_u64().unwrap_or(0);
  if let Ok(k) = kind_of(d) { for l in k.lists.iter().filter(|l| l.prefix == prefix) { for x in list(d, l.name) { if let Some(n) = x["id"].as_str().and_then(|i| i.strip_prefix(prefix)).and_then(|n| n.parse::<u64>().ok()) { most = most.max(n); } } } }
  format!("{prefix}{}", most + 1)
}
fn remember_id(d: &mut Value, prefix: &str, id: &str) {
  if let Some(n) = id.strip_prefix(prefix).and_then(|n| n.parse::<u64>().ok()) {
    if !d["last"].is_object() { d["last"] = json!({}); }
    if d["last"][prefix].as_u64().unwrap_or(0) < n { d["last"][prefix] = n.into(); }
  }
}
/// Where an item is: its list, and its place in it.
fn find(d: &Value, id: &str) -> Option<(&'static str, usize)> {
  let k = kind_of(d).ok()?;
  k.lists.iter().find_map(|l| list(d, l.name).iter().position(|x| x["id"] == id).map(|i| (l.name, i)))
}
fn spec(k: &'static Kind, name: &str) -> Result<&'static List, String> {
  k.lists.iter().find(|l| l.name == name).ok_or_else(|| format!("a {} diagram has no list {}: its lists are {}", k.name, json!(name), k.lists.iter().map(|l| l.name).collect::<Vec<_>>().join(", ")))
}
/// A field's value, cleaned, or why it can't be; null takes an optional one out.
fn value_of(key: &str, f: F, v: &Value) -> Result<Value, String> {
  match f {
    F::Text(need, most) => match v {
      Value::Null => if need { Err(format!("{key} is needed")) } else { Ok(Value::Null) },
      Value::String(s) => {
        let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.is_empty() { return if need { Err(format!("{key} is needed")) } else { Ok(Value::Null) }; }
        if s.chars().count() > most { return Err(format!("{key} is {} characters at most", most)); }
        Ok(s.into())
      }
      Value::Number(n) => Ok(n.to_string().into()),
      _ => Err(format!("{key} should be words")),
    },
    F::Pick(options) => match v.as_str() {
      None if v.is_null() => Ok(Value::Null),
      Some(s) if options.contains(&s) => Ok(if s.is_empty() || s == options[0] { Value::Null } else { s.into() }),
      _ => Err(format!("{key} is one of {}", options.iter().filter(|o| !o.is_empty()).copied().collect::<Vec<_>>().join(", "))),
    },
    F::Ref(_, need) => match v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
      Some(s) => Ok(s.into()),
      None if v.is_null() || v == "" => if need { Err(format!("{key} is needed: an item’s id")) } else { Ok(Value::Null) },
      None => Err(format!("{key} should be an item’s id")),
    },
    F::Flag => match v { Value::Null | Value::Bool(false) => Ok(Value::Null), Value::Bool(true) => Ok(true.into()), _ => Err(format!("{key} should be true or false")) },
    F::Share => match v.as_f64() { Some(n) if (0.0..=1.0).contains(&n) => Ok(json!((n * 1000.0).round() / 1000.0)), _ => Err(format!("{key} should be a number from 0 to 1")) },
  }
}
/// Fields set on an item (or the diagram's own), checked; others it doesn't have are refused.
fn set_fields(on: &mut Value, fields: &[(&str, F)], given: &Map<String, Value>, what: &str) -> Result<(), String> {
  for (key, v) in given {
    if key == "id" { continue; }
    let Some((_, f)) = fields.iter().find(|(k, _)| k == key) else {
      return Err(format!("{what} has no {}: {}", json!(key), if fields.is_empty() { "nothing to set".into() } else { format!("it has {}", fields.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")) }));
    };
    let v = value_of(key, *f, v)?;
    if v.is_null() { on.as_object_mut().unwrap().remove(key); } else { on[key.as_str()] = v; }
  }
  Ok(())
}
/// Where in a list something goes: after an item, before one, or at the end.
fn place_in(d: &Value, name: &str, c: &Value) -> Result<usize, String> {
  let items = list(d, name);
  let at = |key: &str| -> Result<Option<usize>, String> {
    let Some(id) = c[key].as_str().filter(|s| !s.is_empty()) else { return Ok(None) };
    items.iter().position(|x| x["id"] == id).map(Some).ok_or_else(|| format!("{key}: there’s no {id} in {name}"))
  };
  Ok(match (at("after")?, at("before")?) { (Some(i), _) => i + 1, (None, Some(i)) => i, _ => items.len() })
}
/// Takes out an item, and what can't be without it: a flow's links to a node, a sequence's messages
/// to a participant and the bars they begin or end, a mind map's points of a branch, a tree's
/// points under one.
fn remove(d: &mut Value, id: &str) {
  let Some((name, i)) = find(d, id) else { return };
  d[name].as_array_mut().unwrap().remove(i);
  let Ok(k) = kind_of(d) else { return };
  let mut gone = Vec::new();
  for l in k.lists {
    for x in list(d, l.name) {
      if l.fields.iter().any(|(key, f)| matches!(f, F::Ref(to, _) if *to == name) && x[*key] == id) { gone.push(x["id"].as_str().unwrap_or("").to_string()); }
    }
  }
  for g in gone { remove(d, &g); }
}
/// Everything that must hold of a whole diagram: what's needed is there, ids are unique and what
/// refers to another item finds it.
fn check(d: &Value) -> Result<(), String> {
  let k = kind_of(d)?;
  let mut seen = std::collections::HashSet::new();
  let mut count = 0;
  for (key, f) in k.top { value_of(key, *f, &d[*key])?; }
  for l in k.lists {
    for x in list(d, l.name) {
      count += 1;
      let id = x["id"].as_str().unwrap_or("");
      if !plain_id(id) { return Err(format!("an item of {} has no id", l.name)); }
      if !seen.insert(id.to_string()) { return Err(format!("{id} is the id of two items")); }
      for (key, f) in l.fields {
        value_of(key, *f, &x[*key]).map_err(|e| format!("{id}: {e}"))?;
        if let (F::Ref(to, _), Some(r)) = (f, x[*key].as_str()) {
          if !list(d, to).iter().any(|y| y["id"] == r) { return Err(format!("{id}: {key} {r} isn’t one of the {to}")); }
        }
      }
    }
  }
  if count > MOST_ITEMS { return Err(format!("a diagram holds {MOST_ITEMS} things at most")); }
  match k.name {
    "tree" => {
      // (A point never under itself.)
      let nodes = list(d, "nodes");
      for n in &nodes {
        let mut at = n.clone();
        for _ in 0..=nodes.len() {
          let Some(p) = at["parent"].as_str() else { break };
          if p == n["id"] { return Err(format!("{} would be under itself", n["id"].as_str().unwrap_or(""))); }
          at = nodes.iter().find(|x| x["id"] == p).cloned().unwrap_or(Value::Null);
        }
      }
    }
    "sequence" => {
      let messages = list(d, "messages");
      let at = |id: &Value| messages.iter().position(|m| m["id"] == *id);
      for a in list(d, "activations") {
        if at(&a["from"]) > at(&a["to"]) { return Err(format!("{}: its from message comes after its to", a["id"].as_str().unwrap_or(""))); }
      }
    }
    _ => {}
  }
  Ok(())
}
fn plain_id(id: &str) -> bool { !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') }
/// An item added to a list: its id the one given, if it's new, so later changes and items can refer
/// to it, or the next.
fn add(d: &mut Value, l: &List, item: &Value, at: usize) -> Result<String, String> {
  let given = item.as_object().ok_or("an item should be an object of its fields")?;
  let id = match given.get("id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
    Some(id) if !plain_id(id) => return Err(format!("{} isn’t an id: letters, numbers, - and _", json!(id))),
    Some(id) if find(d, id).is_some() => return Err(format!("there’s already an item {id}")),
    Some(id) => id.to_string(),
    None => next_id(d, l.prefix),
  };
  let mut new = json!({ "id": id });
  set_fields(&mut new, l.fields, given, &format!("an item of {}", l.name))?;
  remember_id(d, l.prefix, &id);
  if !d[l.name].is_array() { d[l.name] = json!([]); }
  d[l.name].as_array_mut().unwrap().insert(at, new);
  Ok(id)
}

/// A diagram made whole, as the AI gives it: its kind, its own fields and its lists, items with or
/// without ids.
pub fn make(given: &Value) -> Result<Value, String> {
  let k = kind_of(given)?;
  let mut d = empty(k.name)?;
  let top: Map<String, Value> = given.as_object().into_iter().flatten().filter(|(key, _)| key.as_str() != "kind" && !k.lists.iter().any(|l| l.name == key.as_str())).map(|(a, b)| (a.clone(), b.clone())).collect();
  set_fields(&mut d, k.top, &top, &format!("a {} diagram", k.name))?;
  // (Items with ids first, so the rest are given ids after theirs.)
  for l in k.lists {
    for item in list(given, l.name) { let at = list(&d, l.name).len(); add(&mut d, l, &item, at).map_err(|e| format!("{}: {e}", l.name))?; }
  }
  check(&d)?;
  to_text(&d)?;
  Ok(d)
}

/// Changes made, in order, all or none: { do: add, list, item, after or before }, { do: set, id (none
/// for the diagram's own fields), fields }, { do: remove, id }, { do: move, id, after or before }.
/// Gives it changed, and the ids of what was added.
pub fn apply(d: &Value, changes: &[Value]) -> Result<(Value, Vec<String>), String> {
  if changes.is_empty() { return Err("“changes” should say what to change".into()); }
  let k = kind_of(d)?;
  let mut d = d.clone();
  let mut added = Vec::new();
  for (n, c) in changes.iter().enumerate() {
    let fail = |e: String| format!("change {} ({}): {e}. Nothing was changed", n + 1, c["do"].as_str().unwrap_or("?"));
    (|| -> Result<(), String> {
      let id = c["id"].as_str().map(str::trim).filter(|s| !s.is_empty());
      let item_at = |d: &Value| -> Result<(&'static str, usize), String> { let id = id.ok_or("id is needed")?; find(d, id).ok_or_else(|| format!("there’s no {id}")) };
      match c["do"].as_str().unwrap_or("") {
        "add" => {
          let l = spec(k, c["list"].as_str().unwrap_or(""))?;
          let at = place_in(&d, l.name, c)?;
          added.push(add(&mut d, l, &c["item"], at)?);
        }
        "set" => {
          let fields = c["fields"].as_object().ok_or("fields should be an object of what to set")?;
          match id {
            None => set_fields(&mut d, k.top, fields, &format!("a {} diagram", k.name))?,
            Some(_) => {
              let (name, i) = item_at(&d)?;
              let l = spec(k, name)?;
              let mut item = d[name][i].clone();
              set_fields(&mut item, l.fields, fields, id.unwrap_or(""))?;
              d[name][i] = item;
            }
          }
        }
        "remove" => { item_at(&d)?; remove(&mut d, id.unwrap_or("")); }
        "move" => {
          let (name, i) = item_at(&d)?;
          if c["after"] == c["id"] || c["before"] == c["id"] { return Err("an item can’t go beside itself".into()); }
          let item = d[name].as_array_mut().unwrap().remove(i);
          match place_in(&d, name, c) { Ok(at) => d[name].as_array_mut().unwrap().insert(at, item), Err(e) => return Err(e) }
        }
        other => return Err(format!("{} isn’t a change: they’re add, set, remove and move", json!(other))),
      }
      Ok(())
    })().map_err(fail)?;
  }
  check(&d).map_err(|e| format!("{e}. Nothing was changed"))?;
  to_text(&d)?;
  Ok((d, added))
}

/// A diagram as the AI reads it: what each of its kind's fields are, then it, as JSON.
pub fn describe(d: &Value) -> String {
  let Ok(k) = kind_of(d) else { return "It isn’t a diagram.".into() };
  let mut shown = d.clone();
  if let Some(o) = shown.as_object_mut() { o.remove("last"); }
  format!("A {} diagram. {}\n\n{}", k.name, fields_of(k), serde_json::to_string_pretty(&shown).unwrap_or_default())
}
/// What a kind's fields and lists are, for the AI.
fn fields_of(k: &Kind) -> String {
  let field = |(key, f): &(&str, F)| match f {
    F::Text(true, _) => key.to_string(),
    F::Text(false, _) => format!("{key}?"),
    F::Pick(o) => format!("{key}? ({})", o.iter().filter(|o| !o.is_empty()).copied().collect::<Vec<_>>().join(" | ")),
    F::Ref(to, need) => format!("{key}{} (an id of {to})", if *need { "" } else { "?" }),
    F::Flag => format!("{key}? (true or false)"),
    F::Share => format!("{key} (0 to 1)"),
  };
  let mut out = String::new();
  if !k.top.is_empty() { out += &format!("Its own fields: {}. ", k.top.iter().map(field).collect::<Vec<_>>().join(", ")); }
  out + &format!("Its lists, each item with an id: {}.", k.lists.iter().map(|l| format!("{} {{ {} }}", l.name, l.fields.iter().map(field).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("; "))
}
/// What each kind is for, and how it's drawn, for the AI's tools.
pub fn kinds_told() -> String {
  let what = |name: &str| match name {
    "flow" => "steps and decisions in order, top to bottom on an even grid; a link back to an earlier node is drawn dashed, as going back. The first node is its start",
    "sequence" => "participants side by side and the messages between them in order, one row each, numbered; reply: true draws a message as an answer; an activation is a participant busy from one message to another",
    "mindmap" => "a center with branches around it, each its own colour, and the points of each branch",
    "timeline" => "events along a line in the order given; when is a date as 2027-01-04 (or with a time, 2027-01-04T10:00), or words such as Week 2",
    "tree" => "a subject broken down: its parts are the nodes with no parent, each with the nodes under it, to any depth, in the order given",
    "quadrant" => "points placed on two scales, x left to right and y bottom to top, each from 0 to 1, with a name for each quarter; focus shades one, as where to start",
    _ => "",
  };
  KINDS.iter().map(|k| format!("- {}: {}. {}", k.name, what(k.name), fields_of(k))).collect::<Vec<_>>().join("\n")
}
/// The web addresses in a diagram's words.
pub fn words(d: &Value) -> String {
  fn all(v: &Value, out: &mut Vec<String>) { match v { Value::String(s) => out.push(s.clone()), Value::Array(a) => a.iter().for_each(|x| all(x, out)), Value::Object(o) => o.values().for_each(|x| all(x, out)), _ => {} } }
  let mut out = Vec::new();
  all(d, &mut out);
  out.join("\n")
}
/// How big it is, in a few words: "a flow diagram, 8 nodes and 9 links".
pub fn size(d: &Value) -> String {
  let Ok(k) = kind_of(d) else { return "a diagram".into() };
  let name = match k.name { "mindmap" => "mind map", "flow" => "flow diagram", "sequence" => "sequence diagram", n => n };
  format!("a {name}, {}", k.lists.iter().map(|l| { let n = list(d, l.name).len(); format!("{n} {}", if n != 1 { l.name } else if l.name.ends_with("ches") { l.name.trim_end_matches("es") } else { l.name.trim_end_matches('s') }) }).collect::<Vec<_>>().join(" and "))
}

#[cfg(test)]
mod tests {
  use super::*;
  fn flow() -> Value {
    make(&json!({ "kind": "flow", "nodes": [
      { "id": "start", "label": "Start", "shape": "start" }, { "label": "Enter email", "description": "Checks it’s an address" },
      { "label": "Known account?", "shape": "decision" } ], "links": [{ "from": "start", "to": "n1" }, { "from": "n1", "to": "n2" }] })).unwrap()
  }
  #[test]
  fn a_diagram_is_made_with_ids() {
    let d = flow();
    let ids: Vec<_> = list(&d, "nodes").iter().map(|n| n["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids, ["start", "n1", "n2"]);
    assert_eq!(d["nodes"][0]["shape"], "start");
    assert!(d["nodes"][1]["shape"].is_null()); // (a step, as it's the first)
    assert_eq!(list(&d, "links").len(), 2);
    assert!(make(&json!({ "kind": "flow", "nodes": [{ "label": "A" }], "links": [{ "from": "n1", "to": "n9" }] })).is_err());
    assert!(make(&json!({ "kind": "pie" })).is_err());
    assert!(make(&json!({ "kind": "mindmap", "branches": [] })).is_err()); // (a center is needed)
  }
  #[test]
  fn changes_are_all_or_none() {
    let d = flow();
    let (next, added) = apply(&d, &[
      json!({ "do": "add", "list": "nodes", "item": { "id": "code", "label": "Send a code" }, "after": "n2" }),
      json!({ "do": "add", "list": "links", "item": { "from": "n2", "to": "code", "label": "yes" } }),
      json!({ "do": "set", "id": "n1", "fields": { "description": null, "label": "Enter your email" } }),
    ]).unwrap();
    assert_eq!(added, ["code", "l3"]);
    assert_eq!(next["nodes"][3]["id"], "code");
    assert_eq!(next["nodes"][1]["label"], "Enter your email");
    assert!(next["nodes"][1]["description"].is_null());
    let wrong = apply(&d, &[json!({ "do": "remove", "id": "n1" }), json!({ "do": "set", "id": "n9", "fields": {} })]).unwrap_err();
    assert!(wrong.contains("Nothing was changed"), "{wrong}");
    assert!(apply(&d, &[json!({ "do": "set", "id": "n1", "fields": { "colour": "red" } })]).is_err());
    assert!(apply(&d, &[json!({ "do": "set", "id": "n1", "fields": { "shape": "circle" } })]).is_err());
  }
  #[test]
  fn what_needs_an_item_goes_with_it() {
    let (next, _) = apply(&flow(), &[json!({ "do": "remove", "id": "n1" })]).unwrap();
    assert!(list(&next, "links").is_empty());
    // (And its id is never given again.)
    let (again, added) = apply(&next, &[json!({ "do": "add", "list": "nodes", "item": { "label": "Again" } })]).unwrap();
    assert_eq!(added, ["n3"]);
    let t = make(&json!({ "kind": "tree", "subject": "The interview", "nodes": [{ "id": "a", "label": "Before" }, { "id": "b", "parent": "a", "label": "Research" }, { "parent": "b", "label": "News" }] })).unwrap();
    let (cut, _) = apply(&t, &[json!({ "do": "remove", "id": "a" })]).unwrap();
    assert!(list(&cut, "nodes").is_empty());
    assert!(apply(&t, &[json!({ "do": "set", "id": "a", "fields": { "parent": "b" } })]).is_err());
    assert!(again["last"]["n"].as_u64() == Some(3));
  }
  #[test]
  fn items_move_and_sequences_hold() {
    let s = make(&json!({ "kind": "sequence", "participants": [{ "id": "you", "label": "You", "shape": "person" }, { "id": "app", "label": "openp41ge" }],
      "messages": [{ "id": "ask", "from": "you", "to": "app", "label": "Asks" }, { "id": "show", "from": "app", "to": "you", "label": "Shows", "reply": true }],
      "activations": [{ "participant": "app", "from": "ask", "to": "show" }] })).unwrap();
    assert!(apply(&s, &[json!({ "do": "move", "id": "show", "before": "ask" })]).is_err()); // (its activation would end before it begins)
    let (moved, _) = apply(&s, &[json!({ "do": "remove", "id": "a1" }), json!({ "do": "move", "id": "show", "before": "ask" })]).unwrap();
    assert_eq!(moved["messages"][0]["id"], "show");
    let (gone, _) = apply(&s, &[json!({ "do": "remove", "id": "app" })]).unwrap();
    assert!(list(&gone, "messages").is_empty() && list(&gone, "activations").is_empty());
  }
  #[test]
  fn a_quadrant_is_placed_and_read() {
    let q = make(&json!({ "kind": "quadrant", "x_axis": "How likely it’s asked", "y_axis": "How ready I am", "focus": "bottom_right", "points": [{ "label": "Why us?", "x": 0.7, "y": 0.3 }] })).unwrap();
    assert!(apply(&q, &[json!({ "do": "set", "id": "q1", "fields": { "x": 1.4 } })]).is_err());
    let (set, _) = apply(&q, &[json!({ "do": "set", "fields": { "top_left": "Keep it there" } })]).unwrap();
    assert_eq!(set["top_left"], "Keep it there");
    let told = describe(&set);
    assert!(told.starts_with("A quadrant diagram.") && told.contains("\"q1\"") && !told.contains("\"last\""), "{told}");
    assert_eq!(size(&set), "a quadrant, 1 point");
    assert!(parse(&to_text(&set).unwrap()).is_ok());
    assert!(parse("{\"columns\": []}").is_err());
  }
}
