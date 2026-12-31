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
//!
//! Its cards aren't offered as a kind of card (the user's choice, 2026-12-31: "We have an extensions
//! card which serves no purpose"): not in the card bar, the menus or a tab type's cards.

use serde_json::{json, Value};
use std::{
  fs,
  hash::{Hash, Hasher},
  path::{Path, PathBuf},
};
use tauri::{AppHandle, Emitter};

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
  // (Its cards, in every tab, showing it as it is now.)
  crate::extension::rebuilt(app, &id);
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

// --- Made on this Mac, changed as drafts ---------------------------------------------------------------
// (The user's choice, 2026-12-31: "only use drafts with shared ones". One in "Made on this Mac" is
// offered in every tab of its types, so the AI's change to it is its maker document's next draft,
// tried in the maker's card against its sample data, and installed only once the person accepts it.)

/// The ones in "Made on this Mac", by id.
pub fn shared_ids() -> Vec<String> { crate::extension::installed().into_iter().filter(|e| e.from == FROM && e.tab.is_none()).map(|e| e.id).collect() }
/// Its maker document, made from its folder if it hasn't one (moved there from a tab): the
/// document, its accepted draft, and the preview waiting, if one is.
fn shared_doc(app: &AppHandle, id: &str, tab: &str) -> Result<(String, String, Option<String>), String> {
  if !shared_ids().iter().any(|s| s == id) { return Err(format!("{id} isn’t one of those made on this Mac")); }
  let find = || -> Option<(String, String, Option<String>)> {
    let library = crate::library::all(app.clone()).ok()?;
    library["documents"].as_array()?.iter().filter(|d| d["kind"] == KIND).find_map(|d| {
      let first = d["variations"].as_array()?.first()?.clone();
      let accepted = first["drafts"].as_array()?.last()?["id"].as_str()?.to_string();
      (id_of(&read_draft(app, &accepted).ok()?).as_deref() == Some(id)).then(|| (d["id"].as_str().unwrap_or("").to_string(), accepted, first["preview"]["id"].as_str().map(String::from)))
    })
  };
  if let Some(found) = find() { return Ok(found); }
  let at = folder(app, id)?;
  let d = read_folder(&at);
  if d["files"].as_object().is_none_or(|f| f.is_empty()) { return Err("its files aren’t on this Mac".into()); }
  let name = manifest(&d).ok().and_then(|m| m["name"].as_str().map(String::from)).unwrap_or_else(|| id.into());
  crate::library::new_of(app, KIND, &name, &d.to_string(), None, tab)?;
  keep_print(app, id, &print(&d));
  find().ok_or_else(|| "its document couldn’t be made".into())
}
/// What it is, for the AI, as its newest draft has it (the one waiting, if one is).
pub fn read_shared(app: &AppHandle, tab: &str, id: &str, path: Option<&str>) -> Result<String, String> {
  let (_, accepted, waiting) = shared_doc(app, id, tab)?;
  let d = read_draft(app, waiting.as_deref().unwrap_or(&accepted))?;
  let all = files(&d)?;
  let said = match path.filter(|p| !p.is_empty()) {
    Some(p) => format!("{p}:\n\n{}", all.get(p).and_then(Value::as_str).ok_or_else(|| format!("there’s no {p}: its files are {}", all.keys().cloned().collect::<Vec<_>>().join(", ")))?),
    None => {
      let page = manifest(&d).ok().and_then(|m| m["card"].as_str().map(String::from)).unwrap_or_else(|| "card.html".into());
      let list = all.iter().map(|(p, t)| format!("- {p} ({} characters)", t.as_str().unwrap_or("").len())).collect::<Vec<_>>().join("\n");
      let main = ["extension.json", page.as_str()].iter().filter_map(|p| all.get(*p).map(|t| format!("{p}:\n\n{}", t.as_str().unwrap_or("")))).collect::<Vec<_>>().join("\n\n");
      format!("Its files:\n{list}\n\n{main}")
    }
  };
  Ok(if waiting.is_some() { format!("(As its draft waiting for the user has it.)\n{said}") } else { said })
}
/// Its files changed (each written whole, or taken out as null) as its next draft, on the newest,
/// for the person to try and accept or discard: checked first. Its accepted draft (what its card
/// holds) and its name.
pub fn change_shared(app: &AppHandle, tab: &str, id: &str, changes: &Value, why: &str, thread: &str) -> Result<(String, String), String> {
  let (_, accepted, waiting) = shared_doc(app, id, tab)?;
  let base = waiting.unwrap_or(accepted.clone());
  let mut d = read_draft(app, &base)?;
  let all = d["files"].as_object_mut().ok_or("it has no files")?;
  for (path, text) in changes.as_object().ok_or("“files” should be each file’s text by its path")? {
    if !plain_path(path) { return Err(format!("{path} isn’t a plain path")); }
    match text { Value::Null => { all.remove(path); } Value::String(_) => { all.insert(path.clone(), text.clone()); } _ => return Err(format!("{path} should be its text, or null to take it out")) }
  }
  check(app, &d, Some(id))?;
  let text = serde_json::to_string(&d).map_err(|e| e.to_string())?;
  crate::library::preview(app, &base, None, &base, &text, None, why, thread)?;
  Ok((accepted, manifest(&d)?["name"].as_str().unwrap_or(id).to_string()))
}

// --- Made in a tab ------------------------------------------------------------------------------------
// (The user's choices, 2026-12-31: a new kind of card is built "in the tab only (to start)", its card
// opened there, showing itself as it's made and reloading as it changes; the AI's changes take effect
// straight away, each kept as a version ("only use drafts with shared ones"); the best moved to "Made
// on this Mac" later, for the tab types it's added to, in Settings only. Built only in a Playground:
// "if a card is not allowed then reject it. The only way to add a card type to a tab is to select it
// in the settings".)

/// Where one being made in a tab is: its folder in the tab's, extensions/<id>/, its files as written.
fn in_tab(app: &AppHandle, tab: &str, id: &str) -> Result<PathBuf, String> {
  if !crate::extension::plain(id) { return Err("its id isn’t plain".into()); }
  Ok(crate::place::tab(app, tab)?.join("extensions").join(id))
}
/// Each version of it, numbered, as it was after each change: extension-versions/<id>/<n>/.
fn versions(app: &AppHandle, tab: &str, id: &str) -> Result<PathBuf, String> { Ok(crate::place::tab(app, tab)?.join("extension-versions").join(id)) }
fn keep_version(app: &AppHandle, tab: &str, id: &str, d: &Value, why: &str) -> Result<u64, String> {
  let dir = versions(app, tab, id)?;
  let n = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_string_lossy().parse::<u64>().ok()).max().unwrap_or(0) + 1;
  write_out(d, &dir.join(n.to_string()))?;
  fs::write(dir.join(format!("{n}.json")), json!({ "why": why, "at": crate::threads::now() }).to_string()).map_err(|e| e.to_string())?;
  Ok(n)
}
/// Each one's files as last seen, so the folder's watched for what's changed since (`watch`).
static SEEN: std::sync::Mutex<Option<std::collections::HashMap<String, String>>> = std::sync::Mutex::new(None);
fn seen(id: &str, p: String) { SEEN.lock().unwrap().get_or_insert_with(Default::default).insert(id.into(), p); }
/// The one being made in this tab by that id.
fn made_here_in(tab: &str, id: &str) -> Result<crate::extension::Ext, String> {
  crate::extension::installed().into_iter().find(|e| e.id == id && e.tab.as_deref() == Some(tab)).ok_or_else(|| format!("{id} isn’t being made in this tab"))
}

/// A new kind of card made in a tab, from its files: checked as it'd be installed, written to the
/// tab's folder, its first version kept, and offered in the tab. Its id, kind and name.
pub fn make_in_tab(app: &AppHandle, tab: &str, files: &Value) -> Result<(String, String, String), String> {
  let d = json!({ "files": files });
  check(app, &d, None)?;
  let m = manifest(&d)?;
  let id = id_of(&d).ok_or("it has no id")?;
  if crate::extension::installed().iter().any(|e| e.id == id) { return Err(format!("{id} is already installed or being made: pick another id, or change it with change_extension")); }
  let dir = in_tab(app, tab, &id)?;
  write_out(&d, &dir)?;
  keep_version(app, tab, &id, &d, "Made")?;
  seen(&id, print(&read_folder(&dir)));
  let kind = m["data"]["kind"].as_str().unwrap_or("").to_string();
  crate::extension::changed(app, &kind);
  Ok((id.clone(), kind, m["name"].as_str().unwrap_or(&id).to_string()))
}
/// Its sample data, which its first card shows: sample.json, or nothing.
pub fn sample_in_tab(app: &AppHandle, tab: &str, id: &str) -> String {
  in_tab(app, tab, id).ok().and_then(|d| fs::read_to_string(d.join("sample.json")).ok()).filter(|t| serde_json::from_str::<Value>(t).is_ok()).unwrap_or_else(|| "{}".into())
}
/// Its files changed (each written whole, or taken out as null), straight away: checked first, a
/// version kept, and its cards loaded again.
pub fn change_in_tab(app: &AppHandle, tab: &str, id: &str, files: &Value, why: &str) -> Result<(), String> {
  let e = made_here_in(tab, id)?;
  let now = read_folder(&e.dir);
  let mut next = now.clone();
  let all = next["files"].as_object_mut().ok_or("it has no files")?;
  for (path, text) in files.as_object().ok_or("“files” should be an object of each file’s text by its path")? {
    if !plain_path(path) { return Err(format!("“{path}” isn’t a plain path")); }
    match text { Value::Null => { all.remove(path); } Value::String(_) => { all.insert(path.clone(), text.clone()); } _ => return Err(format!("{path} should be its text, or null to take it out")) }
  }
  if next == now { return Err("that changes nothing".into()); }
  check(app, &next, Some(id))?;
  for (path, _) in now["files"].as_object().into_iter().flatten() { if next["files"].get(path).is_none() { let _ = fs::remove_file(e.dir.join(path)); } }
  for (path, text) in next["files"].as_object().into_iter().flatten() {
    if now["files"].get(path) == Some(text) { continue; }
    let to = e.dir.join(path);
    to.parent().map(fs::create_dir_all).transpose().map_err(|e| e.to_string())?;
    fs::write(&to, text.as_str().unwrap_or("")).map_err(|e| e.to_string())?;
  }
  keep_version(app, tab, id, &next, why)?;
  seen(id, print(&read_folder(&e.dir)));
  crate::extension::rebuilt(app, id);
  Ok(())
}
/// What it is, for the AI: without a path, its folder, every file's path and size, then
/// extension.json and its card's page; with one, that file.
pub fn read_in_tab(tab: &str, id: &str, path: Option<&str>) -> Result<String, String> {
  let e = made_here_in(tab, id)?;
  let d = read_folder(&e.dir);
  let files = files(&d)?;
  if let Some(p) = path.filter(|p| !p.is_empty()) {
    let text = files.get(p).and_then(Value::as_str).ok_or_else(|| format!("there’s no {p}: its files are {}", files.keys().cloned().collect::<Vec<_>>().join(", ")))?;
    return Ok(format!("{p}:\n\n{text}"));
  }
  let list: Vec<String> = files.iter().map(|(p, t)| format!("- {p} ({} characters)", t.as_str().map_or(0, str::len))).collect();
  let page = manifest(&d).ok().and_then(|m| m["card"].as_str().map(String::from)).unwrap_or_else(|| "card.html".into());
  let main: Vec<String> = ["extension.json", page.as_str()].iter().filter_map(|p| files.get(*p).and_then(Value::as_str).map(|t| format!("{p}:\n\n{t}"))).collect();
  Ok(format!("Its folder, which the user can edit too: {}\nIts files:\n{}\n\n{}", e.dir.display(), list.join("\n"), main.join("\n\n")))
}
/// How its cards went once they'd loaded again, in words for the AI: what went wrong in each, or that
/// it showed with nothing wrong; and whether it's installable as it is.
pub fn how_it_went(app: &AppHandle, tab: &str, id: &str) -> String {
  let mut said = Vec::new();
  if let Ok(e) = made_here_in(tab, id) { if let Err(problem) = check(app, &read_folder(&e.dir), Some(id)) { said.push(format!("As its files are, it can’t be installed: {problem}.")); } }
  let all = crate::extension::tried(id, std::time::Duration::from_secs(6));
  if all.is_empty() { said.push("No card of it is open in the tab, so it wasn’t tried.".into()); }
  for (n, t) in all.iter().enumerate() {
    let which = if all.len() > 1 { format!("Its card {}", n + 1) } else { "Its card".into() };
    if !t.errors.is_empty() { said.push(format!("{which} had these errors:\n{}", t.errors.iter().map(|e| format!("- {e}")).collect::<Vec<_>>().join("\n"))); }
    if !t.ready { said.push(format!("{which} didn’t finish loading within 6 seconds.")); }
    else if !t.shows { said.push(format!("{which} loaded, but shows nothing.")); }
    else if t.errors.is_empty() { said.push(format!("{which} loaded and shows something, with no errors.")); }
  }
  said.join("\n")
}
/// Its versions, newest first: each one's number and why it was made.
pub fn versions_in_tab(app: &AppHandle, tab: &str, id: &str) -> Result<Vec<Value>, String> {
  made_here_in(tab, id)?;
  let dir = versions(app, tab, id)?;
  let mut all: Vec<Value> = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_string_lossy().parse::<u64>().ok()).map(|n| {
    let about: Value = fs::read_to_string(dir.join(format!("{n}.json"))).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    json!({ "version": n, "why": about["why"], "at": about["at"] })
  }).collect();
  all.sort_by_key(|v| std::cmp::Reverse(v["version"].as_u64().unwrap_or(0)));
  Ok(all)
}
/// It put back as it was at a version of it: kept as a new version.
pub fn restore_in_tab(app: &AppHandle, tab: &str, id: &str, n: u64) -> Result<(), String> {
  let e = made_here_in(tab, id)?;
  let at = versions(app, tab, id)?.join(n.to_string());
  if !at.is_dir() { return Err(format!("there’s no version {n}")); }
  let then = read_folder(&at);
  let now = read_folder(&e.dir);
  let mut files = serde_json::Map::new();
  for (p, _) in now["files"].as_object().into_iter().flatten() { if then["files"].get(p).is_none() { files.insert(p.clone(), Value::Null); } }
  for (p, t) in then["files"].as_object().into_iter().flatten() { files.insert(p.clone(), t.clone()); }
  change_in_tab(app, tab, id, &Value::Object(files), &format!("Back to version {n}"))
}
/// What a tab's called, for the Extensions tab: its name, or its card in front's title, as its tab
/// shows it.
fn tab_name(app: &AppHandle, tab: &str) -> String {
  let Some(r) = crate::tabs::read(app, tab) else { return "a tab".into() };
  if let Some(n) = r["name"].as_str().filter(|n| !n.trim().is_empty()) { return n.into(); }
  let titles: Vec<String> = r["layout"]["cards"].as_array().into_iter().flatten().filter_map(|c| c["title"].as_str().map(String::from)).collect();
  // (Named by its card in front, the last of them, as its tab is: bar.html's tabNameOf.)
  match titles.len() { 0 => "a tab".into(), 1 => titles[0].clone(), n => format!("{} +{}", titles[n - 1], n - 1) }
}
/// Every kind of card being built in a tab, for the Extensions tab (the user's choice, 2026-12-31):
/// what's offered of it, the tab, its versions, and whether it'd move to Made on this Mac as it is.
#[tauri::command(async)]
pub fn extension_builds(app: AppHandle) -> Vec<Value> {
  let shown = crate::extension::extensions();
  crate::extension::installed().into_iter().filter_map(|e| {
    let tab = e.tab.clone()?;
    let x = shown.iter().find(|x| x["id"] == e.id.as_str())?;
    let d = read_folder(&e.dir);
    Some(json!({ "id": e.id, "name": x["name"], "kind": x["kind"], "icon": x["icon"], "version": e.manifest["version"],
      "tab": tab, "tab_name": tab_name(&app, &tab), "versions": versions_in_tab(&app, &tab, &e.id).unwrap_or_default(),
      "asks": e.manifest["asks"], "problem": check(&app, &d, Some(&e.id)).err() }))
  }).collect()
}
/// One being built in a tab put back as it was at a version, from the Extensions tab: kept as a new
/// version, its cards reloading.
#[tauri::command(async)]
pub fn extension_build_restore(app: AppHandle, tab: String, id: String, version: u64) -> Result<(), String> {
  // (Which tells the window's pages: `changed`.)
  restore_in_tab(&app, &tab, &id, version)
}
/// One being built in a tab removed, asked first: its files and versions deleted, so it's offered
/// nowhere; its cards' data kept, as a removed extension's is.
#[tauri::command(async)]
pub fn extension_build_remove(app: AppHandle, tab: String, id: String) -> Result<bool, String> {
  let e = made_here_in(&tab, &id)?;
  let name = e.manifest["name"].as_str().unwrap_or(&id).to_string();
  if !crate::tabs::ask_sure(app.clone(), format!("Remove {name}?"), format!("It’s no longer offered in {}, its cards there close, and its files and every version of it are deleted. This can’t be undone. Its cards’ own data is kept.", tab_name(&app, &tab)), "Remove".into()) { return Ok(false); }
  fs::remove_dir_all(&e.dir).map_err(|e| e.to_string())?;
  let _ = fs::remove_dir_all(versions(&app, &tab, &id)?);
  if let Some(s) = SEEN.lock().unwrap().as_mut() { s.remove(&id); }
  let kind = e.manifest["data"]["kind"].as_str().unwrap_or("").to_string();
  crate::extension::changed(&app, &kind);
  let _ = app.emit("extension-build-removed", json!({ "tab": tab, "kind": kind }));
  Ok(true)
}

/// One made in a tab moved to "Made on this Mac" (its card's ⋯ menu; the user's choice, 2026-12-31:
/// "they can move the best builds to the made on this mac"), asked first: installed from there,
/// written to its folder there, and no longer the tab's own. Its
/// cards in the tab go on as they are; its versions stay in the tab's folder.
#[tauri::command(async)]
pub fn extension_share(app: AppHandle, tab: String, kind: String) -> Result<bool, String> {
  let e = crate::extension::installed().into_iter().find(|e| e.tab.as_deref() == Some(tab.as_str()) && e.manifest["data"]["kind"] == kind.as_str()).ok_or("it isn’t being made in this tab")?;
  let name = e.manifest["name"].as_str().unwrap_or(&e.id).to_string();
  let d = read_folder(&e.dir);
  check(&app, &d, Some(&e.id)).map_err(|p| format!("{name} can’t be moved as it is: {p}"))?;
  // (Not added to any type of tab: a type's kinds are chosen in Settings only, the user's rule,
  // 2026-12-31. Built in a Playground, which takes any kind.)
  if !crate::tabs::ask_sure(app.clone(), format!("Move {name} to Made on this Mac?"), "It’ll be one of your kinds of card, offered in every Playground tab, and in a type of tab once it’s chosen for it in Settings › Tab types. From then on, changes to it are drafts, to accept or discard.".into(), "Move".into()) { return Ok(false); }
  crate::extension::install(&app, FROM, &e.dir, None)?;
  let at = folder(&app, &e.id)?;
  write_out(&d, &at)?;
  keep_print(&app, &e.id, &print(&read_folder(&at)));
  let _ = fs::remove_dir_all(&e.dir);
  if let Some(s) = SEEN.lock().unwrap().as_mut() { s.remove(&e.id); }
  crate::extension::rebuilt(&app, &e.id);
  Ok(true)
}

/// Each one being made in a tab watched: what's changed in its folder (the person's editor, an agent
/// working on it) kept as a version, and its cards loaded again.
pub fn watch(app: AppHandle) {
  std::thread::spawn(move || loop {
    std::thread::sleep(std::time::Duration::from_millis(700));
    for e in crate::extension::installed().into_iter().filter(|e| e.tab.is_some()) {
      let d = read_folder(&e.dir);
      let p = print(&d);
      let was = SEEN.lock().unwrap().as_ref().and_then(|s| s.get(&e.id).cloned());
      seen(&e.id, p.clone());
      if was.is_none_or(|w| w == p) || d["files"].as_object().is_none_or(|f| f.is_empty()) { continue; }
      let _ = keep_version(&app, e.tab.as_deref().unwrap_or(""), &e.id, &d, "Changed in its folder");
      crate::extension::rebuilt(&app, &e.id);
    }
  });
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
