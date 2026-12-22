//! Topics: tabs for learning or preparing for something, as SmartPrep was (plans/2026-12-19-cards-
//! schemas-topics.md, Three kinds of tab). A topic is kept in its space as topics/<id>.json: its
//! name, when it was made, and its tab's layout as it was last (the cards in it, as session.json
//! keeps a tab's), so closing its tab puts it away on Home rather than ending it. Its own cards,
//! the PDFs, Markdown and tables opened in it or its AI made in it, are the library's documents
//! marked with its id (`topic`), listed nowhere but in it (the user's choice, 2026-12-22).
//!
//! Put away, it's listed on Home among the tabs used recently, by when it was last open (`used`), not
//! apart (the user's choice, 2026-12-22: Home only lists recent tabs, with no folders).
//!
//! A topic's tab is known by its key, the topic's id (`topic-…`), so a thread's tab says whether
//! it's in one.
use crate::{plain_key, space_dir};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter};

/// Held while a topic's file is read and written back.
static KEEPING: Mutex<()> = Mutex::new(());

/// Whether a tab's key is a topic's.
pub fn is_topic(tab: &str) -> bool { tab.starts_with("topic-") }
fn dir(app: &AppHandle) -> Result<PathBuf, String> { Ok(space_dir(app).ok_or("no data folder")?.join("topics")) }
fn file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  if !plain_key(id) || !is_topic(id) { return Err("bad topic".into()); }
  Ok(dir(app)?.join(format!("{id}.json")))
}
fn write(app: &AppHandle, topic: &Value) -> Result<(), String> {
  let file = file(app, topic["id"].as_str().unwrap_or(""))?;
  fs::create_dir_all(dir(app)?).map_err(|e| e.to_string())?;
  let part = file.with_extension("json.part");
  fs::write(&part, topic.to_string()).and_then(|_| fs::rename(&part, &file)).map_err(|e| e.to_string())
}

/// A topic's name, if it's still kept.
pub fn name(app: &AppHandle, id: &str) -> Option<String> {
  let topic: Value = serde_json::from_str(&fs::read_to_string(file(app, id).ok()?).ok()?).ok()?;
  topic["name"].as_str().map(String::from)
}

/// Every topic in the space.
#[tauri::command(async)]
pub fn topics(app: AppHandle) -> Result<Vec<Value>, String> {
  let mut all: Vec<Value> = fs::read_dir(dir(&app)?).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json"))
    .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f).ok()?).ok()).filter(|t| t["id"].as_str().is_some_and(is_topic)).collect();
  all.sort_by_key(|t| t["name"].as_str().unwrap_or("").to_lowercase());
  Ok(all)
}

/// A Playground made a topic (Convert to › Topic): named `name`, the documents `own` (Markdown and
/// tables, by their documents' ids) made its own, and what the tab had (its AI, kept under its
/// key, `from`) kept under the topic's. There's no way back (the user's choice, 2026-12-19).
#[tauri::command(async)]
pub fn topic_make(app: AppHandle, from: String, name: String, own: Vec<String>) -> Result<Value, String> {
  let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
  let id = crate::space::new_id("topic");
  let topic = json!({ "id": id, "name": if name.is_empty() { "Topic".into() } else { name }, "made": crate::threads::now(), "layout": null });
  { let _held = KEEPING.lock().unwrap(); write(&app, &topic)?; }
  crate::library::make_own(&app, &own, &id)?;
  crate::manager::rekey(&app, &from, &id);
  let _ = app.emit("topics-changed", ());
  Ok(topic)
}
/// Documents opened in its tab (by their ids) made its own: PDFs, Markdown and tables (the user's
/// choice, 2026-12-22). Those another topic's stay that one's.
#[tauri::command(async)]
pub fn topic_take(app: AppHandle, id: String, own: Vec<String>) -> Result<(), String> {
  if !file(&app, &id)?.exists() { return Err("that topic is no longer kept".into()); }
  crate::library::make_own(&app, &own, &id)
}
/// Renamed, as the user asked its AI (the user's choice, 2026-12-22): its tab and Home show it.
pub fn rename(app: &AppHandle, id: &str, name: &str) -> Result<String, String> {
  let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
  if name.is_empty() { return Err("a topic needs a name".into()); }
  {
    let _held = KEEPING.lock().unwrap();
    let mut topic: Value = serde_json::from_str(&fs::read_to_string(file(app, id)?).map_err(|_| "that topic is no longer kept")?).map_err(|e| e.to_string())?;
    topic["name"] = name.clone().into();
    write(app, &topic)?;
  }
  let _ = app.emit("topics-changed", ());
  Ok(name)
}
/// Deleted, from Home, once the user's agreed (the user's choice, 2026-12-22): with its own
/// documents, its threads and what its tab kept (its AI and the record). Only one put away: its tab
/// isn't open.
#[tauri::command(async)]
pub fn topic_delete(app: AppHandle, id: String) -> Result<(), String> {
  let file = file(&app, &id)?;
  crate::library::delete_own(&app, &id)?;
  let threads: Vec<String> = fs::read_dir(crate::threads::dir(&app)?).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json"))
    .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f).ok()?).ok()).filter(|t| t["tab"] == id.as_str()).filter_map(|t| t["id"].as_str().map(String::from)).collect();
  for thread in threads { crate::manager::thread_delete(app.clone(), thread)?; }
  crate::manager::forget_tab(&app, &id);
  { let _held = KEEPING.lock().unwrap(); let _ = fs::remove_file(&file); }
  let _ = app.emit("topics-changed", ());
  Ok(())
}
/// Its tab's layout, as it is now: kept for when it's put away, or the app ends.
#[tauri::command(async)]
pub fn topic_keep(app: AppHandle, id: String, layout: Value) -> Result<(), String> {
  let _held = KEEPING.lock().unwrap();
  let mut topic: Value = serde_json::from_str(&fs::read_to_string(file(&app, &id)?).map_err(|_| "that topic is no longer kept")?).map_err(|e| e.to_string())?;
  topic["layout"] = layout;
  // (When it was last open: where it comes among the tabs used recently, on Home.)
  topic["used"] = crate::threads::now().into();
  write(&app, &topic)
}
