//! A code card (the user's design, 2026-12-23, from the wireframes they approved that day): a
//! description of code in a repository the user downloaded (repo.rs), at one commit, written by the
//! AI and kept as one of the library's documents, of kind "code", docs/<id>.code, JSON:
//!
//!   { repo, commit, kind, start, flows, parts: [{ file, from, to, title, explain, flows, via }] }
//!
//! (`via`, for what runs: how each part is reached from the one before, checked against the code
//! when it's written: flow.rs.)
//!
//! Its kind is the AI's choice, not a switch (the user's, 2026-12-23): a **map** of one file, every
//! part of it in the file's order, each in the flows through the file it's part of (`flows`, their
//! names, and each part's, by number); or **order**, what runs from a starting point (`start`, in
//! words), part by part in the order it runs, in one file or across several. A part is a range of a
//! file's lines, with a title and what it does in a sentence. The card's columns, one a file, and how
//! a part says where it came from, are worked out by the card (code.js).
//!
//! It's read, not changed by hand: the AI makes one, which says what the code was at its commit, and
//! later commits are forgotten (the user's choice, 2026-12-23).
use serde_json::{json, Value};

pub const EXT: &str = "code";
pub const MOST: usize = 1 << 20;
/// The most parts and flows a card holds.
const MOST_PARTS: usize = 120;
const MOST_FLOWS: usize = 8;
pub const KINDS: [&str; 2] = ["map", "order"];
/// What a card's made to: what the AI's asked for and its card checked against, one more each time
/// that changes, kept on each card (`format`, with `app`, the version that made it), so a card made
/// before can say it may be missing what's come since (the user's ask, 2026-12-28). 1: none said;
/// 2: forks, and other ways followed or said why not.
pub const FORMAT: u64 = 2;

fn words(v: &Value, key: &str, need: bool, most: usize) -> Result<Option<String>, String> {
  let s: String = v[key].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
  if s.is_empty() { return if need { Err(format!("{key} is needed")) } else { Ok(None) }; }
  if s.chars().count() > most { return Err(format!("{key} is {most} characters at most")); }
  Ok(Some(s))
}

/// A code card from what the AI gave, checked against the repository at the commit (`lines`: how
/// many lines a file has there, or why it can't be read).
pub fn make(given: &Value, repo: &str, commit: &str, text_of: &dyn Fn(&str) -> Result<String, String>) -> Result<Value, String> {
  let kind = given["kind"].as_str().unwrap_or("");
  if !KINDS.contains(&kind) { return Err("kind is map (what each part of one file is for) or order (what runs, in order, from a starting point)".into()); }
  let flows: Vec<String> = match given["flows"].as_array() {
    None => vec![],
    Some(all) => all.iter().map(|f| f.as_str().or(f["name"].as_str()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")).collect(),
  };
  if flows.iter().any(|f| f.is_empty() || f.chars().count() > 60) { return Err("each flow is named, in a few words".into()); }
  if flows.len() > MOST_FLOWS { return Err(format!("{MOST_FLOWS} flows at most: name the main ones")); }
  if kind == "order" && !flows.is_empty() { return Err("flows are for a map: what runs, in order, is one flow already".into()); }
  let given_parts = given["parts"].as_array().filter(|p| !p.is_empty()).ok_or("parts is needed: a part at least")?;
  if given_parts.len() > MOST_PARTS { return Err(format!("{MOST_PARTS} parts at most")); }
  let mut counted: Vec<(String, u64)> = Vec::new();
  let mut texts: std::collections::HashMap<String, String> = std::collections::HashMap::new();
  // One part, checked: `n`, how it's named in what's said back ("part 3", or a branch's).
  let mut one = |p: &Value, name: &str| -> Result<Value, String> {
    let say = |e: String| format!("{name}: {e}");
    let file = crate::repo::plain_path(p["file"].as_str().unwrap_or("")).map_err(say)?;
    let total = match counted.iter().find(|c| c.0 == file) { Some(c) => c.1, None => { let text = text_of(&file).map_err(say)?; let t = text.lines().count() as u64; counted.push((file.clone(), t)); texts.insert(file.clone(), text); t } };
    let (from, to) = (p["from"].as_u64().unwrap_or(0), p["to"].as_u64().unwrap_or(0));
    if from < 1 || to < from { return Err(say("from and to are its first and last lines, from 1".into())); }
    if to > total { return Err(say(format!("{file} has {total} lines"))); }
    let title = words(p, "title", true, 80).map_err(say)?.unwrap();
    let explain = words(p, "explain", true, 240).map_err(say)?.unwrap();
    let mut its = Vec::new();
    for f in p["flows"].as_array().into_iter().flatten() {
      let name = f.as_str().unwrap_or("").trim();
      let i = flows.iter().position(|x| x.eq_ignore_ascii_case(name)).ok_or_else(|| say(format!("{} isn’t one of the flows", json!(name))))?;
      if !its.contains(&i) { its.push(i); }
    }
    its.sort();
    let mut part = json!({ "file": file, "from": from, "to": to, "title": title, "explain": explain, "flows": its });
    if !p["via"].is_null() { part["via"] = p["via"].clone(); }
    Ok(part)
  };
  let mut parts = Vec::new();
  for (n, p) in given_parts.iter().enumerate() {
    let mut part = one(p, &format!("part {}", n + 1))?;
    // (Where what runs can go more than one way, the other ways, each its own parts, for the card's
    // switch: the user's ask, 2026-12-28. One level: no fork inside a branch.)
    if !p["fork"].is_null() {
      if kind != "order" { return Err(format!("part {}: a fork is for order", n + 1)); }
      let f = &p["fork"];
      let say = |e: &str| format!("part {}'s fork: {e}", n + 1);
      let line = f["line"].as_u64().filter(|&l| l >= part["from"].as_u64().unwrap_or(0) && l <= part["to"].as_u64().unwrap_or(0)).ok_or_else(|| say("line is where it branches (the if, switch or try), one of this part's lines"))?;
      let taken = words(f, "taken", true, 60).map_err(|e| say(&e))?.unwrap();
      let count = f["count"].as_u64().filter(|&c| c >= 1 && n + (c as usize) < given_parts.len()).ok_or_else(|| say("count is how many of the parts after this one are the branch taken, at least 1"))?;
      let others = f["others"].as_array().filter(|o| !o.is_empty() && o.len() <= 3).ok_or_else(|| say("others is the other ways it goes, one to three, each {when, parts}"))?;
      let mut theirs = Vec::new();
      for (k, o) in others.iter().enumerate() {
        let when = words(o, "when", true, 60).map_err(|e| say(&e))?.unwrap();
        let ps = o["parts"].as_array().filter(|ps| !ps.is_empty() && ps.len() <= 30).ok_or_else(|| say(&format!("branch {}: parts is needed, 30 at most", json!(when))))?;
        let mut made = Vec::new();
        for (m, q) in ps.iter().enumerate() {
          if !q["fork"].is_null() { return Err(say("a branch has no fork of its own")); }
          made.push(one(q, &format!("part {}'s branch {} part {}", n + 1, json!(when), m + 1))?);
        }
        let _ = k;
        theirs.push(json!({ "when": when, "parts": made }));
      }
      part["fork"] = json!({ "line": line, "taken": taken, "count": count, "others": theirs });
    }
    parts.push(part);
  }
  if parts.iter().map(|p| 1 + p["fork"]["others"].as_array().map_or(0, |o| o.iter().map(|b| b["parts"].as_array().map_or(0, Vec::len)).sum())).sum::<usize>() > MOST_PARTS { return Err(format!("{MOST_PARTS} parts at most, the branches' too")); }
  // What runs: each part's way there, checked against the code (flow.rs), and kept as checked; each
  // branch checked as running that way, from the start to the end.
  if kind == "order" {
    let files: std::collections::HashMap<String, crate::flow::File> = texts.iter().map(|(f, t)| (f.clone(), crate::flow::File::new(f, t))).collect();
    // (Each way from the parts as given: what checking gives back is said differently.)
    let given_parts = parts.clone();
    let main = with_branch_vias(&parts, None);
    let vias = crate::flow::check(&main, &files)?;
    for (p, v) in parts.iter_mut().zip(vias) { if v.is_null() { p.as_object_mut().map(|o| o.remove("via")); } else { p["via"] = v; } }
    for i in 0..parts.len() {
      let Some(others) = parts[i]["fork"]["others"].as_array().cloned() else { continue };
      let count = parts[i]["fork"]["count"].as_u64().unwrap_or(1) as usize;
      for (k, o) in others.iter().enumerate() {
        let theirs: Vec<Value> = o["parts"].as_array().cloned().unwrap_or_default();
        let mut seq: Vec<Value> = given_parts[..=i].to_vec();
        seq.extend(theirs.iter().cloned());
        seq.extend(given_parts[i + 1 + count..].iter().cloned());
        let seq = with_branch_vias(&seq, Some((i, theirs.len(), o["when"].as_str().unwrap_or(""))));
        let vias = crate::flow::check(&seq, &files).map_err(|e| format!("going the way {} (part {}'s fork): {e}", json!(o["when"]), i + 1))?;
        for (m, v) in vias[i + 1..i + 1 + theirs.len()].iter().enumerate() { parts[i]["fork"]["others"][k]["parts"][m]["via"] = v.clone(); }
      }
    }
    // (Every other way what runs could go, in the functions it runs through, followed or said why
    // not: what the AI's told, so it's thought of, the user's ask, 2026-12-28.)
    let skipped: Vec<(String, u64)> = given["skipped"].as_array().into_iter().flatten().filter_map(|s| Some((crate::repo::plain_path(s["file"].as_str()?).ok()?, s["line"].as_u64()?))).collect();
    let all: Vec<&Value> = parts.iter().flat_map(|p| std::iter::once(p).chain(p["fork"]["others"].as_array().into_iter().flatten().flat_map(|o| o["parts"].as_array().into_iter().flatten()))).collect();
    let open: Vec<_> = crate::flow::unfollowed(&all, &files).into_iter().filter(|(f, l, ..)| !skipped.iter().any(|(sf, sl)| sf == f && *sl as usize == *l)).collect();
    if !open.is_empty() {
      let said: Vec<String> = open.iter().take(10).map(|(f, l, e, t, what)| format!("{} line {l} `{t}` (to line {e}{what})", f.rsplit('/').next().unwrap_or(f))).collect();
      return Err(format!("what runs can go other ways the parts don’t follow: {}{}. For each, if it’s a way this runs that matters to what the card’s about, give the part where it branches a fork ({{line: where it branches, such as the if, taken: when the parts after go that way, count: how many of them are that way, others: [{{when, parts}}]}}); or else list it in skipped, {{file, line, why}}, such as only on an error", said.join("; "), if open.len() > 10 { format!(" and {} more", open.len() - 10) } else { String::new() }));
    }
    let _ = &skipped;
  } else {
    for p in &mut parts { p.as_object_mut().map(|o| o.remove("via")); }
  }
  let start = words(given, "start", kind == "order", 160)?;
  if kind == "map" {
    let file = &parts[0]["file"];
    if parts.iter().any(|p| p["file"] != *file) { return Err("a map is of one file: make a card for each".into()); }
    parts.sort_by_key(|p| p["from"].as_u64());
    for w in parts.windows(2) { if w[1]["from"].as_u64() <= w[0]["to"].as_u64() { return Err(format!("parts of a map don’t overlap: lines {} and {} are in two", w[0]["to"], w[1]["from"])); } }
  }
  // (With each file's length, for its map, should its repository be cleared: repo.rs.)
  let totals: serde_json::Map<String, Value> = counted.iter().map(|(f, n)| (f.clone(), json!(n))).collect();
  let skipped: Vec<Value> = given["skipped"].as_array().into_iter().flatten().filter_map(|s| Some(json!({ "file": crate::repo::plain_path(s["file"].as_str()?).ok()?, "line": s["line"].as_u64()?, "why": words(s, "why", false, 160).ok().flatten() }))).collect();
  let mut card = json!({ "repo": repo, "commit": commit, "kind": kind, "start": start, "flows": flows, "parts": parts, "totals": totals, "format": FORMAT });
  if !skipped.is_empty() { card["skipped"] = json!(skipped); }
  Ok(card)
}
/// The parts of one way through, as flow.rs checks them: the part after a fork reached by its branch
/// (`alt`: the fork's part, how many of its branch's parts follow, and when it goes that way; none,
/// the way the order itself goes).
fn with_branch_vias(seq: &[Value], alt: Option<(usize, usize, &str)>) -> Vec<Value> {
  let mut out = seq.to_vec();
  for i in 0..seq.len() {
    let f = &seq[i]["fork"];
    if f.is_null() { continue; }
    let when = match alt { Some((at, _, when)) if at == i => when.to_string(), _ => f["taken"].as_str().unwrap_or("").to_string() };
    if let Some(next) = out.get_mut(i + 1) { next["via"] = json!({ "branch": when, "line": f["line"] }); }
  }
  out
}
pub fn parse(text: &str) -> Result<Value, String> {
  let d: Value = serde_json::from_str(text).map_err(|_| "it isn’t a code card")?;
  if !KINDS.contains(&d["kind"].as_str().unwrap_or("")) || !d["parts"].is_array() { return Err("it isn’t a code card".into()); }
  Ok(d)
}
pub fn to_text(d: &Value) -> Result<String, String> {
  let text = serde_json::to_string_pretty(d).map_err(|e| e.to_string())?;
  if text.len() > MOST { return Err("that’s too big to keep".into()); }
  Ok(text + "\n")
}
fn files_of(d: &Value) -> Vec<String> {
  let mut all: Vec<String> = Vec::new();
  for p in every_part(d) { let f = p["file"].as_str().unwrap_or("").to_string(); if !all.contains(&f) { all.push(f); } }
  all
}
/// Every part of a card, its branches' too.
fn every_part(d: &Value) -> Vec<&Value> {
  d["parts"].as_array().into_iter().flatten().flat_map(|p| std::iter::once(p).chain(p["fork"]["others"].as_array().into_iter().flatten().flat_map(|o| o["parts"].as_array().into_iter().flatten()))).collect()
}
/// What it is, in a few words.
pub fn size(d: &Value) -> String {
  let n = d["parts"].as_array().map_or(0, Vec::len);
  let files = files_of(d);
  if d["kind"] == "map" { format!("a map of {}, {n} parts{}", files.first().map_or("", String::as_str), match d["flows"].as_array().map_or(0, Vec::len) { 0 => String::new(), f => format!(" in {f} flows") }) }
  else { format!("what runs from {}, {n} parts across {} file{}", d["start"].as_str().unwrap_or("its start"), files.len(), if files.len() == 1 { "" } else { "s" }) }
}
/// It, for the AI to read.
pub fn describe(d: &Value) -> String {
  let flows: Vec<&str> = d["flows"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
  let mut out = format!("{} (at commit {}).\n", size(d), d["commit"].as_str().unwrap_or("").chars().take(12).collect::<String>());
  if !flows.is_empty() { out += &format!("Flows: {}.\n", flows.join(", ")); }
  for (n, p) in d["parts"].as_array().into_iter().flatten().enumerate() {
    let its: Vec<&str> = p["flows"].as_array().into_iter().flatten().filter_map(|i| flows.get(i.as_u64()? as usize).copied()).collect();
    out += &format!("{}. {} lines {}–{}: {} — {}{}\n", n + 1, p["file"].as_str().unwrap_or(""), p["from"], p["to"], p["title"].as_str().unwrap_or(""), p["explain"].as_str().unwrap_or(""), if its.is_empty() { String::new() } else { format!(" [{}]", its.join(", ")) });
    if let Some(others) = p["fork"]["others"].as_array() {
      out += &format!("   It branches on line {}: the next {} parts when {}", p["fork"]["line"], p["fork"]["count"], p["fork"]["taken"].as_str().unwrap_or(""));
      for o in others {
        out += &format!("; or, when {}: ", o["when"].as_str().unwrap_or(""));
        out += &o["parts"].as_array().into_iter().flatten().map(|q| format!("{} lines {}–{}: {}", q["file"].as_str().unwrap_or(""), q["from"], q["to"], q["title"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", then ");
      }
      out += ".\n";
    }
  }
  out
}
/// What the AI's told a code card is, as its tool asks for it.
pub fn told() -> &'static str {
  "kind: map, what each part of one file is for, every part of the file in its order, the parts not overlapping and, together, covering it, but for what doesn't matter (such as imports); with flows, the main ways the file is run through (such as taking a message, or starting up), each named in a few words, and each part in those it's run in, as many as it is, none if it's only declarations. Or order: what runs, in the order it runs, from a starting point (start, in words, such as a message sent from a thread), part by part, across files as it goes; a part again if it runs again later. Each part is a file's lines from and to, a title of a few words, and explain: what it does, in one plain sentence for a person, not a list of what's in it. In order, each part after the first says how it's reached (via), and that's checked against the code: {line, calls} where the part before calls what holds it, that part ending with the call's statement, as running's handed over there (what runs after it returns is a part of its own, later, via returns, once what was called has run to its return or throw: what it runs before then has parts of its own); next for on down the same file; {callback} for something the parts before set up to run later. Where what runs can go more than one way (an if with an else, a switch, a try and its catch) and the ways matter, end a part at the line where it branches and give it a fork: the parts after it are the way taken, and others the other ways, each its own parts, as many as run before the ways meet again; the card shows a switch between them. Checking it finds the other ways the parts don't follow, in the functions they run through: fork each that matters, or list it in skipped with why (such as only on an error). Start a part at the line its code starts (a function's signature, when it's the whole of it). Read the code before writing one, and never guess at line numbers: read them."
}

/// A code card, with the lines of code each part shows (with two either side, faded, as the user
/// asked, 2026-12-23), the files' lengths, and the repository it's of, for its card (code.js).
#[tauri::command(async)]
pub fn code_read(app: tauri::AppHandle, id: String) -> Result<Value, String> {
  let d = parse(&std::fs::read_to_string(crate::doc_file(&app, &id, EXT)?).map_err(|_| "it’s no longer kept on this Mac")?)?;
  shown(&app, d)
}

// A card still being written, as its parts come in (the user's ask, 2026-12-28): what's come of it
// so far, by the task writing it. Not checked yet, nor kept: gone once it's made, or isn't.
static DRAFTS: std::sync::Mutex<Option<std::collections::HashMap<String, Value>>> = std::sync::Mutex::new(None);
pub fn draft_set(task: &str, d: Value) { DRAFTS.lock().unwrap().get_or_insert_with(Default::default).insert(task.into(), d); }
pub fn draft_drop(task: &str) -> bool { DRAFTS.lock().unwrap().get_or_insert_with(Default::default).remove(task).is_some() }
/// A file of a card, for a thread about some of it (the user's choice, 2026-12-28): its lines and its
/// statements level by level (flow.rs's levels), to pick whole ones from.
#[tauri::command(async)]
pub fn code_levels(app: tauri::AppHandle, id: String, file: String) -> Result<Value, String> {
  let d = parse(&std::fs::read_to_string(crate::doc_file(&app, &id, EXT)?).map_err(|_| "it’s no longer kept on this Mac")?)?;
  if !files_of(&d).contains(&file) { return Err(format!("{file} isn’t in this card")); }
  let text = crate::repo::text(&app, d["repo"].as_str().unwrap_or(""), d["commit"].as_str().unwrap_or(""), &file)?;
  let lines: Vec<String> = text.lines().map(|l| l.chars().take(SHOWN).collect()).collect();
  Ok(json!({ "lines": lines, "rows": crate::flow::File::new(&file, &text).levels(), "repo": d["repo"], "commit": d["commit"] }))
}
#[tauri::command]
pub fn code_draft(app: tauri::AppHandle, task: String) -> Result<Value, String> {
  let Some(mut d) = DRAFTS.lock().unwrap().get_or_insert_with(Default::default).get(&task).cloned() else { return Err("it’s no longer being written".into()) };
  // (How each part's reached, worked out from the code, as it isn't checked yet.)
  if let Some(parts) = d["parts"].as_array_mut() { for p in parts { p["via"] = Value::Null; } }
  let mut out = shown(&app, d)?;
  out["draft"] = json!(true);
  Ok(out)
}

/// The parts written so far of a card being given to new_code (its input, a piece at a time): its
/// kind and start, and every part there all of, in order.
pub fn so_far(input: &str) -> Option<Value> {
  let key = |k: &str| { let pat = format!("\"{k}\""); let mut from = 0; while let Some(i) = input[from..].find(&pat) { let at = from + i; if !input[..at].ends_with('\\') { return Some(at + pat.len()); } from = at + 1; } None };
  let string = |k: &str| key(k).and_then(|at| { let r = input[at..].trim_start().strip_prefix(':')?.trim_start(); serde_json::Deserializer::from_str(r).into_iter::<String>().next()?.ok() });
  let at = key("parts")?;
  let r = &input[at..];
  let open = r.find('[')? + 1;
  let (mut parts, mut depth, mut quoted, mut escaped, mut start) = (vec![], 0, false, false, None);
  for (i, c) in r[open..].char_indices() {
    if quoted { if escaped { escaped = false } else if c == '\\' { escaped = true } else if c == '"' { quoted = false } continue; }
    match c {
      '"' => quoted = true,
      '{' | '[' => { if depth == 0 { start = Some(open + i); } depth += 1; }
      '}' | ']' => {
        if depth == 0 { break; }
        depth -= 1;
        if depth == 0 { if let Some(s) = start.take() { if let Ok(p) = serde_json::from_str::<Value>(&r[s..=open + i]) { if p["file"].is_string() { parts.push(p); } } } }
      }
      _ => {}
    }
  }
  Some(json!({ "kind": string("kind").unwrap_or_else(|| "order".into()), "start": string("start"), "parts": parts }))
}

/// A string field of a tool's input so far, once all of it's there (the first of that name).
pub fn field(input: &str, k: &str) -> Option<String> {
  let pat = format!("\"{k}\"");
  let mut from = 0;
  while let Some(i) = input[from..].find(&pat) {
    let at = from + i;
    if !input[..at].ends_with('\\') {
      let r = input[at + pat.len()..].trim_start().strip_prefix(':')?.trim_start();
      return serde_json::Deserializer::from_str(r).into_iter::<String>().next()?.ok();
    }
    from = at + 1;
  }
  None
}

/// What a card shows: its code's lines (coloured), how each part's reached, and what each is in.
fn shown(app: &tauri::AppHandle, d: Value) -> Result<Value, String> {
  let app = app.clone();
  let (repo, commit) = (d["repo"].as_str().unwrap_or(""), d["commit"].as_str().unwrap_or(""));
  let about = crate::repo::get(&app, repo);
  let mut files = serde_json::Map::new();
  let mut texts: std::collections::HashMap<String, String> = std::collections::HashMap::new();
  for f in files_of(&d) {
    // (Cleared, or gone: what it says of its code still shown, its lines not.)
    let text = match crate::repo::text(&app, repo, commit, &f) { Ok(t) => t, Err(e) => { files.insert(f.clone(), json!({ "total": d["totals"][&f], "problem": e })); continue } };
    let all: Vec<&str> = text.lines().collect();
    let mut lines = serde_json::Map::new();
    let mut wanted = Vec::new();
    for p in every_part(&d).into_iter().filter(|p| p["file"] == f.as_str()) {
      let (from, to) = (p["from"].as_u64().unwrap_or(1) as usize, p["to"].as_u64().unwrap_or(1) as usize);
      // (A long part's first and last lines: code mode shows a gap between.)
      let shown: Vec<usize> = if to - from < 240 { (from.saturating_sub(2).max(1)..=to + 2).collect() } else { (from.saturating_sub(2).max(1)..from + 120).chain(to - 119..=to + 2).collect() };
      for n in shown { if let Some(l) = all.get(n - 1) { lines.insert(n.to_string(), json!(l.chars().take(SHOWN).collect::<String>())); wanted.push(n); } }
    }
    wanted.sort_unstable();
    wanted.dedup();
    let mut file = json!({ "total": all.len(), "lines": lines });
    if let Some((tokens, refs)) = syntax_of(&f, &text, &wanted) { file["tokens"] = tokens; file["refs"] = refs; }
    texts.insert(f.clone(), text);
    files.insert(f, file);
  }
  // What runs: how each part's reached, as checked when it was written, or worked out for a card from
  // before that; and the signature of what each is inside of.
  let (mut vias, mut sigs, mut firsts, mut alts) = (vec![], vec![], vec![], serde_json::Map::new());
  if d["kind"] == "order" {
    let read: std::collections::HashMap<String, crate::flow::File> = texts.iter().map(|(f, t)| (f.clone(), crate::flow::File::new(f, t))).collect();
    let parts: Vec<Value> = d["parts"].as_array().cloned().unwrap_or_default();
    let worked = if parts.iter().skip(1).any(|p| !p["via"].is_null()) { None } else { Some(crate::flow::infer(&parts, &read)) };
    vias = parts.iter().enumerate().map(|(i, p)| worked.as_ref().map_or_else(|| p["via"].clone(), |w| w[i].clone())).collect();
    let sig_of = |p: &Value| read.get(p["file"].as_str().unwrap_or("")).and_then(|f| crate::flow::signature(f, p["from"].as_u64().unwrap_or(1) as usize)).map_or(Value::Null, |(a, b)| json!([a, b]));
    // (And each part's first line that runs, past a signature it starts with, for the lines into it.)
    let first_of = |p: &Value| { let (from, to) = (p["from"].as_u64().unwrap_or(1) as usize, p["to"].as_u64().unwrap_or(1) as usize); read.get(p["file"].as_str().unwrap_or("")).map_or(json!(from), |f| json!(crate::flow::first_run(f, from, to))) };
    sigs = parts.iter().map(sig_of).collect();
    firsts = parts.iter().map(first_of).collect();
    // (A fork's other ways, the same for each of their parts, by the fork's part.)
    for (i, p) in parts.iter().enumerate() {
      let Some(others) = p["fork"]["others"].as_array() else { continue };
      alts.insert(i.to_string(), json!(others.iter().map(|o| { let ps: Vec<Value> = o["parts"].as_array().cloned().unwrap_or_default(); json!({ "sigs": ps.iter().map(sig_of).collect::<Vec<_>>(), "firsts": ps.iter().map(first_of).collect::<Vec<_>>() }) }).collect::<Vec<_>>()));
    }
    // (Their lines, coloured, too.)
    let all: Vec<Value> = every_part(&d).into_iter().cloned().collect();
    let all_sigs: Vec<Value> = all.iter().map(sig_of).collect();
    for (p, s) in all.iter().zip(&all_sigs) {
      let (Some(f), Some(a), Some(b)) = (p["file"].as_str(), s[0].as_u64(), s[1].as_u64()) else { continue };
      let (Some(text), Some(file)) = (texts.get(f), files.get_mut(f)) else { continue };
      let all: Vec<&str> = text.lines().collect();
      let wanted: Vec<usize> = (a as usize..=b as usize).collect();
      for &n in &wanted { if let Some(l) = all.get(n - 1) { file["lines"][n.to_string()] = json!(l.chars().take(SHOWN).collect::<String>()); } }
      if let Some((tokens, _)) = syntax_of(f, text, &wanted) { if let Some(t) = tokens.as_object() { for (k, v) in t { file["tokens"][k] = v.clone(); } } }
    }
  }
  Ok(json!({ "code": d, "files": files, "repo": about, "vias": vias, "sigs": sigs, "firsts": firsts, "alts": alts, "format": FORMAT }))
}

/// How many characters of a line are shown.
const SHOWN: usize = 400;

/// A file's lines shown, coloured, and what each name in them means (the syntax crate, the user's
/// choice, 2026-12-28): `tokens`, by line, each [start, end, kind, binding] (UTF-16, as the page
/// counts); `refs`, for each binding on those lines, every line of the file it's on, for the card's
/// map. None for a file of a language not read.
fn syntax_of(file: &str, text: &str, wanted: &[usize]) -> Option<(Value, Value)> {
  let lang = openp41ge_syntax::language_of(file)?;
  let analysis = openp41ge_syntax::analyse(lang, text);
  let mut tokens = serde_json::Map::new();
  let mut seen = std::collections::HashSet::new();
  for (n, these) in openp41ge_syntax::lines_of(text, &analysis, wanted, SHOWN) {
    for t in &these { if let Some(b) = t.3 { seen.insert(b); } }
    tokens.insert(n.to_string(), json!(these.iter().map(|t| json!([t.0, t.1, t.2, t.3])).collect::<Vec<_>>()));
  }
  // Every line each of those is on.
  let mut refs: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
  let mut line = 1;
  let mut at = 0;
  let bytes = text.as_bytes();
  for t in &analysis.tokens {
    while at < t.start { if bytes[at] == b'\n' { line += 1; } at += 1; }
    if let Some(b) = t.binding.filter(|b| seen.contains(b)) { let l = refs.entry(b).or_default(); if l.last() != Some(&line) { l.push(line); } }
  }
  let refs: serde_json::Map<String, Value> = refs.into_iter().map(|(b, l)| (b.to_string(), json!(l))).collect();
  Some((Value::Object(tokens), Value::Object(refs)))
}

/// Every code card kept outside a topic, for the empty Code card's list (code.js): each its document,
/// newest draft, name, when it was made, and the repository and commit it's of, with what that commit
/// says and when it was (kept in it, so a cleared repository's still listed by them).
fn cards(app: &tauri::AppHandle) -> Vec<Value> { crate::library::all(app.clone()).map(|l| cards_of(app, &l)).unwrap_or_default() }
fn cards_of(app: &tauri::AppHandle, library: &Value) -> Vec<Value> {
  library["documents"].as_array().into_iter().flatten().filter(|d| d["kind"] == "code" && d["topic"].is_null()).filter_map(|d| {
    let draft = d["variations"][0]["drafts"].as_array()?.last()?["id"].as_str()?.to_string();
    let c = parse(&std::fs::read_to_string(crate::doc_file(app, &draft, EXT).ok()?).ok()?).ok()?;
    Some(json!({ "id": d["id"], "draft": draft, "name": d["name"], "added": d["added"], "repo": c["repo"], "commit": c["commit"], "subject": c["subject"], "when": c["when"], "about": size(&c) }))
  }).collect()
}
#[tauri::command(async)]
/// (In a tab, its own: the user's choice, 2026-12-29.)
pub fn code_cards(app: tauri::AppHandle, webview: tauri::Webview) -> Value {
  let Ok(library) = crate::library::all(app.clone()) else { return json!([]) };
  let tab = crate::manager::tab_with(webview.label()).ok();
  json!(cards_of(&app, &crate::library::for_tab(library, tab.as_deref())))
}
/// The commits a repository's code cards are of, held when its latest is got (repo.rs).
pub fn commits_of(app: &tauri::AppHandle, repo: &str) -> Vec<String> {
  cards(app).iter().filter(|c| c["repo"] == repo).filter_map(|c| c["commit"].as_str().map(String::from)).collect()
}

#[cfg(test)]
mod tests {
  #[test]
  fn a_card_being_written_is_read_as_far_as_it_goes() {
    let input = r#"{"name":"x","repo":"r","card":{"kind":"order","start":"a \"go\"","parts":[{"file":"a.js","from":1,"to":2,"title":"One {","explain":"x"},{"file":"a.js","from":3,"to":4,"title":"Two","explain":"y","fork":{"others":[{"parts":[{"file":"b.js"}]}]}},{"file":"a.js","fr"#;
    let d = super::so_far(input).unwrap();
    assert_eq!(d["start"], "a \"go\"");
    assert_eq!(d["parts"].as_array().unwrap().len(), 2);
    assert_eq!(d["parts"][1]["title"], "Two");
    assert!(super::so_far(r#"{"name":"x","repo":"r","card":{"kind":"map"#).is_none());
  }

  use super::*;
  fn lines(f: &str) -> Result<String, String> { match f { "a.rs" => Ok("x\n".repeat(100)), "b.js" => Ok("x\n".repeat(40)), _ => Err(format!("there’s no file {f} at this commit")) } }
  fn part(file: &str, from: u64, to: u64) -> Value { json!({ "file": file, "from": from, "to": to, "title": "A part", "explain": "It does a thing." }) }
  fn in_flows(mut p: Value, flows: Value) -> Value { p["flows"] = flows; p }
  #[test]
  fn a_map_is_one_file_in_order() {
    let m = make(&json!({ "kind": "map", "flows": ["Taking", "Deciding"], "parts": [part("a.rs", 20, 40), in_flows(part("a.rs", 1, 10), json!(["deciding", "Taking"]))] }), "r", "abc1234", &lines).unwrap();
    assert_eq!(m["parts"][0]["from"], 1);
    assert_eq!(m["parts"][0]["flows"], json!([0, 1]));
    assert!(make(&json!({ "kind": "map", "parts": [part("a.rs", 1, 10), part("b.js", 1, 5)] }), "r", "c", &lines).unwrap_err().contains("one file"));
    assert!(make(&json!({ "kind": "map", "parts": [part("a.rs", 1, 10), part("a.rs", 10, 20)] }), "r", "c", &lines).unwrap_err().contains("overlap"));
    assert!(make(&json!({ "kind": "map", "flows": ["X"], "parts": [in_flows(part("a.rs", 1, 2), json!(["Y"]))] }), "r", "c", &lines).unwrap_err().contains("isn’t one of the flows"));
  }
  #[test]
  fn an_order_goes_across_files() {
    // (Each part after the first says how it's reached, checked against the code: flow.rs.)
    let code = |f: &str| -> Result<String, String> { match f { "a.js" => Ok("function go() {\n  send(1)\n}\n".into()), "b.js" => Ok("x\nfunction send(n) {\n  post(n)\n  done()\n}\n".into()), _ => Err("no file".into()) } };
    let via = |mut p: Value, v: Value| { p["via"] = v; p };
    let o = make(&json!({ "kind": "order", "start": "a message sent", "parts": [part("a.js", 1, 2), via(part("b.js", 3, 3), json!({ "line": 2, "calls": "send" })), via(part("b.js", 4, 4), json!("next"))] }), "r", "c", &code).unwrap();
    assert_eq!(o["parts"][1]["file"], "b.js");
    assert_eq!(o["parts"][1]["via"]["into"], "send");
    assert!(size(&o).contains("across 2 files"));
    assert!(make(&json!({ "kind": "order", "start": "x", "parts": [part("a.js", 1, 2), part("b.js", 3, 3)] }), "r", "c", &code).unwrap_err().contains("via is needed"));
    assert!(make(&json!({ "kind": "order", "parts": [part("b.js", 1, 2)] }), "r", "c", &lines).unwrap_err().contains("start"));
  }
  #[test]
  fn lines_are_checked() {
    assert!(make(&json!({ "kind": "order", "start": "x", "parts": [part("b.js", 30, 41)] }), "r", "c", &lines).unwrap_err().contains("40 lines"));
    assert!(make(&json!({ "kind": "order", "start": "x", "parts": [part("c.py", 1, 2)] }), "r", "c", &lines).unwrap_err().contains("no file"));
    assert!(make(&json!({ "kind": "order", "start": "x", "parts": [part(".env", 1, 2)] }), "r", "c", &lines).unwrap_err().contains("secrets"));
  }
  const FORKED: &str = "function load(dir) {\n  const found = find(dir)\n  if (found) {\n    read(found)\n    return parse(found)\n  } else {\n    warn(dir)\n    return defaults()\n  }\n}\nfunction start() {\n  const c = load('.')\n  use(c)\n}\n";
  fn js(f: &str) -> Result<String, String> { if f == "a.js" { Ok(FORKED.into()) } else { Err("no such file".into()) } }
  fn order(parts: Value, skipped: Option<Value>) -> Value { let mut c = json!({ "kind": "order", "start": "it starts", "parts": parts }); if let Some(s) = skipped { c["skipped"] = s; } c }
  #[test]
  fn branches_are_followed_or_said_to_be_left_out() {
    let start = json!({ "file": "a.js", "from": 11, "to": 12, "title": "Start", "explain": "It starts." });
    let found = json!({ "file": "a.js", "from": 4, "to": 5, "title": "Found", "explain": "It reads it.", "via": "next" });
    let back = json!({ "file": "a.js", "from": 13, "to": 13, "title": "Use", "explain": "It uses it.", "via": "returns" });
    let mut load = json!({ "file": "a.js", "from": 1, "to": 3, "title": "Load", "explain": "It looks.", "via": { "line": 12, "calls": "load" } });
    // (The else not followed: said, by its line.)
    let e = make(&order(json!([start, load, found, back]), None), "r", "c", &js).unwrap_err();
    assert!(e.contains("line 6") && e.contains("skipped"), "{e}");
    // (Said why it's left out: fine.)
    assert!(make(&order(json!([start, load, found, back]), Some(json!([{ "file": "a.js", "line": 6, "why": "never here" }]))), "r", "c", &js).is_ok());
    // (Followed, as the fork's other way: each way checked, to the end.)
    load["fork"] = json!({ "line": 3, "taken": "it's found", "count": 1, "others": [{ "when": "it isn't", "parts": [{ "file": "a.js", "from": 7, "to": 8, "title": "Not found", "explain": "It warns." }] }] });
    let d = make(&order(json!([start, load, found, back]), None), "r", "c", &js).unwrap();
    assert_eq!(d["parts"][2]["via"], json!({ "branch": "it's found", "line": 3 }));
    assert_eq!(d["parts"][1]["fork"]["others"][0]["parts"][0]["via"], json!({ "branch": "it isn't", "line": 3 }));
    // (A fork's part going on past where it branches.)
    let mut long = load.clone();
    long["to"] = json!(4);
    long["fork"]["line"] = json!(3);
    let e = make(&order(json!([start, long, json!({ "file": "a.js", "from": 5, "to": 5, "title": "Found", "explain": "It parses." }), back]), None), "r", "c", &js).unwrap_err();
    assert!(e.contains("past where it branches"), "{e}");
  }

}
