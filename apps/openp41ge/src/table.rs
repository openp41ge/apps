//! A table (plans/2026-12-19-cards-schemas-topics.md): one of the library's documents, of kind
//! "table", as Notion's databases are (the user's choice, 2026-12-21: a card of their own, not kept as
//! documents). Each draft is kept as docs/<id>.table, which is JSON:
//! { columns: [{ id, name, type, options?, table? }], rows: [{ id, cells: { <column id>: value } }] }.
//! A column's type is text, number, date (2026-12-21, or 2026-12-21T09:30), choice (one of its
//! `options`), check (yes or no) or link (rows of another table, `table` its document's id, the
//! value a list of their ids). Ids are kept for good, so a thread about a cell, or a link to a row,
//! still finds it once others have come and gone.
//!
//! It's read, not typed in: changing it is the AI's, which writes its next draft, as with Markdown
//! (the user's choice, 2026-12-20). `apply` makes its changes, all or none.
use serde_json::{json, Map, Value};

pub const EXT: &str = "table";
pub const TYPES: [&str; 6] = ["text", "number", "date", "choice", "check", "link"];
pub const MOST: usize = 4 << 20;

pub fn empty() -> Value { json!({ "columns": [], "rows": [] }) }
/// A table as it's kept, or why it isn't one.
pub fn parse(text: &str) -> Result<Value, String> {
  let t: Value = serde_json::from_str(text).map_err(|_| "it isn’t a table")?;
  if !t["columns"].is_array() || !t["rows"].is_array() { return Err("it isn’t a table".into()); }
  Ok(t)
}
pub fn to_text(t: &Value) -> Result<String, String> {
  let text = serde_json::to_string_pretty(t).map_err(|e| e.to_string())?;
  if text.len() > MOST { return Err("that’s too big to keep".into()); }
  Ok(text + "\n")
}

fn list(t: &Value, what: &str) -> Vec<Value> { t[what].as_array().cloned().unwrap_or_default() }
/// The next id, after every one there's been: c1, c2… for columns, r1, r2… for rows.
fn next_id(t: &Value, what: &str, prefix: &str) -> String {
  let most = list(t, what).iter().filter_map(|x| x["id"].as_str()?.strip_prefix(prefix)?.parse::<u64>().ok()).max().unwrap_or(0);
  let seen = t["last"][prefix].as_u64().unwrap_or(0);
  format!("{prefix}{}", most.max(seen) + 1)
}
fn remember_id(t: &mut Value, prefix: &str, id: &str) {
  if let Some(n) = id.strip_prefix(prefix).and_then(|n| n.parse::<u64>().ok()) {
    if !t["last"].is_object() { t["last"] = json!({}); }
    if t["last"][prefix].as_u64().unwrap_or(0) < n { t["last"][prefix] = n.into(); }
  }
}
/// A column, by its id or its name.
fn column_at(t: &Value, key: &Value) -> Result<usize, String> {
  let key = key.as_str().map(str::trim).filter(|k| !k.is_empty()).ok_or("say which column, by its id or name")?;
  let all = list(t, "columns");
  all.iter().position(|c| c["id"] == key).or_else(|| all.iter().position(|c| c["name"] == key)).or_else(|| all.iter().position(|c| c["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(key))))
    .ok_or_else(|| format!("there’s no column {}: there are {}", json!(key), all.iter().map(|c| format!("{} ({})", json!(c["name"]), c["id"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(", ")))
}
fn row_at(t: &Value, key: &Value) -> Result<usize, String> {
  let key = key.as_str().map(str::trim).unwrap_or("");
  list(t, "rows").iter().position(|r| r["id"] == key).ok_or_else(|| format!("there’s no row {}", json!(key)))
}
fn clean_name(name: &Value, what: &str) -> Result<String, String> {
  let name = name.as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
  if name.is_empty() { return Err(format!("a {what} needs a name")); }
  Ok(name.chars().take(100).collect())
}
fn options_of(given: &Value) -> Result<Vec<String>, String> {
  let mut out: Vec<String> = Vec::new();
  for o in given.as_array().ok_or("a choice column needs its options, a list of words")? {
    let o = clean_name(o, "option")?;
    if out.iter().any(|x| x.eq_ignore_ascii_case(&o)) { return Err(format!("{} is an option twice", json!(o))); }
    out.push(o);
  }
  if out.is_empty() { return Err("a choice column needs at least one option".into()); }
  if out.len() > 100 { return Err("that’s too many options".into()); }
  Ok(out)
}
fn is_date(s: &str) -> bool {
  let b = s.as_bytes();
  let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
  let day = b.len() >= 10 && digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10)
    && (1..=12).contains(&s[5..7].parse::<u8>().unwrap_or(0)) && (1..=31).contains(&s[8..10].parse::<u8>().unwrap_or(0));
  day && (b.len() == 10 || (b.len() == 16 && b[10] == b'T' && digits(11..13) && b[13] == b':' && digits(14..16) && s[11..13] < *"24" && s[14..16] < *"60"))
}

/// What a cell of this column holds, from what's given; null for nothing. `rows_of`: the ids of the
/// rows in another table, if it can be read.
fn value_for(column: &Value, given: &Value, rows_of: &dyn Fn(&str) -> Option<Vec<String>>) -> Result<Value, String> {
  let name = column["name"].as_str().unwrap_or("");
  if given.is_null() || given.as_str().is_some_and(|s| s.trim().is_empty()) || given.as_array().is_some_and(|a| a.is_empty()) { return Ok(Value::Null); }
  let wrong = |what: &str| Err(format!("{} in {}: it should be {what}", json!(given), json!(name)));
  match column["type"].as_str().unwrap_or("text") {
    "number" => match given { Value::Number(_) => Ok(given.clone()), Value::String(s) => s.trim().replace(',', "").parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| json!(n)).map_or_else(|| wrong("a number"), Ok), _ => wrong("a number") },
    "date" => match given.as_str().map(str::trim) { Some(s) if is_date(s) => Ok(s.into()), _ => wrong("a date, as 2026-12-21, or 2026-12-21T09:30") },
    "check" => match given { Value::Bool(_) => Ok(given.clone()), Value::String(s) if ["yes", "true"].contains(&&*s.to_lowercase()) => Ok(true.into()), Value::String(s) if ["no", "false"].contains(&&*s.to_lowercase()) => Ok(false.into()), _ => wrong("true or false") },
    "choice" => {
      let s = given.as_str().map(str::trim).unwrap_or("");
      let options = list(column, "options");
      match options.iter().find(|o| o.as_str().is_some_and(|o| o == s)).or_else(|| options.iter().find(|o| o.as_str().is_some_and(|o| o.eq_ignore_ascii_case(s)))) {
        Some(o) => Ok(o.clone()),
        None => wrong(&format!("one of its options, {} (or change the column to add one)", options.iter().map(|o| o.to_string()).collect::<Vec<_>>().join(", "))),
      }
    }
    "link" => {
      let ids: Vec<String> = match given { Value::String(s) => vec![s.trim().into()], Value::Array(a) => a.iter().map(|x| x.as_str().map(|s| s.trim().to_string())).collect::<Option<_>>().ok_or("a link is a list of row ids")?, _ => return wrong("a list of row ids") };
      let there = column["table"].as_str().and_then(rows_of);
      if let Some(bad) = there.and_then(|all| ids.iter().find(|id| !all.contains(id)).cloned()) { return Err(format!("{} in {}: the table it links to has no row {}", json!(given), json!(name), json!(bad))); }
      let mut out: Vec<String> = Vec::new();
      for id in ids { if !out.contains(&id) { out.push(id); } }
      Ok(json!(out))
    }
    _ => match given { Value::String(s) => Ok(s.chars().take(20_000).collect::<String>().into()), Value::Number(_) | Value::Bool(_) => Ok(given.to_string().into()), _ => wrong("words") },
  }
}

/// A new column, from what's given: { name, type, options, table }. `links`: a table's own id, for one
/// given as the AI calls it.
fn column_from(t: &Value, c: &Value, id: String, links: &dyn Fn(&str) -> Option<String>) -> Result<Value, String> {
  let name = clean_name(&c["name"], "column")?;
  if list(t, "columns").iter().any(|o| o["id"] != id.as_str() && o["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&name))) { return Err(format!("there’s a column {} already", json!(name))); }
  let kind = c["type"].as_str().unwrap_or("text");
  if !TYPES.contains(&kind) { return Err(format!("{} isn’t a type of column: they’re {}", json!(kind), TYPES.join(", "))); }
  let mut out = json!({ "id": id, "name": name, "type": kind });
  if kind == "choice" { out["options"] = json!(options_of(&c["options"])?); }
  if kind == "link" {
    let to = c["table"].as_str().map(str::trim).unwrap_or("");
    out["table"] = links(to).ok_or_else(|| format!("a link column needs the table it links to, which {} isn’t", json!(to)))?.into();
  }
  Ok(out)
}

/// The changes the AI asked for, made in order, all or none. Gives the table, the ids of rows
/// added, and anything to tell it.
pub fn apply(t: &Value, changes: &[Value], rows_of: &dyn Fn(&str) -> Option<Vec<String>>, links: &dyn Fn(&str) -> Option<String>) -> Result<(Value, Vec<String>, Vec<String>), String> {
  if changes.is_empty() { return Err("“changes” should say what to change".into()); }
  let mut t = t.clone();
  let (mut added, mut told) = (Vec::new(), Vec::new());
  for (n, c) in changes.iter().enumerate() {
    let fail = |e: String| format!("change {} ({}): {e}. Nothing was changed", n + 1, c["do"].as_str().unwrap_or("?"));
    (|| -> Result<(), String> {
      match c["do"].as_str().unwrap_or("") {
        "set" => {
          let (r, k) = (row_at(&t, &c["row"])?, column_at(&t, &c["column"])?);
          let column = t["columns"][k].clone();
          let v = value_for(&column, &c["value"], rows_of)?;
          let cells = &mut t["rows"][r]["cells"];
          if !cells.is_object() { *cells = json!({}); }
          let id = column["id"].as_str().unwrap_or("").to_string();
          if v.is_null() { cells.as_object_mut().unwrap().remove(&id); } else { cells[id] = v; }
        }
        "add_row" => {
          let id = next_id(&t, "rows", "r");
          let mut cells = Map::new();
          for (key, v) in c["cells"].as_object().into_iter().flatten() {
            let column = t["columns"][column_at(&t, &json!(key))?].clone();
            let v = value_for(&column, v, rows_of)?;
            if !v.is_null() { cells.insert(column["id"].as_str().unwrap_or("").into(), v); }
          }
          let at = match c["after"].as_str().filter(|a| !a.is_empty()) { Some(_) => row_at(&t, &c["after"])? + 1, None => list(&t, "rows").len() };
          remember_id(&mut t, "r", &id);
          t["rows"].as_array_mut().unwrap().insert(at, json!({ "id": id, "cells": cells }));
          added.push(id);
        }
        "remove_row" => { let r = row_at(&t, &c["row"])?; t["rows"].as_array_mut().unwrap().remove(r); }
        "move_row" => {
          let r = row_at(&t, &c["row"])?;
          let row = t["rows"].as_array_mut().unwrap().remove(r);
          let at = match c["after"].as_str().filter(|a| !a.is_empty()) { Some(_) => row_at(&t, &c["after"]).map_err(|e| if c["after"] == c["row"] { "a row can’t go after itself".into() } else { e })? + 1, None => 0 };
          t["rows"].as_array_mut().unwrap().insert(at, row);
        }
        "add_column" => {
          let id = next_id(&t, "columns", "c");
          let column = column_from(&t, c, id.clone(), links)?;
          let at = match c["after"].as_str().filter(|a| !a.is_empty()) { Some(_) => column_at(&t, &c["after"])? + 1, None => list(&t, "columns").len() };
          if list(&t, "columns").len() >= 100 { return Err("a table has 100 columns at most".into()); }
          remember_id(&mut t, "c", &id);
          t["columns"].as_array_mut().unwrap().insert(at, column);
        }
        "change_column" => {
          let k = column_at(&t, &c["column"])?;
          let was = t["columns"][k].clone();
          let id = was["id"].as_str().unwrap_or("").to_string();
          let mut given = was.clone();
          for key in ["name", "type", "options", "table"] { if !c[key].is_null() { given[key] = c[key].clone(); } }
          if c["type"].is_string() && c["type"] != was["type"] { if given["type"] != "choice" { given["options"] = Value::Null; } if given["type"] != "link" { given["table"] = Value::Null; } }
          if given["type"] == "choice" && given["options"].is_null() {
            // (Turned into choices: those its cells have already.)
            let mut have: Vec<String> = Vec::new();
            for r in list(&t, "rows") { if let Some(s) = r["cells"][&id].as_str().or(r["cells"][&id].as_f64().map(|_| "")).filter(|s| !s.is_empty()) { if !have.iter().any(|h| h.eq_ignore_ascii_case(s)) { have.push(s.chars().take(100).collect()); } } }
            given["options"] = json!(have);
          }
          let column = column_from(&t, &given, id.clone(), links)?;
          // Each cell, as the column is now; any that doesn't fit it, said.
          let mut lost = 0;
          for r in t["rows"].as_array_mut().unwrap() {
            let Some(v) = r["cells"].get(&id).cloned() else { continue };
            let as_words = match &v { Value::String(s) => json!(s), Value::Array(_) if was["type"] == "link" && column["type"] != "link" => Value::Null, Value::Bool(b) if column["type"] == "text" => json!(if *b { "Yes" } else { "No" }), x => x.clone() };
            match value_for(&column, &as_words, rows_of) {
              Ok(now) if !now.is_null() => r["cells"][&id] = now,
              Ok(_) => { r["cells"].as_object_mut().unwrap().remove(&id); }
              Err(_) if column["type"] == "choice" && was["type"] == "choice" => return Err(format!("row {} has {}, which isn’t one of the options now: set it first", r["id"].as_str().unwrap_or(""), v)),
              Err(_) => { lost += 1; r["cells"].as_object_mut().unwrap().remove(&id); }
            }
          }
          if lost > 0 { told.push(format!("{lost} cell{} of {} didn’t fit its new type, and were emptied.", if lost == 1 { "" } else { "s" }, json!(column["name"]))); }
          t["columns"][k] = column;
        }
        "remove_column" => {
          let k = column_at(&t, &c["column"])?;
          let id = t["columns"][k]["id"].as_str().unwrap_or("").to_string();
          t["columns"].as_array_mut().unwrap().remove(k);
          for r in t["rows"].as_array_mut().unwrap() { if let Some(cells) = r["cells"].as_object_mut() { cells.remove(&id); } }
        }
        other => return Err(format!("{} isn’t a change: they’re set, add_row, remove_row, move_row, add_column, change_column and remove_column", json!(other))),
      }
      Ok(())
    })().map_err(fail)?;
  }
  if list(&t, "rows").len() > 20_000 { return Err("a table has 20,000 rows at most".into()); }
  to_text(&t)?;
  Ok((t, added, told))
}

/// A table as the AI reads it: its columns, then its rows from `from` (1 the first), one a line, as
/// JSON by column name, as much as goes in one answer; and the row to go on from. `named`: what
/// another table is called, and its rows' names by id, for link columns.
pub fn describe(t: &Value, from: usize, named: &dyn Fn(&str) -> Option<(String, Vec<(String, String)>)>) -> (String, Option<usize>) {
  const MOST_READ: usize = 60_000;
  let columns = list(t, "columns");
  let rows = list(t, "rows");
  let mut out = String::from("Columns, by id:\n");
  if columns.is_empty() { out += "(none yet)\n"; }
  for c in &columns {
    let kind = c["type"].as_str().unwrap_or("text");
    out += &format!("- {} {}: {}", c["id"].as_str().unwrap_or(""), json!(c["name"]), match kind {
      "choice" => format!("choice, one of {}", list(c, "options").iter().map(|o| o.to_string()).collect::<Vec<_>>().join(", ")),
      "link" => match c["table"].as_str().and_then(named) {
        Some((name, its)) => format!("links to rows of the table {} ({}), by id: {}{}", json!(name), c["table"].as_str().unwrap_or(""), its.iter().take(300).map(|(id, n)| format!("{id} {}", json!(n))).collect::<Vec<_>>().join(", "), if its.len() > 300 { ", …" } else { "" }),
        None => format!("links to rows of a table that’s no longer kept ({})", c["table"].as_str().unwrap_or("")),
      },
      "date" => "date, as 2026-12-21 or 2026-12-21T09:30".into(),
      "check" => "check, true or false".into(),
      k => k.into(),
    });
    out.push('\n');
  }
  out += &format!("\nRows ({}), each its id then its cells by column name, empty ones left out:\n", rows.len());
  if rows.is_empty() { out += "(none yet)\n"; }
  for (i, r) in rows.iter().enumerate().skip(from.saturating_sub(1)) {
    let mut cells = Map::new();
    for c in &columns { let v = &r["cells"][c["id"].as_str().unwrap_or("")]; if !v.is_null() { cells.insert(c["name"].as_str().unwrap_or("").into(), v.clone()); } }
    let line = format!("{} {}\n", r["id"].as_str().unwrap_or(""), Value::Object(cells));
    if i + 1 > from && out.len() + line.len() > MOST_READ { return (out, Some(i + 1)); }
    out += &line;
  }
  (out, None)
}
/// A row's name, as a link to it shows: its first column's words.
pub fn row_names(t: &Value) -> Vec<(String, String)> {
  let first = t["columns"][0]["id"].as_str().unwrap_or("").to_string();
  list(t, "rows").iter().map(|r| (r["id"].as_str().unwrap_or("").to_string(), match &r["cells"][&first] { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() })).collect()
}
/// The web addresses in a table's words.
pub fn words(t: &Value) -> String {
  list(t, "rows").iter().flat_map(|r| r["cells"].as_object().cloned().unwrap_or_default().into_values()).filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
  use super::*;
  fn none(_: &str) -> Option<Vec<String>> { None }
  fn no_links(_: &str) -> Option<String> { None }
  fn made() -> Value {
    let changes = json!([
      { "do": "add_column", "name": "Task", "type": "text" },
      { "do": "add_column", "name": "Status", "type": "choice", "options": ["To do", "Done"] },
      { "do": "add_column", "name": "Due", "type": "date" },
      { "do": "add_row", "cells": { "Task": "Plan", "status": "to do", "Due": "2026-12-21" } },
      { "do": "add_row", "cells": { "Task": "Build" } },
    ]);
    apply(&empty(), changes.as_array().unwrap(), &none, &no_links).unwrap().0
  }
  #[test]
  fn a_table_is_made_and_changed() {
    let t = made();
    assert_eq!(t["columns"][1]["id"], "c2");
    assert_eq!(t["rows"][0]["cells"], json!({ "c1": "Plan", "c2": "To do", "c3": "2026-12-21" }));
    let (t, added, _) = apply(&t, json!([{ "do": "set", "row": "r2", "column": "Status", "value": "Done" }, { "do": "add_row", "cells": {}, "after": "r1" }, { "do": "move_row", "row": "r2" }]).as_array().unwrap(), &none, &no_links).unwrap();
    assert_eq!(added, ["r3"]);
    assert_eq!(list(&t, "rows").iter().map(|r| r["id"].as_str().unwrap()).collect::<Vec<_>>(), ["r2", "r1", "r3"]);
    // (An id's never given again, once its row's gone.)
    let (t, _, _) = apply(&t, json!([{ "do": "remove_row", "row": "r3" }]).as_array().unwrap(), &none, &no_links).unwrap();
    let (_, added, _) = apply(&t, json!([{ "do": "add_row", "cells": {} }]).as_array().unwrap(), &none, &no_links).unwrap();
    assert_eq!(added, ["r4"]);
  }
  #[test]
  fn wrong_changes_change_nothing() {
    let t = made();
    for bad in [json!({ "do": "set", "row": "r1", "column": "Status", "value": "Maybe" }), json!({ "do": "set", "row": "r1", "column": "Due", "value": "21 Dec" }),
      json!({ "do": "set", "row": "r9", "column": "Task", "value": "x" }), json!({ "do": "add_column", "name": "task" }), json!({ "do": "add_column", "name": "X", "type": "colour" }),
      json!({ "do": "change_column", "column": "Status", "options": ["Done"] }), json!({ "do": "add_column", "name": "Who", "type": "link", "table": "T9" })] {
      assert!(apply(&t, &[json!({ "do": "set", "row": "r1", "column": "Task", "value": "Changed" }), bad.clone()], &none, &no_links).unwrap_err().contains("Nothing was changed"), "{bad}");
    }
  }
  #[test]
  fn a_column_changes_type() {
    let t = made();
    let (t, _, told) = apply(&t, json!([{ "do": "change_column", "column": "Task", "type": "number" }]).as_array().unwrap(), &none, &no_links).unwrap();
    assert_eq!((t["rows"][0]["cells"].get("c1"), told.len()), (None, 1));
    let (t, _, _) = apply(&t, json!([{ "do": "change_column", "column": "Due", "type": "choice" }]).as_array().unwrap(), &none, &no_links).unwrap();
    assert_eq!(t["columns"][2]["options"], json!(["2026-12-21"]));
  }
  #[test]
  fn links_are_to_rows_there() {
    let rows = |id: &str| (id == "d1").then(|| vec!["r1".to_string(), "r2".to_string()]);
    let links = |id: &str| (id == "T2").then(|| "d1".to_string());
    let t = made();
    let (t, _, _) = apply(&t, json!([{ "do": "add_column", "name": "Who", "type": "link", "table": "T2" }, { "do": "set", "row": "r1", "column": "Who", "value": ["r2", "r2"] }]).as_array().unwrap(), &rows, &links).unwrap();
    assert_eq!((t["columns"][3]["table"].as_str(), &t["rows"][0]["cells"]["c4"]), (Some("d1"), &json!(["r2"])));
    assert!(apply(&t, json!([{ "do": "set", "row": "r1", "column": "Who", "value": ["r3"] }]).as_array().unwrap(), &rows, &links).is_err());
  }
  #[test]
  fn its_read_a_row_a_line() {
    let (said, next) = describe(&made(), 1, &|_| None);
    assert!(said.contains("- c2 \"Status\": choice, one of \"To do\", \"Done\"") && said.contains("r2 {\"Task\":\"Build\"}"), "{said}");
    assert_eq!(next, None);
    assert!(is_date("2026-12-21T09:30") && !is_date("2026-13-01") && !is_date("2026-12-21T25:00"));
  }
}
