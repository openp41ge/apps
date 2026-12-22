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
/// file it was kept as put aside beside them, never deleted. Each step's done only if it isn't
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
    assert!(dir.join("docs/d1-0.pdf").exists() && dir.join("threads").is_dir() && !store.join("docs").exists());
    assert!(dir.join("library/documents/d1-0.json").exists() && dir.join("library/folders/f1.json").exists());
    assert!(dir.join("library-before-spaces.json").exists() && !store.join("library.json").exists());
    // (The window's own stays.)
    assert!(store.join("session.json").exists());
    let library = crate::library::read_at(&dir.join("library"), &dir.join("docs")).unwrap();
    assert_eq!(library["documents"][0]["name"], "CV");
    assert_eq!(library["folders"][0]["name"], "Work");
    // (Again: nothing more to do.)
    make_ready(&store, &dir).unwrap();
    let _ = fs::remove_dir_all(&store);
  }
}
