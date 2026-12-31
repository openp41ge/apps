//! Spaces: everything the user keeps is in one, and nothing refers from one to another, not even
//! through an AI (the user's choice, 2026-12-22: plans/2026-12-19-cards-schemas-topics.md, Spaces).
//! **Local** is this Mac's alone, never synced, and all there is yet; each account the user signs
//! into will have one of its own, for backups and syncing later. (Not macOS's Spaces, the desktops,
//! which main.rs's `watch_spaces` is about.)
//!
//! On disk, a space is a folder, spaces/<name>/ in the app's data: its library (a file for each
//! document and each folder, library.rs), its documents' files (docs/), its threads, its tabs'
//! managers and its AIs' own folders (ai/). Only the app's own is outside them: the window's tabs
//! (session.json) and their snapshots, and the update track.
use std::{fs, io::Read, path::{Path, PathBuf}, sync::Once};

/// The space there always is, its folder's name and its name in links. No other space is ever
/// named it: an account's is named by an id of its own (`s-<random>`). (The user's, 2026-12-22.)
pub const LOCAL: &str = "local";
/// What was the app's data's own before there were spaces, and is the Local space's now.
const MOVED: &[&str] = &["docs", "threads", "managers", "ai"];

/// The Local space's folder, made ready the first time it's asked for (whoever asks first: every
/// other waits for it).
pub fn local_dir(store: &Path) -> PathBuf {
  static READY: Once = Once::new();
  let dir = store.join("spaces").join(LOCAL);
  READY.call_once(|| if let Err(e) = make_ready(store, &dir) { eprintln!("space: not made ready: {e}"); });
  dir
}

/// Today's data, moved into the Local space: each part moved whole (a rename, so nothing's copied
/// and nothing's half there), and the library split into a file for each document and folder, the
/// file it was kept as put aside beside them (then in before-tabs/, cleared with it). Each step's done only if it isn't
/// already, so one stopped part way (a crash) is finished by the next start.
fn make_ready(store: &Path, dir: &Path) -> Result<(), String> {
  fs::create_dir_all(dir).map_err(|e| e.to_string())?;
  for name in MOVED {
    let (old, new) = (store.join(name), dir.join(name));
    if !old.exists() || new.exists() { continue; }
    // (Programs an AI was running from it, left behind by a crash, would be lost track of.)
    if *name == "ai" { crate::threads::end_left_in(&old); }
    fs::rename(&old, &new).map_err(|e| format!("{name}: {e}"))?;
  }
  let old = store.join("library.json");
  if old.exists() {
    let library = dir.join("library");
    if !library.exists() { crate::library::split(&old, &library)?; }
    fs::rename(&old, dir.join("library-before-spaces.json")).map_err(|e| e.to_string())?;
  }
  tabs_apart(store, dir)?;
  tab_records(store, dir)
}

/// The tab threads and cards from before tabs kept theirs are in, once it's a topic of its own:
/// "From before tabs", on Home with the rest.
pub const EARLIER: &str = "topic-earlier";
/// A tab of the Playground's type gone a week after it was last used (the user's choice, 2026-12-29).
pub const PLAYGROUND_DAYS: u64 = 7;

/// A record for every tab, tabs/<key>/tab.json (the user's choice, 2026-12-29: tab types,
/// plans/2026-12-29-extensions.md): its type, its name, when it was made and last used, and its
/// layout. The topics' (topic.json, as it was) made theirs; the tabs waiting on Home (the window's
/// session.json, which then keeps only the cards' count) made Playgrounds, used now, as their week
/// counts from when they're moved; and `LOOSE`, what had no tab, a topic of its own (`EARLIER`).
fn tab_records(store: &Path, dir: &Path) -> Result<(), String> {
  use serde_json::{json, Value};
  let tabs = dir.join("tabs");
  if !tabs.exists() { return Ok(()); }
  let write = |key: &str, record: &Value| -> Result<(), String> {
    let at = tabs.join(key);
    fs::create_dir_all(&at).map_err(|e| e.to_string())?;
    let part = at.join("tab.json.part");
    fs::write(&part, record.to_string()).and_then(|_| fs::rename(&part, at.join("tab.json"))).map_err(|e| e.to_string())
  };
  let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
  // The topics.
  for f in fs::read_dir(&tabs).map_err(|e| e.to_string())?.flatten() {
    let (old, new) = (f.path().join("topic.json"), f.path().join("tab.json"));
    if !old.exists() { continue; }
    if !new.exists() {
      let Some(mut topic) = json_of(&old) else { continue };
      let key = f.file_name().to_string_lossy().into_owned();
      topic["key"] = key.clone().into();
      topic["type"] = "topic".into();
      write(&key, &topic)?;
    }
    fs::remove_file(&old).map_err(|e| e.to_string())?;
  }
  // What had no tab: a topic, its code cards its own (opened as it is), its threads in it.
  let loose = tabs.join(LOOSE);
  if loose.exists() && !tabs.join(EARLIER).exists() {
    let mut cards = Vec::new();
    for f in fs::read_dir(loose.join("library/documents")).into_iter().flatten().flatten() {
      let Some(mut d) = json_of(&f.path()) else { continue };
      d["topic"] = EARLIER.into();
      if let Some(last) = d["variations"][0]["drafts"].as_array().and_then(|l| l.last()).and_then(|l| l["id"].as_str()) {
        cards.push(json!({ "key": new_id("c"), "kind": d["kind"], "doc": last, "title": d["name"] }));
      }
      fs::write(f.path(), d.to_string()).map_err(|e| e.to_string())?;
    }
    for f in fs::read_dir(loose.join("threads")).into_iter().flatten().flatten() {
      let Some(mut t) = json_of(&f.path()) else { continue };
      t["tab"] = EARLIER.into();
      fs::write(f.path(), t.to_string()).map_err(|e| e.to_string())?;
    }
    fs::rename(&loose, tabs.join(EARLIER)).map_err(|e| e.to_string())?;
    write(EARLIER, &json!({ "id": EARLIER, "key": EARLIER, "type": "topic", "name": "From before tabs", "made": now, "used": now, "layout": { "key": EARLIER, "mode": "focus", "cards": cards } }))?;
  }
  // The tabs waiting on Home.
  let session = store.join("session.json");
  if let Some(mut kept) = json_of(&session).filter(|k| k["tabs"].is_array()) {
    let mut waiting = kept["tabs"].as_array().cloned().unwrap_or_default();
    waiting.sort_by_key(|r| std::cmp::Reverse(r["used"].as_u64().unwrap_or(0)));
    for (i, r) in waiting.iter().enumerate() {
      let Some(key) = r["key"].as_str().filter(|k| crate::plain_key(k)) else { continue };
      if tabs.join(key).join("tab.json").exists() { continue; }
      write(key, &json!({ "key": key, "type": "playground", "made": r["used"], "used": now - i as u64, "layout": r }))?;
    }
    let aside = dir.join("before-tabs");
    fs::create_dir_all(&aside).map_err(|e| e.to_string())?;
    if !aside.join("session.json").exists() { fs::copy(&session, aside.join("session.json")).map_err(|e| e.to_string())?; }
    if let Some(o) = kept.as_object_mut() { o.remove("tabs"); o.insert("version".into(), 2.into()); }
    fs::write(&session, kept.to_string()).map_err(|e| e.to_string())?;
  }
  Ok(())
}

/// What was the whole space's, before tabs kept their cards (2026-12-29: place.rs), and is put aside
/// in before-tabs/ once it's been copied to where it goes now, and kept there `ASIDE_DAYS`
/// (`clear_before_tabs`).
const BEFORE_TABS: &[&str] = &["docs", "library", "repos", "threads", "managers", "topics", "library-before-spaces.json"];
/// The tab threads and cards' own data with no tab are kept in.
pub const LOOSE: &str = "tab-earlier";

/// The space laid out as tabs keep it (the user's choice, 2026-12-29: plans/2026-12-29-extensions.md):
/// the files, tables and repositories in resources/, and each tab's own in tabs/<key>/, its
/// diagrams and code cards (the tab whose card shows one, or the topic it was made in; one shown in
/// none, in `LOOSE`), its threads (by the tab each says), its manager's files and, a topic's, its
/// topic. Made beside it (next-tabs/, copies: on this Mac's disks, clones, which take no room),
/// then what it was put in before-tabs/ and the new put in its place. Each step's done only if it
/// isn't already, so one stopped part way is finished by the next start.
fn tabs_apart(store: &Path, dir: &Path) -> Result<(), String> {
  let next = dir.join("next-tabs");
  let done = next.join("done");
  if dir.join("resources").exists() { return Ok(()); }
  if !done.exists() {
    if !BEFORE_TABS.iter().any(|p| dir.join(p).exists()) { return Ok(()); }
    if next.exists() { fs::remove_dir_all(&next).map_err(|e| e.to_string())?; }
    lay_out(store, dir, &next)?;
    fs::write(&done, "").map_err(|e| e.to_string())?;
  }
  let aside = dir.join("before-tabs");
  fs::create_dir_all(&aside).map_err(|e| e.to_string())?;
  for p in BEFORE_TABS {
    if dir.join(p).exists() && !aside.join(p).exists() { fs::rename(dir.join(p), aside.join(p)).map_err(|e| format!("{p}: {e}"))?; }
  }
  if next.join("tabs").exists() && !dir.join("tabs").exists() { fs::rename(next.join("tabs"), dir.join("tabs")).map_err(|e| e.to_string())?; }
  fs::rename(next.join("resources"), dir.join("resources")).map_err(|e| e.to_string())?;
  let _ = fs::remove_dir_all(&next);
  Ok(())
}
/// How long what was put aside in before-tabs/ is kept (the user's choice, 2026-12-31).
const ASIDE_DAYS: u64 = 30;
/// Deletes before-tabs/, as housekeeping runs (tidy.rs), once it was put aside `ASIDE_DAYS` ago (the
/// folder's own time, last changed as things were put in it) and the new layout's there, finished.
/// Says if it did. It's renamed first, so a deletion stopped part way is finished by the next run.
pub fn clear_before_tabs(dir: &Path, now: std::time::SystemTime) -> Result<bool, String> {
  let (aside, going) = (dir.join("before-tabs"), dir.join("before-tabs-going"));
  if !going.exists() {
    let Ok(m) = fs::symlink_metadata(&aside) else { return Ok(false) };
    let old = m.modified().ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|d| d.as_secs() >= ASIDE_DAYS * 24 * 60 * 60);
    let laid_out = dir.join("resources/docs").is_dir() && dir.join("tabs").is_dir() && !dir.join("next-tabs").exists() && !dir.join("tabs").join(LOOSE).exists();
    if !m.is_dir() || !old || !laid_out { return Ok(false); }
    fs::rename(&aside, &going).map_err(|e| e.to_string())?;
  }
  fs::remove_dir_all(&going).map_err(|e| e.to_string())?;
  Ok(true)
}
fn copy_all(from: &Path, to: &Path) -> Result<(), String> {
  if from.is_dir() {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for f in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() { copy_all(&f.path(), &to.join(f.file_name()))?; }
    Ok(())
  } else {
    if let Some(up) = to.parent() { fs::create_dir_all(up).map_err(|e| e.to_string())?; }
    fs::copy(from, to).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
  }
}
fn json_of(file: &Path) -> Option<serde_json::Value> { serde_json::from_str(&fs::read_to_string(file).ok()?).ok() }
fn lay_out(store: &Path, dir: &Path, next: &Path) -> Result<(), String> {
  use serde_json::Value;
  use std::collections::HashMap;
  let (res, tabs) = (next.join("resources"), next.join("tabs"));
  fs::create_dir_all(res.join("docs")).map_err(|e| e.to_string())?;
  fs::create_dir_all(&tabs).map_err(|e| e.to_string())?;
  // (Threads and records are the user's alone, as they were.)
  crate::threads::only_mine(&tabs, 0o700);
  let ok = |k: &str| crate::plain_key(k);
  // The tabs' cards: the window's (the newest used first, so one shown in two is the newest's), then the topics'.
  let mut shown: Vec<(String, u64, Vec<Value>)> = Vec::new();
  if let Some(session) = json_of(&store.join("session.json")) {
    for t in session["tabs"].as_array().into_iter().flatten() {
      if let Some(k) = t["key"].as_str().filter(|k| ok(k)) { shown.push((k.into(), t["used"].as_u64().unwrap_or(0), t["cards"].as_array().cloned().unwrap_or_default())); }
    }
  }
  for f in fs::read_dir(dir.join("topics")).into_iter().flatten().flatten() {
    let Some(topic) = json_of(&f.path()) else { continue };
    let Some(k) = topic["id"].as_str().filter(|k| ok(k)) else { continue };
    shown.push((k.into(), topic["used"].as_u64().unwrap_or(0), topic["layout"]["cards"].as_array().cloned().unwrap_or_default()));
    copy_all(&f.path(), &tabs.join(k).join("topic.json"))?;
  }
  shown.sort_by_key(|(_, used, _)| std::cmp::Reverse(*used));
  // Each document: shared, or a tab's own, and its files with it.
  let mut drafts_of: HashMap<String, String> = HashMap::new();
  let docs: Vec<(std::path::PathBuf, Value)> = fs::read_dir(dir.join("library/documents")).into_iter().flatten().flatten().filter_map(|f| Some((f.path(), json_of(&f.path())?))).collect();
  for (_, d) in &docs {
    let id = d["id"].as_str().unwrap_or("").to_string();
    for v in d["variations"].as_array().into_iter().flatten() {
      for draft in v["drafts"].as_array().into_iter().flatten().chain(std::iter::once(&v["preview"])) { if let Some(i) = draft["id"].as_str() { drafts_of.insert(i.into(), id.clone()); } }
    }
    drafts_of.insert(id.clone(), id);
  }
  let mut owner: HashMap<String, String> = HashMap::new();
  for (_, d) in &docs {
    if !matches!(d["kind"].as_str(), Some("diagram") | Some("code")) { continue; }
    let id = d["id"].as_str().unwrap_or("");
    let tab = shown.iter().find(|(_, _, cards)| cards.iter().any(|c| c["doc"].as_str().and_then(|i| drafts_of.get(i)).is_some_and(|of| of == id))).map(|(k, _, _)| k.clone())
      .or_else(|| d["topic"].as_str().filter(|k| ok(k)).map(String::from)).unwrap_or_else(|| LOOSE.into());
    owner.insert(id.into(), tab);
  }
  for (file, d) in &docs {
    let id = d["id"].as_str().unwrap_or("");
    let at = match owner.get(id) { Some(tab) => tabs.join(tab), None => res.clone() };
    copy_all(file, &at.join("library/documents").join(file.file_name().unwrap()))?;
  }
  copy_all(&dir.join("library/folders"), &res.join("library/folders")).or_else(|e| if dir.join("library/folders").exists() { Err(e) } else { Ok(()) })?;
  for f in fs::read_dir(dir.join("docs")).into_iter().flatten().flatten() {
    let name = f.file_name().to_string_lossy().into_owned();
    let of = name.split('.').next().and_then(|i| drafts_of.get(i));
    let at = match of.and_then(|d| owner.get(d)) { Some(tab) => tabs.join(tab).join("docs"), None => res.join("docs") };
    copy_all(&f.path(), &at.join(&name))?;
  }
  if dir.join("repos").exists() { copy_all(&dir.join("repos"), &res.join("repos"))?; }
  for f in fs::read_dir(dir.join("threads")).into_iter().flatten().flatten() {
    let tab = json_of(&f.path()).and_then(|t| t["tab"].as_str().filter(|k| ok(k)).map(String::from)).unwrap_or_else(|| LOOSE.into());
    copy_all(&f.path(), &tabs.join(tab).join("threads").join(f.file_name()))?;
  }
  for f in fs::read_dir(dir.join("managers")).into_iter().flatten().flatten() {
    let name = f.file_name().to_string_lossy().into_owned();
    let Some((tab, kind)) = name.rsplit_once('.').filter(|(t, k)| ok(t) && matches!(*k, "json" | "jsonl")) else { continue };
    copy_all(&f.path(), &tabs.join(tab).join(format!("manager.{kind}")))?;
  }
  Ok(())
}

/// A new id, for anything made from now on: its kind's letter, and twelve random bytes, so two Macs
/// syncing one space never make the same one (those made before are from the clock, and keep it).
pub fn new_id(kind: &str) -> String {
  let mut bytes = [0u8; 12];
  if fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)).is_err() {
    // (Should it not be there: the time, this process and a count, mixed.)
    use sha2::Digest;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mixed = sha2::Sha256::digest(format!("{now}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    bytes.copy_from_slice(&mixed[..12]);
  }
  format!("{kind}-{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn ids_are_new_each_time_and_fit_a_file_name() {
    let (a, b) = (new_id("d"), new_id("d"));
    assert_ne!(a, b);
    assert!(a.starts_with("d-") && a.len() == 26 && crate::plain_key(&a));
  }
  #[test]
  fn todays_data_moves_into_the_local_space_once() {
    let store = std::env::temp_dir().join(format!("openp41ge-space-{}", new_id("t")));
    fs::create_dir_all(store.join("docs")).unwrap();
    fs::write(store.join("docs/d1-0.pdf"), "pdf").unwrap();
    fs::create_dir_all(store.join("threads")).unwrap();
    fs::write(store.join("library.json"), r#"{"version":1,"folders":[{"id":"f1","name":"Work","parent":null}],"documents":[{"id":"d1-0","name":"CV","kind":"pdf","added":5,"folder":"f1","variations":[]}]}"#).unwrap();
    fs::write(store.join("session.json"), "{}").unwrap();
    let dir = store.join("spaces").join(LOCAL);
    make_ready(&store, &dir).unwrap();
    assert!(dir.join("resources/docs/d1-0.pdf").exists() && !store.join("docs").exists());
    assert!(dir.join("resources/library/documents/d1-0.json").exists() && dir.join("resources/library/folders/f1.json").exists());
    assert!(dir.join("before-tabs/library-before-spaces.json").exists() && !store.join("library.json").exists());
    // (The window's own stays.)
    assert!(store.join("session.json").exists());
    let library = crate::library::read_at(&dir.join("resources/library"), &dir.join("resources/docs")).unwrap();
    assert_eq!(library["documents"][0]["name"], "CV");
    assert_eq!(library["folders"][0]["name"], "Work");
    // (Again: nothing more to do.)
    make_ready(&store, &dir).unwrap();
    let _ = fs::remove_dir_all(&store);
  }
  #[test]
  fn tabs_keep_their_cards_and_share_the_rest() {
    let store = std::env::temp_dir().join(format!("openp41ge-tabs-{}", new_id("t")));
    let dir = store.join("spaces").join(LOCAL);
    let w = |p: &str, t: &str| { let f = dir.join(p); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, t).unwrap(); };
    // A PDF (shared), a diagram shown in a Playground, a code card made in a topic, and one shown nowhere.
    w("library/documents/d-pdf.json", r#"{"id":"d-pdf","kind":"pdf","variations":[{"id":"o","drafts":[{"id":"d-pdf"}]}]}"#);
    w("library/documents/d-dia.json", r#"{"id":"d-dia","kind":"diagram","variations":[{"id":"o","drafts":[{"id":"d-dia"},{"id":"d-dia2"}]}]}"#);
    w("library/documents/d-code.json", r#"{"id":"d-code","kind":"code","topic":"topic-a","variations":[{"id":"o","drafts":[{"id":"d-code"}]}]}"#);
    w("library/documents/d-lost.json", r#"{"id":"d-lost","kind":"code","variations":[{"id":"o","drafts":[{"id":"d-lost"}]}]}"#);
    w("library/folders/f1.json", r#"{"id":"f1"}"#);
    for f in ["d-pdf.pdf", "d-pdf.json", "d-dia.diagram", "d-dia2.diagram", "d-code.code", "d-lost.code"] { w(&format!("docs/{f}"), "x"); }
    w("threads/t-1.json", r#"{"id":"t-1","tab":"p-1"}"#);
    w("threads/t-2.json", r#"{"id":"t-2"}"#);
    w("managers/p-1.json", "{}");
    w("managers/p-1.jsonl", "");
    w("topics/topic-a.json", r#"{"id":"topic-a","layout":{"cards":[]}}"#);
    w("repos/r-1.git/HEAD", "ref");
    fs::write(store.join("session.json"), r#"{"tabs":[{"key":"p-1","used":5,"cards":[{"kind":"diagram","doc":"d-dia2"}]}]}"#).unwrap();
    make_ready(&store, &dir).unwrap();
    let has = |p: &str| dir.join(p).exists();
    assert!(has("resources/docs/d-pdf.pdf") && has("resources/library/documents/d-pdf.json") && has("resources/library/folders/f1.json") && has("resources/repos/r-1.git/HEAD"));
    assert!(has("tabs/p-1/docs/d-dia.diagram") && has("tabs/p-1/docs/d-dia2.diagram") && has("tabs/p-1/library/documents/d-dia.json"));
    assert!(has("tabs/topic-a/docs/d-code.code") && has("tabs/topic-a/tab.json") && !has("tabs/topic-a/topic.json"));
    // (What had no tab: a topic of its own, its code card its own, its thread in it.)
    assert!(has("tabs/topic-earlier/docs/d-lost.code") && has("tabs/topic-earlier/threads/t-2.json") && !has("tabs/tab-earlier"));
    let record = |k: &str| json_of(&dir.join(format!("tabs/{k}/tab.json"))).unwrap();
    assert_eq!(record("topic-a")["type"], "topic");
    assert_eq!(record("topic-earlier")["type"], "topic");
    assert_eq!(record("topic-earlier")["layout"]["cards"][0]["doc"], "d-lost");
    assert_eq!(json_of(&dir.join("tabs/topic-earlier/threads/t-2.json")).unwrap()["tab"], "topic-earlier");
    assert_eq!(json_of(&dir.join("tabs/topic-earlier/library/documents/d-lost.json")).unwrap()["topic"], "topic-earlier");
    // (The tabs that waited on Home, Playgrounds, each with its record; the window's file, only the count.)
    assert_eq!(record("p-1")["type"], "playground");
    assert_eq!(record("p-1")["layout"]["cards"][0]["doc"], "d-dia2");
    assert!(json_of(&store.join("session.json")).unwrap()["tabs"].is_null() && has("before-tabs/session.json"));
    assert!(has("tabs/p-1/threads/t-1.json") && has("tabs/p-1/manager.json") && has("tabs/p-1/manager.jsonl"));
    // (What it was, put aside whole.)
    for p in ["docs/d-dia.diagram", "library/documents/d-pdf.json", "threads/t-1.json", "managers/p-1.json", "topics/topic-a.json", "repos/r-1.git/HEAD"] { assert!(has(&format!("before-tabs/{p}")), "{p}"); }
    assert!(!has("docs") && !has("threads") && !has("next-tabs"));
    // (Again: nothing more to do.)
    make_ready(&store, &dir).unwrap();
    assert!(has("tabs/p-1/threads/t-1.json"));
    // (Put aside for 30 days, then cleared: only that, and only with the new layout there.)
    let days = |n: u64| std::time::SystemTime::now() + std::time::Duration::from_secs(n * 24 * 60 * 60);
    assert!(!clear_before_tabs(&dir, days(29)).unwrap() && has("before-tabs/repos/r-1.git/HEAD"));
    fs::rename(dir.join("resources"), dir.join("resources-away")).unwrap();
    assert!(!clear_before_tabs(&dir, days(31)).unwrap() && has("before-tabs/repos/r-1.git/HEAD"));
    fs::rename(dir.join("resources-away"), dir.join("resources")).unwrap();
    assert!(clear_before_tabs(&dir, days(31)).unwrap());
    assert!(!has("before-tabs") && !has("before-tabs-going") && has("resources/repos/r-1.git/HEAD") && has("tabs/p-1/threads/t-1.json"));
    assert!(!clear_before_tabs(&dir, days(31)).unwrap());
    // (One stopped part way is finished, whenever that is.)
    w("before-tabs-going/docs/d.pdf", "x");
    assert!(clear_before_tabs(&dir, days(0)).unwrap() && !has("before-tabs-going"));
    let _ = fs::remove_dir_all(&store);
  }
}
