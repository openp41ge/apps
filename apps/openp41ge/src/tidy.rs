//! Housekeeping, in the background: a minute after the app opens, then every six hours, the data
//! nothing that's kept needs is cleared. (The user's choices, 2026-12-23: a card in a tab that's open,
//! among Home's recent tabs, or in a tab that's kept, a topic's (and a schema's, once there are
//! schemas), is kept, and everything else can go; but what's automatic deletes only the data, never
//! what says what it was, so it can be had again; removing that too is a button in Settings.)
//!
//! So far, repositories (repo.rs): a code card's, or one a card's waiting with, is kept with the card.
//! (Home's recent tabs are in session.json with the open ones; they go after 30 days, or past the 50
//! used last, as bar.html's loadSession has it, and what only they needed is cleared after.)
//!
//! And what was put aside as tabs came to keep their cards (before-tabs/, space.rs), once it's been
//! there 30 days (the user's choice, 2026-12-31).
//!
//! What it does is written down, so it can be looked back on (the user's choice, 2026-12-23): each
//! run, each repository cleared and why, each downloaded again, and what the user removed in Settings,
//! one line each in `tidy-history.jsonl` in the space, only ever added to (but the oldest past 5,000),
//! shown in Settings. Removing for good also takes what the history says of those removed (where
//! from, their commits, their cards' names), so nothing of them is left; the lines stay, saying less.
use serde_json::{json, Value};
use std::{collections::HashSet, fs, io::Write, sync::Mutex, time::Duration};
use tauri::AppHandle;

pub fn start(app: AppHandle) {
  std::thread::spawn(move || {
    std::thread::sleep(Duration::from_secs(60));
    loop {
      run(&app);
      std::thread::sleep(Duration::from_secs(6 * 60 * 60));
    }
  });
}
fn run(app: &AppHandle) {
  let Some(keep) = kept_repos(app) else {
    note(app, json!({ "what": "run", "skipped": "what’s kept couldn’t be read (the tabs, a topic or the library), so nothing was cleared" }));
    return;
  };
  let gone = crate::repo::clear(app, &keep);
  note(app, json!({ "what": "run", "kept": crate::repo::kept(app).0, "cleared": gone.len() }));
  for g in gone { note(app, json!({ "what": "cleared", "why": "no card that’s kept needed it, and your AI hadn’t used it for a day", "repo": g["repo"], "from": g["from"], "commit": g["commit"], "bytes": g["bytes"], "used": g["used"] })); }
  // (Only here, past what's kept having been read: were the new layout not whole, the old is still there.)
  if let Some(dir) = crate::space_dir(app) {
    match crate::space::clear_before_tabs(&dir, std::time::SystemTime::now()) {
      Ok(true) => note(app, json!({ "what": "before-tabs" })),
      Ok(false) => {}
      Err(e) => note(app, json!({ "what": "before-tabs", "problem": e })),
    }
  }
}

static HISTORY: Mutex<()> = Mutex::new(());
const MOST: usize = 5000;
fn history_file(app: &AppHandle) -> Option<std::path::PathBuf> { crate::space_dir(app).map(|d| d.join("tidy-history.jsonl")) }
fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
/// One thing housekeeping did, added to its history, with when.
pub fn note(app: &AppHandle, mut event: Value) {
  let Some(file) = history_file(app) else { return };
  let _held = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
  event["at"] = now_ms().into();
  let _ = fs::create_dir_all(file.parent().unwrap());
  if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&file) { let _ = writeln!(f, "{event}"); }
  // (The oldest go past MOST: checked now and then, not on every line.)
  if fs::metadata(&file).map_or(0, |m| m.len()) > 2_000_000 {
    let lines = read_history(&file);
    if lines.len() > MOST { let _ = write_history(&file, &lines[lines.len() - MOST..]); }
  }
}
fn read_history(file: &std::path::Path) -> Vec<Value> {
  fs::read_to_string(file).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}
fn write_history(file: &std::path::Path, lines: &[Value]) -> Result<(), String> {
  let part = file.with_extension("jsonl.part");
  fs::write(&part, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).map_err(|e| e.to_string())?;
  fs::rename(part, file).map_err(|e| e.to_string())
}
/// A code card's name, by its document's id or one of its drafts'.
pub fn card_name(app: &AppHandle, id: &str) -> Option<String> {
  let library = crate::library::all(app.clone()).ok()?;
  library["documents"].as_array()?.iter().find(|d| d["id"] == id || d["variations"].as_array().into_iter().flatten().flat_map(|v| v["drafts"].as_array().cloned().unwrap_or_default()).any(|x| x["id"] == id)).and_then(|d| d["name"].as_str().map(String::from))
}
/// The history, newest first, for Settings.
#[tauri::command(async)]
pub fn tidy_history(app: AppHandle) -> Vec<Value> {
  let Some(file) = history_file(&app) else { return vec![] };
  let _held = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
  let mut lines = read_history(&file);
  lines.reverse();
  lines
}

/// The cards that are kept: in the tabs open and Home's recent ones (session.json), and in topics, as
/// each was last laid out, with every document a topic has of its own.
fn kept_cards(app: &AppHandle) -> Option<Vec<Value>> {
  let session: Value = match fs::read_to_string(crate::store_dir(app)?.join("session.json")) {
    Ok(text) => serde_json::from_str(&text).ok()?, // (Not read as it should be: nothing's cleared.)
    Err(_) => json!({}),
  };
  let mut cards: Vec<Value> = session["tabs"].as_array().into_iter().flatten().flat_map(|t| t["cards"].as_array().cloned().unwrap_or_default()).collect();
  // (Every tab's, put away or not, as its record has it: tabs.rs.)
  for (_, at) in crate::place::every_tab(app) {
    let Ok(text) = fs::read_to_string(at.join("tab.json")) else { continue };
    let Ok(topic) = serde_json::from_str::<Value>(&text) else { return None };
    cards.extend(topic["layout"]["cards"].as_array().cloned().unwrap_or_default());
  }
  for d in crate::library::all(app.clone()).ok()?["documents"].as_array().into_iter().flatten().filter(|d| d["topic"].is_string() || d["tab"].is_string()) {
    for v in d["variations"].as_array().into_iter().flatten() {
      for draft in v["drafts"].as_array().into_iter().flatten() { cards.push(json!({ "kind": d["kind"], "doc": draft["id"] })); }
    }
  }
  Some(cards)
}
/// The repositories kept cards need: a code card's (each draft's, as its file says) and the one a
/// code card's waiting with. None if what's kept can't be known, so nothing's cleared.
fn kept_repos(app: &AppHandle) -> Option<HashSet<String>> {
  let mut keep = HashSet::new();
  for c in kept_cards(app)? {
    if let Some(r) = c["repo"].as_str() { keep.insert(r.to_string()); }
    // (A waiting card kept before `repo` was: from its page's address.)
    if let Some(r) = c["url"].as_str().and_then(|u| u.split_once("repo=")).map(|(_, r)| r.split('&').next().unwrap_or("")) { keep.insert(r.to_string()); }
    if c["kind"] != "code" { continue; }
    let Some(doc) = c["doc"].as_str() else { continue };
    let Ok(file) = crate::doc_file(app, doc, crate::code::EXT) else { continue };
    if let Ok(text) = fs::read_to_string(file) {
      if let Some(r) = serde_json::from_str::<Value>(&text).ok().and_then(|d| d["repo"].as_str().map(String::from)) { keep.insert(r); }
    }
  }
  Some(keep)
}

/// What's kept on this Mac for code, for Settings: repositories downloaded and how much they take,
/// those cleared, and the code cards of those.
#[tauri::command(async)]
pub fn tidy_state(app: AppHandle) -> Value {
  let (ready, cleared, bytes) = crate::repo::kept(&app);
  json!({ "repos": ready, "bytes": bytes, "cleared": cleared, "cards": cleared_cards(&app).len() })
}
/// The code cards whose repositories are cleared, by their documents' ids: none of them kept, or the
/// repository wouldn't be.
fn cleared_cards(app: &AppHandle) -> Vec<String> {
  let cleared: HashSet<String> = crate::repo::repos(app.clone()).as_array().into_iter().flatten().filter(|r| r["state"] == "cleared").filter_map(|r| r["id"].as_str().map(String::from)).collect();
  if cleared.is_empty() { return vec![]; }
  let library = crate::library::all(app.clone()).unwrap_or_default();
  library["documents"].as_array().into_iter().flatten().filter(|d| d["kind"] == "code").filter(|d| {
    d["variations"].as_array().into_iter().flatten().flat_map(|v| v["drafts"].as_array().cloned().unwrap_or_default()).any(|draft| {
      draft["id"].as_str().and_then(|id| crate::doc_file(app, id, crate::code::EXT).ok()).and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some_and(|c| c["repo"].as_str().is_some_and(|r| cleared.contains(r)))
    })
  }).filter_map(|d| d["id"].as_str().map(String::from)).collect()
}
/// Everything cleared, forgotten for good, as the user asked in Settings: the code cards of the
/// repositories cleared, then what was known of those. (Asked first, there.)
#[tauri::command(async)]
pub fn tidy_forget(app: AppHandle) -> Result<Value, String> {
  let cards = cleared_cards(&app);
  let names: HashSet<String> = cards.iter().filter_map(|c| card_name(&app, c)).collect();
  for id in &cards { crate::library::library_change(app.clone(), json!({ "do": "delete", "id": id }))?; }
  let repos = crate::repo::forget_cleared(&app)?;
  forget_in_history(&app, &repos.iter().cloned().collect(), &names);
  note(&app, json!({ "what": "removed", "cards": cards.len(), "repos": repos.len() }));
  Ok(json!({ "cards": cards.len(), "repos": repos.len() }))
}
/// Takes out what lines say of the repositories (by id) and cards (by name) removed; says if any changed.
fn wipe(lines: &mut [Value], repos: &HashSet<String>, cards: &HashSet<String>) -> bool {
  let mut changed = false;
  for l in lines.iter_mut() {
    if l["removed"] != true && l["repo"].as_str().is_some_and(|r| repos.contains(r)) {
      for k in ["from", "commit", "card"] { l.as_object_mut().map(|o| o.remove(k)); }
      l["removed"] = true.into();
      changed = true;
    } else if l["card"].as_str().is_some_and(|c| cards.contains(c)) {
      l.as_object_mut().map(|o| o.remove("card"));
      changed = true;
    }
  }
  changed
}
/// What the history says of the repositories removed for good, and of their cards, taken out of it:
/// the lines stay, marked as of one since removed.
fn forget_in_history(app: &AppHandle, repos: &HashSet<String>, cards: &HashSet<String>) {
  let Some(file) = history_file(app) else { return };
  let _held = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
  let mut lines = read_history(&file);
  let changed = wipe(&mut lines, repos, cards);
  if changed { let _ = write_history(&file, &lines); }
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn removing_takes_what_the_history_says_of_them() {
    let mut lines = vec![
      json!({ "what": "cleared", "repo": "r-1", "from": "https://github.com/a/b", "commit": "abc", "bytes": 5 }),
      json!({ "what": "again", "repo": "r-1", "from": "https://github.com/a/b", "commit": "abc", "card": "Its parts" }),
      json!({ "what": "again", "repo": "r-2", "from": "https://github.com/c/d", "commit": "def", "card": "Gone card" }),
      json!({ "what": "run", "kept": 1, "cleared": 1 }),
    ];
    let repos: HashSet<String> = ["r-1".to_string()].into();
    let cards: HashSet<String> = ["Gone card".to_string()].into();
    assert!(wipe(&mut lines, &repos, &cards));
    let text = serde_json::to_string(&lines).unwrap();
    assert!(!text.contains("github.com/a/b") && !text.contains("abc") && !text.contains("Its parts") && !text.contains("Gone card"));
    assert_eq!(lines[0]["removed"], true);
    assert_eq!(lines[0]["bytes"], 5);
    assert_eq!(lines[2]["from"], "https://github.com/c/d");
    assert_eq!(lines.len(), 4);
    assert!(!wipe(&mut lines, &repos, &cards));
  }
}
