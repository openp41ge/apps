//! Where a space keeps things, since tabs were made to keep their own cards (the user's choice,
//! 2026-12-29: plans/2026-12-29-extensions.md, "Tabs keep their cards; resources are shared").
//!
//! - **resources/**: what every tab can use. docs/, the files of the documents (PDFs and Markdown,
//!   whose drafts are the file, so shared too) and of the tables (databases); library/, what's known
//!   of each; repos/, the repositories downloaded.
//! - **tabs/<key>/**: a tab's own. docs/ and library/, its cards' own data (diagrams and code cards);
//!   threads/, its threads; manager.json and manager.jsonl, its manager's AI and record; topic.json,
//!   if it's a topic.
//!
//! A tab's own file is found by its id wherever it is, through an index of the tabs' folders, made
//! the first time it's asked for and kept up to date as files are written.
use crate::{plain_key, space_dir};
use std::{collections::HashMap, fs, path::PathBuf, sync::Mutex};
use tauri::AppHandle;

pub fn resources(app: &AppHandle) -> Result<PathBuf, String> { Ok(space_dir(app).ok_or("no data folder")?.join("resources")) }
pub fn tabs(app: &AppHandle) -> Result<PathBuf, String> { Ok(space_dir(app).ok_or("no data folder")?.join("tabs")) }
pub fn tab(app: &AppHandle, key: &str) -> Result<PathBuf, String> {
  if !plain_key(key) { return Err("bad tab".into()); }
  Ok(tabs(app)?.join(key))
}
/// Every tab that has a folder, by its key.
pub fn every_tab(app: &AppHandle) -> Vec<(String, PathBuf)> {
  let Ok(dir) = tabs(app) else { return Vec::new() };
  fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).filter_map(|e| { let key = e.file_name().to_string_lossy().into_owned(); plain_key(&key).then(|| (key, e.path())) }).collect()
}

/// What's a tab's own, by id: a document's files (docs/) or a thread's, and the tab it's in.
#[derive(Default)]
struct Index { docs: HashMap<String, String>, threads: HashMap<String, String> }
static INDEX: Mutex<Option<Index>> = Mutex::new(None);
fn with<T>(app: &AppHandle, f: impl FnOnce(&mut Index) -> T) -> T {
  let mut held = INDEX.lock().unwrap_or_else(|e| e.into_inner());
  let index = held.get_or_insert_with(|| {
    let mut index = Index::default();
    for (key, dir) in every_tab(app) {
      for (what, into) in [("docs", &mut index.docs), ("threads", &mut index.threads)] {
        for f in fs::read_dir(dir.join(what)).into_iter().flatten().flatten() {
          let name = f.file_name().to_string_lossy().into_owned();
          if let Some(id) = name.split('.').next().filter(|id| plain_key(id)) { into.insert(id.to_string(), key.clone()); }
        }
      }
    }
    index
  });
  f(index)
}

/// The folder a document's files are in: its tab's, if it's a tab's own, else the shared one.
pub fn docs_of(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  match with(app, |i| i.docs.get(id).cloned()) { Some(key) => Ok(tab(app, &key)?.join("docs")), None => Ok(resources(app)?.join("docs")) }
}
/// A document's files from now on a tab's own (written there by `docs_of`).
pub fn own_doc(app: &AppHandle, id: &str, key: &str) { if plain_key(id) && plain_key(key) { with(app, |i| { i.docs.insert(id.into(), key.into()); }); } }
/// The tab a document's files are in, if they're a tab's own.
pub fn doc_tab(app: &AppHandle, id: &str) -> Option<String> { with(app, |i| i.docs.get(id).cloned()) }
/// A tab's threads' folder.
pub fn threads_in(app: &AppHandle, key: &str) -> Result<PathBuf, String> { Ok(tab(app, key)?.join("threads")) }
/// The tab a thread is kept in, if it's kept.
pub fn thread_tab(app: &AppHandle, id: &str) -> Option<String> { with(app, |i| i.threads.get(id).cloned()) }
pub fn own_thread(app: &AppHandle, id: &str, key: Option<&str>) {
  with(app, |i| match key { Some(k) if plain_key(k) => { i.threads.insert(id.into(), k.into()); } _ => { i.threads.remove(id); } });
}
/// Every thread's file, in every tab.
pub fn every_thread(app: &AppHandle) -> Vec<PathBuf> {
  every_tab(app).into_iter().flat_map(|(_, dir)| fs::read_dir(dir.join("threads")).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json")).collect::<Vec<_>>()).collect()
}
/// The tab threads with no tab are kept in (those from before threads said which), made as it's needed.
pub const LOOSE: &str = crate::space::LOOSE;

/// A tab's folder, kept under another key (a Playground made a topic's): moved whole, or what's in
/// it moved into the other's, never over a file that's there. Its threads are left: they move as
/// they're kept, by the tab they say they're in.
pub fn rekey(app: &AppHandle, from: &str, to: &str) {
  let (Ok(old), Ok(new)) = (tab(app, from), tab(app, to)) else { return };
  if !old.exists() || from == to { return; }
  let mut held = INDEX.lock().unwrap_or_else(|e| e.into_inner());
  let _ = fs::create_dir_all(&new);
  for part in fs::read_dir(&old).into_iter().flatten().flatten() {
    let name = part.file_name();
    if name == "threads" { continue; }
    let to = new.join(&name);
    if !to.exists() { let _ = fs::rename(part.path(), &to); continue; }
    if part.path().is_dir() {
      for f in fs::read_dir(part.path()).into_iter().flatten().flatten() { if !to.join(f.file_name()).exists() { let _ = fs::rename(f.path(), to.join(f.file_name())); } }
    }
  }
  // (Found again as it's next asked for.)
  *held = None;
}
/// A tab's folder deleted, with all that's left in it (tabs.rs's `delete` has stopped what it ran).
pub fn forget_tab(app: &AppHandle, key: &str) -> Result<(), String> {
  let dir = tab(app, key)?;
  let mut held = INDEX.lock().unwrap_or_else(|e| e.into_inner());
  if dir.exists() { fs::remove_dir_all(&dir).map_err(|e| e.to_string())?; }
  *held = None;
  Ok(())
}
