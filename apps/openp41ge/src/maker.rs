//! Extensions made on this Mac by the person's AI (plans/2026-12-29-extensions.md, step 4; the user's
//! choices, 2026-12-29: made through openp41ge, by a person's AI, kept on this Mac; the AI's changes
//! drafts, tried against sample data, then accepted or discarded; its files in a folder the person
//! can open in the Finder, a change made there a new version as the AI's are; no publishing).
//!
//! The maker is itself an extension, the app's own (`maker/`, built into the program, never a
//! storefront's), whose cards are extensions being made: each one a document of the library, its
//! data its files by path (`{ files: { "extension.json": "…", … } }`), so its drafts, previews,
//! compare, accept and discard are every document's. Its AI tools (maker/extension.json) make, read
//! and change one, checked here as it'd be installed. Only its card is answered `maker_try` (a draft
//! tried, in a sandbox with no way to the app, against its sample data), `maker_finder` and
//! `maker_sync` (extension.rs's extension_call); a draft accepted is installed, from "Made on this
//! Mac" (`FROM`), and written to its folder.

use serde_json::{json, Value};
use std::{
  fs,
  hash::{Hash, Hasher},
  path::{Path, PathBuf},
};
use tauri::AppHandle;

/// The maker's own id and kind, and where what it makes is installed from: the store's "Made on this
/// Mac" (storefront.rs), and the maker's own, the app.
pub const ID: &str = "openp41ge.maker";
pub const KIND: &str = "extension";
pub const ENDING: &str = "p41ext";
pub const FROM: &str = "local";
pub const APP: &str = "app";
const MOST_FILES: usize = 400;
const MOST_BYTES: usize = 25 * 1024 * 1024;

/// Installs the maker, from the program, as the app starts: it's the app's own, so always as this
/// version of the app has it.
pub fn ready(app: &AppHandle) {
  let Some(dir) = crate::store_dir(app).map(|d| d.join("maker").join("app")) else { return };
  let _ = fs::remove_dir_all(&dir);
  for (path, bytes) in crate::extension::MAKER {
    let to = dir.join(path);
    if to.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) { let _ = fs::write(&to, bytes); }
  }
  if let Err(e) = crate::extension::install(app, APP, &dir, None) { eprintln!("the extension maker isn’t installed: {e}"); }
}

fn files(d: &Value) -> Result<&serde_json::Map<String, Value>, String> { d["files"].as_object().ok_or_else(|| "it has no files".to_string()) }
fn manifest(d: &Value) -> Result<Value, String> {
  let text = files(d)?.get("extension.json").and_then(Value::as_str).ok_or("it has no extension.json")?;
  serde_json::from_str(text).map_err(|e| format!("its extension.json isn’t JSON: {e}"))
}
/// A path within an extension: plain names, nothing hidden, no way out of its folder.
fn plain_path(p: &str) -> bool { !p.is_empty() && p.len() <= 200 && p.split('/').all(|s| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))) }

/// What's wrong with an extension being made, as it'd be installed (extension.rs's `checked` and
/// `install`), and more: made here, its id is `local.…`, and stays what it was (`own`); its card's
/// page is one of its files, and tools.js if it has AI tools; and its kind isn't another's.
pub fn check(app: &AppHandle, d: &Value, own: Option<&str>) -> Result<(), String> {
  let all = files(d)?;
  if all.len() > MOST_FILES { return Err(format!("it has more than {MOST_FILES} files")); }
  let mut bytes = 0;
  for (path, text) in all {
    if !plain_path(path) { return Err(format!("“{path}” isn’t a plain path (letters, digits, dots, dashes, folders by /, nothing hidden)")); }
    bytes += text.as_str().ok_or_else(|| format!("{path} isn’t text"))?.len();
  }
  if bytes > MOST_BYTES { return Err("it’s bigger than 25 MB".into()); }
  let m = manifest(d)?;
  crate::extension::checked(&m)?;
  let id = m["id"].as_str().unwrap_or("");
  if let Some(own) = own { if id != own { return Err(format!("its id stays {own}")); } }
  if !id.starts_with("local.") { return Err("its id, made on this Mac, starts local. (such as local.habits)".into()); }
  let kind = m["data"]["kind"].as_str().unwrap_or("");
  if kind == KIND { return Err("“extension” cards are the maker’s own".into()); }
  let page = m["card"].as_str().unwrap_or("card.html");
  if !all.contains_key(page) { return Err(format!("its card’s page, {page}, isn’t one of its files")); }
  if m["tools"].as_array().is_some_and(|t| !t.is_empty()) && !all.contains_key("tools.js") { return Err("it has AI tools, but no tools.js".into()); }
  if let Some(s) = all.get("sample.json").and_then(Value::as_str) { serde_json::from_str::<Value>(s).map_err(|e| format!("its sample.json isn’t JSON: {e}"))?; }
  if let Some(other) = crate::extension::installed().into_iter().find(|e| e.id != id && e.manifest["data"]["kind"] == kind) {
    return Err(format!("{} already makes “{kind}” cards: pick another kind", other.manifest["name"].as_str().unwrap_or(&other.id)));
  }
  if let Some(k) = crate::extension::kept(app).into_iter().find(|k| k["id"] == id && k["from"] != FROM) { return Err(format!("{id} is already installed from {}: pick another id", k["from"].as_str().unwrap_or("a storefront"))); }
  Ok(())
}
/// Its id, as its manifest says (for a change, which keeps it).
pub fn id_of(d: &Value) -> Option<String> { manifest(d).ok()?["id"].as_str().map(String::from) }

fn read_draft(app: &AppHandle, draft: &str) -> Result<Value, String> {
  let text = fs::read_to_string(crate::doc_file(app, draft, ENDING)?).map_err(|_| "it’s no longer kept on this Mac")?;
  serde_json::from_str(&text).map_err(|e| format!("it can’t be read: {e}"))
}
/// Its files written out, as they are, into a folder of their own.
fn write_out(d: &Value, dir: &Path) -> Result<(), String> {
  let _ = fs::remove_dir_all(dir);
  for (path, text) in files(d)? {
    let to = dir.join(path);
    to.parent().map(fs::create_dir_all).transpose().map_err(|e| e.to_string())?;
    fs::write(&to, text.as_str().unwrap_or("")).map_err(|e| e.to_string())?;
  }
  Ok(())
}

/// A draft tried in the maker's card: its files where only a sandboxed page reaches them (a store
/// page's policy: no IPC, no network), served at `p-try-<draft>`, its /_app/1/card.js answering from
/// its sample data only (extension.rs). Its page's address, and whether it'd be installed.
pub fn try_out(app: &AppHandle, draft: &str) -> Result<Value, String> {
  let d = read_draft(app, draft)?;
  let dir = crate::store_dir(app).ok_or("there’s no data folder")?.join("maker").join("try").join(draft);
  write_out(&d, &dir)?;
  let host = format!("p-try-{}", draft.to_ascii_lowercase());
  crate::extension::preview(&host, dir);
  let page = manifest(&d).ok().and_then(|m| m["card"].as_str().map(String::from)).unwrap_or_else(|| "card.html".into());
  let url = (files(&d)?.contains_key(&page) && plain_path(&page)).then(|| format!("{}://{host}/{page}", crate::extension::SCHEME));
  Ok(json!({ "url": url, "sample": files(&d)?.contains_key("sample.json"), "problem": check(app, &d, id_of(&d).as_deref()).err() }))
}
/// What `/_app/1/sample.js` is for a draft tried: its sample data, as a module.
pub fn sample_module(dir: &Path) -> Vec<u8> {
  let sample = fs::read_to_string(dir.join("sample.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
  format!("export default {sample};\n").into_bytes()
}

/// The document a draft is of, its accepted draft (its first variation's newest), and whether a
/// preview's waiting.
fn document_of(app: &AppHandle, draft: &str) -> Result<(String, String, bool), String> {
  let library = crate::library::all(app.clone())?;
  for d in library["documents"].as_array().into_iter().flatten().filter(|d| d["kind"] == KIND) {
    let variations = d["variations"].as_array().cloned().unwrap_or_default();
    let has = |v: &Value| v["drafts"].as_array().into_iter().flatten().any(|x| x["id"] == draft) || v["preview"]["id"] == draft;
    if d["id"] == draft || variations.iter().any(has) {
      let first = variations.first().ok_or("it has no drafts")?;
      let accepted = first["drafts"].as_array().and_then(|l| l.last()).and_then(|x| x["id"].as_str()).ok_or("it has no drafts")?;
      return Ok((d["id"].as_str().unwrap_or("").into(), accepted.into(), first["preview"]["id"].is_string()));
    }
  }
  Err("that extension is no longer kept".into())
}
/// Where its files are for the person, in the space: extensions/<id>/.
fn folder(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  if !crate::extension::plain(id) { return Err("its id isn’t plain".into()); }
  Ok(crate::space::local_dir(&crate::store_dir(app).ok_or("there’s no data folder")?).join("extensions").join(id))
}
/// What's in its folder, as an extension being made's data: its text files.
fn read_folder(dir: &Path) -> Value {
  fn walk(dir: &Path, under: &Path, all: &mut serde_json::Map<String, Value>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
      let p = e.path();
      let Ok(kind) = e.file_type() else { continue };
      if e.file_name().to_string_lossy().starts_with('.') || kind.is_symlink() || all.len() > MOST_FILES { continue; }
      if kind.is_dir() { walk(&p, under, all); continue; }
      let Some(rel) = p.strip_prefix(under).ok().map(|r| r.to_string_lossy().replace('\\', "/")) else { continue };
      if let Ok(text) = fs::read_to_string(&p) { all.insert(rel, json!(text)); }
    }
  }
  let mut all = serde_json::Map::new();
  walk(dir, dir, &mut all);
  json!({ "files": Value::Object(all.into_iter().collect::<std::collections::BTreeMap<_, _>>().into_iter().collect()) })
}
/// A fingerprint of an extension's files, to know whether its folder's changed since.
fn print(d: &Value) -> String {
  let mut h = std::collections::hash_map::DefaultHasher::new();
  d.to_string().hash(&mut h);
  format!("{:016x}", h.finish())
}
/// What the maker keeps of its own: each folder's fingerprint as it was last written or read.
fn state_file(app: &AppHandle) -> Option<PathBuf> { crate::store_dir(app).map(|d| d.join("maker").join("folders.json")) }
fn printed(app: &AppHandle, id: &str) -> Option<String> { state_file(app).and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|s| s[id].as_str().map(String::from)) }
fn keep_print(app: &AppHandle, id: &str, p: &str) {
  let Some(f) = state_file(app) else { return };
  let mut s: Value = fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
  s[id] = json!(p);
  let _ = f.parent().map(fs::create_dir_all);
  let _ = fs::write(f, s.to_string());
}

/// The accepted draft of an extension being made, installed from "Made on this Mac", and written to
/// its folder (its files there that it no longer has taken out; any of the person's own kept).
pub fn install_doc(app: &AppHandle, draft: &str) -> Result<String, String> {
  let (doc, accepted, _) = document_of(app, draft)?;
  let d = read_draft(app, &accepted)?;
  check(app, &d, None)?;
  let id = id_of(&d).ok_or("it has no id")?;
  let staging = crate::store_dir(app).ok_or("there’s no data folder")?.join("maker").join("install").join(&doc);
  write_out(&d, &staging)?;
  let done = crate::extension::install(app, FROM, &staging, None);
  let _ = fs::remove_dir_all(&staging);
  done?;
  let at = folder(app, &id)?;
  let had = read_folder(&at);
  for path in had["files"].as_object().into_iter().flatten().map(|(p, _)| p) {
    // (Taken out only if the last version written had it, as it was: never the person's own.)
    if !files(&d)?.contains_key(path) && printed(app, &id).is_some() { let _ = fs::remove_file(at.join(path)); }
  }
  for (path, text) in files(&d)? {
    let to = at.join(path);
    to.parent().map(fs::create_dir_all).transpose().map_err(|e| e.to_string())?;
    fs::write(&to, text.as_str().unwrap_or("")).map_err(|e| e.to_string())?;
  }
  keep_print(app, &id, &print(&read_folder(&at)));
  Ok(manifest(&d)?["name"].as_str().unwrap_or(&id).to_string())
}

/// Its folder opened in the Finder (written first, if it's not there yet).
pub fn finder(app: &AppHandle, draft: &str) -> Result<(), String> {
  let (_, accepted, _) = document_of(app, draft)?;
  let id = id_of(&read_draft(app, &accepted)?).ok_or("it has no id yet")?;
  let at = folder(app, &id)?;
  if !at.exists() { install_doc(app, draft)?; }
  std::process::Command::new("/usr/bin/open").arg(&at).status().map_err(|e| e.to_string())?;
  Ok(())
}

/// What's changed in its folder since it was last written or read, as its next draft's preview, for
/// the person to accept or discard as an AI's change is (the user's choice: "a change made to them
/// outside is a new version"). Not while a preview's waiting, which it'd take the place of.
pub fn sync(app: &AppHandle, draft: &str) -> Result<bool, String> {
  let (_, accepted, waiting) = document_of(app, draft)?;
  if waiting { return Ok(false); }
  let d = read_draft(app, &accepted)?;
  let Some(id) = id_of(&d) else { return Ok(false) };
  let at = folder(app, &id)?;
  if !at.exists() { return Ok(false); }
  let there = read_folder(&at);
  let p = print(&there);
  if printed(app, &id).as_deref() == Some(p.as_str()) { return Ok(false); }
  keep_print(app, &id, &p);
  if there == d || there["files"].as_object().is_none_or(|f| f.is_empty()) { return Ok(false); }
  let text = serde_json::to_string(&there).map_err(|e| e.to_string())?;
  crate::library::preview(app, &accepted, None, &accepted, &text, None, "Changed in its folder", "")?;
  Ok(true)
}

#[cfg(test)]
mod tests {
  /// Paths within an extension made here: plain, nothing hidden, no way out of its folder.
  #[test]
  fn paths() {
    for ok in ["card.html", "img/a-b_c.svg", "tools.js"] { assert!(super::plain_path(ok), "{ok}"); }
    for no in ["", "../x", "a/../b", ".git/config", "a//b", "/abs", "a b.js", "x\\y"] { assert!(!super::plain_path(no), "{no}"); }
  }
}
