//! Tabs and their types (the user's choice, 2026-12-29: plans/2026-12-29-extensions.md, Tab types).
//!
//! Every tab has a record in its folder, tabs/<key>/tab.json (place.rs): { key, type, name, made,
//! used, layout (its cards as they were last laid out, as the window keeps them) }. A topic's has
//! its id too (topic.rs). Every tab's is kept as it changes, so none waits on the window to be
//! kept, and after a restart they're all on Home, put away.
//!
//! A tab's type is "playground", the one the app has (it can't be deleted, the user's choice), or
//! one the user made, kept in the space as types/<id>.json: { id, name, cards (the kinds of card
//! that can be made in it; web pages and threads always can, the user's choice) }. "topic" is one
//! of theirs, made for the topics there were. A Playground goes a week after it was last used, with
//! everything of its own; a tab of any other type is saved, until it's deleted (the user's choice,
//! 2026-12-29). Deleting one takes its cards and their own data, never the files, tables and
//! repositories they show.
use crate::{place, plain_key, space_dir};
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter};

pub const PLAYGROUND: &str = "playground";
/// The kinds of card a type can offer, besides web pages and threads.
/// (The app's own, and every installed extension's, before code.)
pub fn kinds() -> Vec<String> { ["pdf", "note", "table"].iter().map(|s| s.to_string()).chain(crate::extension::card_kinds()).chain(Some("code".into())).collect() }
/// Whether a card's own data, kept in its tab's folder, goes with it to another tab (a code card's,
/// an extension's), rather than a file every tab shares.
fn own_data(kind: &str) -> bool { kind == "code" || crate::extension::is_kind(kind) }

/// Held while a record is read and written back.
static KEEPING: Mutex<()> = Mutex::new(());

fn record_file(app: &AppHandle, key: &str) -> Result<PathBuf, String> { Ok(place::tab(app, key)?.join("tab.json")) }
pub fn read(app: &AppHandle, key: &str) -> Option<Value> { serde_json::from_str(&fs::read_to_string(record_file(app, key).ok()?).ok()?).ok() }
pub fn write(app: &AppHandle, record: &Value) -> Result<(), String> {
  let file = record_file(app, record["key"].as_str().unwrap_or(""))?;
  fs::create_dir_all(file.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
  let part = file.with_extension("json.part");
  fs::write(&part, record.to_string()).and_then(|_| fs::rename(&part, &file)).map_err(|e| e.to_string())
}
/// Changes a tab's record, made if there's none: with `f`, held meanwhile.
pub fn change(app: &AppHandle, key: &str, f: impl FnOnce(&mut Value)) -> Result<Value, String> {
  let _held = KEEPING.lock().unwrap_or_else(|e| e.into_inner());
  let mut record = read(app, key).unwrap_or_else(|| json!({ "key": key, "type": PLAYGROUND, "made": crate::threads::now() }));
  f(&mut record);
  record["key"] = key.into();
  write(app, &record)?;
  Ok(record)
}
pub fn type_of(app: &AppHandle, key: &str) -> String { read(app, key).and_then(|r| r["type"].as_str().map(String::from)).unwrap_or_else(|| PLAYGROUND.into()) }

/// Every tab's record, but those of Playgrounds whose week is up, which go (`open`: the tabs open
/// now, which never do).
#[tauri::command(async)]
pub fn tabs_kept(app: AppHandle, open: Vec<String>) -> Vec<Value> {
  let now = crate::threads::now();
  let mut all = Vec::new();
  for (key, _) in place::every_tab(&app) {
    let Some(record) = read(&app, &key) else { continue };
    let used = record["used"].as_u64().unwrap_or(now);
    if record["type"] == PLAYGROUND && !open.contains(&key) && now.saturating_sub(used) > crate::space::PLAYGROUND_DAYS * 86_400_000 {
      if let Err(e) = delete(&app, &key) { eprintln!("tabs: {key} not gone: {e}"); }
      continue;
    }
    all.push(record);
  }
  all.sort_by_key(|r| std::cmp::Reverse(r["used"].as_u64().unwrap_or(0)));
  all
}
/// A tab's layout as it is now (`layout`, null if it has no cards to keep), and when it was used.
#[tauri::command(async)]
pub fn tab_keep(app: AppHandle, key: String, layout: Value, used: Option<u64>) -> Result<(), String> {
  change(&app, &key, |r| { r["layout"] = layout; r["used"] = used.unwrap_or_else(crate::threads::now).into(); }).map(|_| ())
}
/// A tab made a type's (Save as…): its key stays, and everything of its own with it.
#[tauri::command(async)]
pub fn tab_retype(app: AppHandle, key: String, to: String, name: Option<String>) -> Result<Value, String> {
  if to != PLAYGROUND && type_read(&app, &to).is_none() { return Err("there’s no such type of tab".into()); }
  let record = change(&app, &key, |r| { r["type"] = to.into(); if let Some(name) = name.map(|n| clean(&n)).filter(|n| !n.is_empty()) { r["name"] = name.into(); } })?;
  let _ = app.emit("tabs-changed", ());
  Ok(record)
}
/// A tab renamed (a saved one's, from its menu or by its AI).
#[tauri::command(async)]
pub fn tab_rename(app: AppHandle, key: String, name: String) -> Result<Value, String> {
  let name = clean(&name);
  if name.is_empty() { return Err("a tab needs a name".into()); }
  let record = change(&app, &key, |r| r["name"] = name.into())?;
  let _ = app.emit("tabs-changed", ());
  Ok(record)
}
fn clean(name: &str) -> String { name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect() }

/// A tab deleted, once the user's agreed (or a Playground's week up), with everything of its own:
/// its threads (their work stopped, and their words out of every record), its cards' own data, its
/// manager's files and its record. What it showed of the files, tables and repositories stays,
/// as it is, listed for every tab (a topic's own, no longer only its).
pub fn delete(app: &AppHandle, key: &str) -> Result<(), String> {
  if !plain_key(key) { return Err("bad tab".into()); }
  for f in fs::read_dir(place::threads_in(app, key)?).into_iter().flatten().flatten() {
    if let Some(id) = f.path().file_stem().map(|s| s.to_string_lossy().into_owned()) { let _ = crate::manager::thread_delete(app.clone(), id); }
  }
  crate::library::delete_tab(app, key)?;
  crate::manager::forget_tab(app, key);
  place::forget_tab(app, key)?;
  Ok(())
}
#[tauri::command(async)]
pub fn tab_delete(app: AppHandle, key: String) -> Result<(), String> {
  delete(&app, &key)?;
  let _ = app.emit("tabs-changed", ());
  let _ = app.emit("topics-changed", ());
  Ok(())
}

// --- Types ---------------------------------------------------------------------------------------

fn types_dir(app: &AppHandle) -> Result<PathBuf, String> { Ok(space_dir(app).ok_or("no data folder")?.join("types")) }
fn type_file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  if !plain_key(id) || id == PLAYGROUND { return Err("bad type".into()); }
  Ok(types_dir(app)?.join(format!("{id}.json")))
}
fn type_read(app: &AppHandle, id: &str) -> Option<Value> { serde_json::from_str(&fs::read_to_string(type_file(app, id).ok()?).ok()?).ok() }
/// The Playground's, as the app has it: every kind of card.
fn playground() -> Value { json!({ "id": PLAYGROUND, "name": "Playground", "cards": kinds(), "fixed": true }) }
/// The topics' type, made for the topics there were (the user's choice, 2026-12-29): as they were,
/// every kind of card.
fn topic_type() -> Value { json!({ "id": "topic", "name": "Topic", "cards": kinds() }) }

/// Every type of tab: the Playground first, then the user's by name.
#[tauri::command(async)]
pub fn tab_types(app: AppHandle) -> Vec<Value> {
  if let Ok(file) = type_file(&app, "topic") { if !file.exists() { let _ = save_type(&app, &topic_type()); } }
  let mut theirs: Vec<Value> = fs::read_dir(types_dir(&app).unwrap_or_default()).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json"))
    .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f).ok()?).ok()).filter(|t| t["id"].as_str().is_some_and(plain_key)).collect();
  theirs.sort_by_key(|t| t["name"].as_str().unwrap_or("").to_lowercase());
  let mut all = vec![playground()];
  all.extend(theirs);
  all
}
fn save_type(app: &AppHandle, t: &Value) -> Result<(), String> {
  let file = type_file(app, t["id"].as_str().unwrap_or(""))?;
  fs::create_dir_all(types_dir(app)?).map_err(|e| e.to_string())?;
  let part = file.with_extension("json.part");
  fs::write(&part, t.to_string()).and_then(|_| fs::rename(&part, &file)).map_err(|e| e.to_string())
}
/// A type made or changed, from Settings: its name, and the cards that can be made in it. (`id`
/// none: a new one.)
#[tauri::command(async)]
pub fn tab_type_save(app: AppHandle, id: Option<String>, name: String, cards: Vec<String>) -> Result<Value, String> {
  let name = clean(&name);
  if name.is_empty() { return Err("a type of tab needs a name".into()); }
  if name.eq_ignore_ascii_case("playground") { return Err("Playground is the app’s own".into()); }
  let cards: Vec<String> = kinds().into_iter().filter(|k| cards.iter().any(|c| c == k)).collect();
  let id = match id { Some(id) if id == PLAYGROUND => return Err("the Playground can’t be changed".into()), Some(id) => id, None => crate::space::new_id("type") };
  let mut t = type_read(&app, &id).unwrap_or_else(|| json!({ "id": id, "made": crate::threads::now() }));
  t["name"] = name.into();
  t["cards"] = json!(cards);
  save_type(&app, &t)?;
  let _ = app.emit("tabs-changed", ());
  Ok(t)
}
/// A type deleted, from Settings, once the user's agreed: only one no tab is of (the Playground never).
#[tauri::command(async)]
pub fn tab_type_delete(app: AppHandle, id: String) -> Result<(), String> {
  let file = type_file(&app, &id).map_err(|_| "the Playground can’t be deleted".to_string())?;
  let used = place::every_tab(&app).into_iter().filter(|(k, _)| read(&app, k).is_some_and(|r| r["type"] == id.as_str())).count();
  if used > 0 { return Err(format!("{used} tab{} {} of it: delete or change {} first", if used == 1 { "" } else { "s" }, if used == 1 { "is" } else { "are" }, if used == 1 { "it" } else { "them" })); }
  fs::remove_file(file).map_err(|e| e.to_string())?;
  let _ = app.emit("tabs-changed", ());
  Ok(())
}
/// How many tabs are of each type.
#[tauri::command(async)]
pub fn tab_type_counts(app: AppHandle) -> Value {
  let mut counts = serde_json::Map::new();
  for (k, _) in place::every_tab(&app) { let Some(r) = read(&app, &k) else { continue }; let t = r["type"].as_str().unwrap_or(PLAYGROUND).to_string(); let n = counts.get(&t).and_then(Value::as_u64).unwrap_or(0); counts.insert(t, (n + 1).into()); }
  Value::Object(counts)
}

/// Asks the user, in a box of the app's own, before something that can't be undone or that they
/// may not mean (deleting a tab, copying a card into another): `head` the question, `body` what
/// it means, `yes` the button that does it (the first, which Return chooses), with Cancel beside it.
#[tauri::command(async)]
pub fn ask_sure(app: AppHandle, head: String, body: String, yes: String) -> bool {
  let (say, heard) = std::sync::mpsc::channel();
  let _ = app.run_on_main_thread(move || {
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
    use objc2_foundation::{MainThreadMarker, NSString};
    let Some(mtm) = MainThreadMarker::new() else { let _ = say.send(false); return };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&head));
    alert.setInformativeText(&NSString::from_str(&body));
    alert.addButtonWithTitle(&NSString::from_str(&yes));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    let _ = say.send(alert.runModal() == NSAlertFirstButtonReturn);
  });
  heard.recv().unwrap_or(false)
}

/// A card copied into another tab (`to`, its key), as it's dragged there and the user's agreed
/// (the user's choice, 2026-12-29): what's its own copied with it, a thread's words or a diagram's
/// or code card's drafts, under new ids, the other tab's own; a web page, a file or a table needs
/// nothing, being shared. The copy's { doc, thread }.
#[tauri::command(async)]
pub fn card_copy(app: AppHandle, kind: String, doc: Option<String>, thread: Option<String>, to: String) -> Result<Value, String> {
  if !plain_key(&to) { return Err("bad tab".into()); }
  let doc = match doc { Some(d) if own_data(&kind) => Some(crate::library::copy_to_tab(&app, &d, &to)?), d => d };
  let thread = match thread {
    Some(id) => {
      let mut t = crate::threads::read(&app, &id)?;
      let new = crate::space::new_id("t");
      t["id"] = new.clone().into();
      t["tab"] = to.clone().into();
      // (Not what's under way there: that goes on in the one it was copied from.)
      for m in t["messages"].as_array_mut().into_iter().flatten() { if matches!(m["state"].as_str(), Some("working" | "waiting" | "queued")) { m["state"] = "cancelled".into(); } }
      crate::threads::write(&app, &t)?;
      Some(new)
    }
    None => None,
  };
  Ok(json!({ "doc": doc, "thread": thread }))
}

/// The tab a thread's in, for a link to it (it's in no other: the user's choice, 2026-12-29).
#[tauri::command(async)]
pub fn thread_home(app: AppHandle, id: String) -> Option<String> {
  crate::threads::read(&app, &id).ok()?["tab"].as_str().filter(|t| plain_key(t)).map(String::from)
}

/// The kinds of card a tab can make, by its type (none: a type that's gone, any).
pub fn makes(app: &AppHandle, key: &str) -> Option<Vec<String>> {
  let kind = if crate::topic::is_topic(key) { "topic".to_string() } else { type_of(app, key) };
  if kind == PLAYGROUND { return None; }
  let t = type_read(app, &kind)?;
  Some(t["cards"].as_array()?.iter().filter_map(|c| c.as_str().map(String::from)).collect())
}

/// Asks the user to choose, in a box of the app's own: `head` the question, `body` what it means,
/// `choices` its buttons (the first, which Return chooses), with Cancel after them. The one chosen
/// (by its place), or none for Cancel.
#[tauri::command(async)]
pub fn ask_choice(app: AppHandle, head: String, body: String, choices: Vec<String>) -> Option<usize> {
  let (say, heard) = std::sync::mpsc::channel();
  let n = choices.len();
  let _ = app.run_on_main_thread(move || {
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
    use objc2_foundation::{MainThreadMarker, NSString};
    let Some(mtm) = MainThreadMarker::new() else { let _ = say.send(None); return };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&head));
    alert.setInformativeText(&NSString::from_str(&body));
    for c in &choices { alert.addButtonWithTitle(&NSString::from_str(c)); }
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    let at = (alert.runModal() - NSAlertFirstButtonReturn) as usize;
    let _ = say.send((at < n).then_some(at));
  });
  heard.recv().ok().flatten()
}
/// A card moved into another tab (`to`), as it's dragged there and the user's chosen Move (the
/// user's choice, 2026-12-29): what's its own goes with it, a diagram's or code card's drafts to
/// that tab's folder. (A thread goes as it's kept: by the tab it's in, which its card says.)
#[tauri::command(async)]
pub fn card_move(app: AppHandle, kind: String, doc: Option<String>, to: String) -> Result<(), String> {
  if !plain_key(&to) { return Err("bad tab".into()); }
  if let Some(d) = doc.filter(|_| own_data(&kind)) { crate::library::move_to_tab(&app, &d, &to)?; }
  Ok(())
}
