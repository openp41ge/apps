//! The AI's suggestions for a document (the user's design, 2026-12-19, see
//! plans/2026-12-18-threads.md): each a thread of its own, about the passage it would change, with
//! `suggestion`: { batch (those made together), thread (where they were asked for), now (the wording
//! it'd have), state: open, accepted or rejected, applied }. Only the user decides; once the last of a
//! batch is decided, those accepted are asked for, as one new draft, in the thread they came from.
use crate::{manager, reading::Place, threads::{self, change, now, read}};
use serde_json::{json, Value};
use std::{collections::HashMap, fs, sync::Mutex};
use tauri::{AppHandle, Webview};

fn all(app: &AppHandle) -> Vec<Value> {
  threads::dir(app).ok().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json"))
    .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f.path()).ok()?).ok()).filter(|t| t["suggestion"].is_object()).collect()
}
/// Those asked for in a thread.
pub fn asked_in(app: &AppHandle, thread: &str) -> Vec<String> { all(app).iter().filter(|t| t["suggestion"]["thread"] == thread).filter_map(|t| t["id"].as_str().map(String::from)).collect() }
/// The one a thread is, if the user could still decide it.
pub fn open_one(app: &AppHandle, thread: &str) -> Option<Value> { read(app, thread).ok().filter(|t| t["suggestion"]["state"] == "open") }

/// Whether a passage runs into one that already has a suggestion waiting.
fn taken(all: &[Value], at: &Place) -> bool {
  all.iter().any(|t| t["suggestion"]["state"] == "open" && t["about"]["doc"] == at.print && t["about"]["parts"].as_array().into_iter().flatten().any(|p| p["page"] == at.page && p["start"].as_u64() < Some(at.end) && p["end"].as_u64() > Some(at.start)))
}
pub struct New<'a> { pub at: Place, pub doc: &'a str, pub title: String, pub now: String, pub why: String }
/// Where it's made from: the tab and its AI, the thread it was asked for in, and the task at work.
pub struct From<'a> { pub tab: &'a str, pub ai: &'a str, pub thread: &'a str, pub batch: &'a str }
pub fn make(app: &AppHandle, from: &From, one: New) -> Result<String, String> {
  if taken(&all(app), &one.at) { return Err("there’s already a suggestion about some of that passage".into()); }
  let id = manager::new_id("t");
  let thread = json!({ "version": 2, "id": id, "title": one.title, "ai": from.ai, "seen": [from.ai], "tab": from.tab, "started": now(), "used": now(),
    "about": { "doc": one.at.print, "kind": if one.at.print.starts_with("note:") { "note" } else { "pdf" }, "title": one.doc, "parts": [{ "page": one.at.page, "start": one.at.start, "end": one.at.end, "text": one.at.text }] },
    "suggestion": { "batch": from.batch, "thread": from.thread, "now": one.now, "state": "open" },
    "messages": [{ "id": "m1", "by": from.ai, "text": one.why, "at": now() }] });
  threads::write(app, &thread)?;
  manager::tell(app, &thread);
  Ok(id)
}
/// Its wording changed, as the user asked in its thread.
pub fn revise(app: &AppHandle, id: &str, wording: &str) -> Result<(), String> {
  let mut done = false;
  change(app, id, |t| if t["suggestion"]["state"] == "open" { t["suggestion"]["now"] = wording.into(); done = true; })?;
  if done { Ok(()) } else { Err("the user has decided this one already".into()) }
}

/// What's shown of some of them in a list, in the order they come in the document.
#[tauri::command(async)]
pub fn suggestions(app: AppHandle, ids: Vec<String>) -> Vec<Value> {
  let mut all: Vec<Value> = ids.iter().filter_map(|id| read(&app, id).ok()).collect();
  all.sort_by_key(|t| (t["about"]["parts"][0]["page"].as_u64(), t["about"]["parts"][0]["start"].as_u64()));
  all.iter().map(|t| json!({ "id": t["id"], "title": t["title"], "about": t["about"], "suggestion": t["suggestion"] })).collect()
}

/// The suggestions the user has still to decide on that are about one of some drafts (by id), each
/// with the draft's. (A draft's file never changes, so what it's known by is worked out once.)
fn waiting(app: &AppHandle, all: Vec<Value>, drafts: &[String]) -> Vec<(String, Value)> {
  static PRINTS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
  let open: Vec<Value> = all.into_iter().filter(|t| t["suggestion"]["state"] == "open").collect();
  if open.is_empty() { return Vec::new(); }
  let mut known = PRINTS.lock().unwrap_or_else(|e| e.into_inner());
  let known = known.get_or_insert_default();
  for id in drafts {
    if known.contains_key(id) { continue; }
    if let Some(print) = crate::library::print(app, id) { known.insert(id.clone(), print); }
  }
  open.into_iter().filter_map(|t| { let draft = drafts.iter().find(|id| known.get(*id).is_some_and(|p| t["about"]["doc"] == *p))?.clone(); Some((draft, t)) }).collect()
}
/// Of some drafts, those with any, for the document card to say so.
#[tauri::command(async)]
pub fn suggestions_open(app: AppHandle, drafts: Vec<String>) -> Vec<String> {
  let open = waiting(&app, all(&app), &drafts);
  drafts.into_iter().filter(|id| open.iter().any(|(d, _)| d == id)).collect()
}
/// How the tabs' threads stand, for each tab to say so: the tabs with any (`tabs`: each thread's id
/// and its tab), and the suggestions waiting for the user, about the library's drafts.
#[tauri::command(async)]
pub fn threads_stand(app: AppHandle, drafts: Vec<String>) -> Value {
  let every: Vec<Value> = threads::dir(&app).ok().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json"))
    .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f.path()).ok()?).ok()).collect();
  let tabs: serde_json::Map<String, Value> = every.iter().filter(|t| t["tab"].is_string()).filter_map(|t| Some((t["id"].as_str()?.to_string(), t["tab"].clone()))).collect();
  let open: Vec<Value> = waiting(&app, every.into_iter().filter(|t| t["suggestion"].is_object()).collect(), &drafts).into_iter()
    .map(|(draft, t)| json!({ "id": t["id"], "title": t["title"], "tab": t["tab"], "draft": draft })).collect();
  json!({ "tabs": tabs, "open": open })
}

/// The same, of all those made with one, for going on to the next.
#[tauri::command(async)]
pub fn suggestions_with(app: AppHandle, id: String) -> Vec<Value> {
  let Ok(one) = read(&app, &id) else { return Vec::new() };
  let ids = all(&app).iter().filter(|t| t["suggestion"]["batch"] == one["suggestion"]["batch"]).filter_map(|t| t["id"].as_str().map(String::from)).collect();
  suggestions(app, ids)
}

/// The user's decision, in its card. Gives how many of its batch are left to decide.
#[tauri::command(async)]
pub fn suggestion_decide(app: AppHandle, webview: Webview, id: String, state: String) -> Result<usize, String> {
  static ONE: Mutex<()> = Mutex::new(());
  let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
  if !["open", "accepted", "rejected"].contains(&&*state) { return Err("no such decision".into()); }
  let tab = manager::tab_with(webview.label())?;
  let t = read(&app, &id)?;
  if !t["suggestion"].is_object() { return Err("that isn’t a suggestion".into()); }
  if t["suggestion"]["applied"] == true { return Err("It’s already been settled with the others.".into()); }
  change(&app, &id, |t| t["suggestion"]["state"] = state.as_str().into())?;
  let mut batch = all(&app);
  batch.retain(|o| o["suggestion"]["batch"] == t["suggestion"]["batch"]);
  let left = batch.iter().filter(|o| o["suggestion"]["state"] == "open").count();
  if left > 0 { return Ok(left); }
  batch.retain(|o| o["suggestion"]["applied"] != true);
  let (wanted, about) = to_apply(&mut batch);
  if !wanted.is_empty() {
    let words = if wanted.len() == 1 { "Write the next draft with the suggestion I accepted.".to_string() } else { format!("Write the next draft with the {} suggestions I accepted.", wanted.len()) };
    manager::ask_for(&app, &tab, t["suggestion"]["thread"].as_str().unwrap_or(""), &words, json!({ "document": about, "changes": wanted }))?;
  }
  for o in &batch { let _ = change(&app, o["id"].as_str().unwrap_or(""), |t| t["suggestion"]["applied"] = true.into()); }
  Ok(0)
}
/// What's to be changed, in the order it comes in the document, and which that is.
fn to_apply(batch: &mut [Value]) -> (Vec<Value>, Value) {
  batch.sort_by_key(|t| (t["about"]["parts"][0]["page"].as_u64(), t["about"]["parts"][0]["start"].as_u64()));
  (batch.iter().filter(|t| t["suggestion"]["state"] == "accepted").map(|t| json!({ "page": t["about"]["parts"][0]["page"], "was": t["about"]["parts"][0]["text"], "now": t["suggestion"]["now"] })).collect(),
    batch.first().map_or(Value::Null, |t| t["about"]["title"].clone()))
}

#[cfg(test)]
mod tests {
  use super::*;
  fn one(page: u64, start: u64, state: &str) -> Value { json!({ "about": { "doc": "p", "title": "CV", "parts": [{ "page": page, "start": start, "end": start + 10, "text": format!("{page}.{start}") }] }, "suggestion": { "state": state, "now": "x" } }) }
  #[test]
  fn only_whats_accepted_is_asked_for_in_order() {
    let (wanted, about) = to_apply(&mut [one(2, 5, "accepted"), one(1, 50, "rejected"), one(1, 9, "accepted")]);
    assert_eq!((wanted.iter().map(|w| w["was"].as_str().unwrap()).collect::<Vec<_>>(), about), (vec!["1.9", "2.5"], json!("CV")));
  }
  #[test]
  fn one_waiting_at_a_time_on_a_passage() {
    let at = |start, end| Place { print: "p".into(), page: 1, start, end, text: String::new() };
    let all = [one(1, 20, "open"), one(1, 40, "rejected")];
    assert!(taken(&all, &at(25, 60)) && !taken(&all, &at(30, 60)) && !taken(&all, &at(5, 20)));
  }
}
