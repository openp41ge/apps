//! Storefronts (plans/2026-12-29-extensions.md): git repositories of extensions, each in a folder of
//! its own, with a catalogue at the root, storefront.json, which names it (the user's choice,
//! 2026-12-29: the store's tab is named "by the config file in the repo we reference when connecting
//! it"). A person registers one by any git address (the user's choice), and installs from it what
//! they want; nothing is bought or sold. A private one is reached with the person's own git sign-in,
//! never one the app asks for or keeps.
//!
//! Each is kept in the app's data folder, `storefronts/<id>/`: a bare clone of it (`git/`), and its
//! tree at the newest commit (`tree/`), which its store pages are shown from and its extensions
//! installed from (extension.rs). An extension installed stays at its commit until the person updates
//! it. The openp41ge storefront is built in: its home is openp41ge/storefront (made 2026-12-29, the
//! user's yes), whose address its storefront.json gives; the app holds a copy of it (`extensions/`),
//! its tree until it's first fetched, so it works with no network, and its extensions are installed
//! from that copy the first time the app opens. Check for Updates fetches it, as any other's.

use crate::extension;
use serde_json::{json, Value};
use std::{fs, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter};

pub const BUILTIN: &str = "openp41ge";
/// Only one change to the storefronts at a time.
static LOCK: Mutex<()> = Mutex::new(());

fn root(app: &AppHandle) -> Option<PathBuf> { crate::store_dir(app).map(|d| d.join("storefronts")) }
/// The built-in storefront's tree, written by extension.rs as the app starts.
pub fn builtin_tree(app: &AppHandle) -> Option<PathBuf> { root(app).map(|r| r.join(BUILTIN).join("tree")) }

/// Where the built-in storefront's repository is (its storefront.json's `address`).
fn builtin_address() -> Option<String> {
  extension::BUNDLED.iter().find(|(p, _)| *p == "storefront.json").and_then(|(_, b)| serde_json::from_slice::<Value>(b).ok()).and_then(|v| v["address"].as_str().map(String::from))
}
/// Whether the built-in storefront's been fetched from its repository: its tree is then that, not the
/// app's copy (but in a development build, always the copy, being what's worked on).
pub fn builtin_fetched(app: &AppHandle) -> bool { !cfg!(debug_assertions) && root(app).is_some_and(|r| r.join(BUILTIN).join("git").is_dir()) }
/// The commit a storefront's tree is at, if it's a repository's.
fn commit_of(app: &AppHandle, id: &str) -> Option<String> {
  let git = root(app)?.join(id).join("git");
  if !git.is_dir() || (id == BUILTIN && !builtin_fetched(app)) { return None; }
  crate::repo::run(crate::repo::git().arg("-C").arg(&git).args(["rev-parse", "--verify", "HEAD^{commit}"])).ok().map(|o| String::from_utf8_lossy(&o).trim().to_string())
}

/// The storefronts registered (storefronts.json, beside their folders): each one's id and the address
/// it's from. The built-in one is first, and isn't kept there.
fn registered(app: &AppHandle) -> Vec<Value> { root(app).and_then(|r| fs::read_to_string(r.join("storefronts.json")).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn keep(app: &AppHandle, all: &[Value]) -> Result<(), String> {
  let r = root(app).ok_or("there’s no data folder")?;
  fs::create_dir_all(&r).map_err(|e| e.to_string())?;
  fs::write(r.join("storefronts.json"), serde_json::to_string_pretty(all).unwrap_or_default()).map_err(|e| e.to_string())
}
fn ids(app: &AppHandle) -> Vec<String> { std::iter::once(BUILTIN.to_string()).chain(registered(app).iter().filter_map(|s| s["id"].as_str().map(String::from))).collect() }
fn plain(s: &str) -> bool { !s.is_empty() && s.len() <= 80 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) }

/// A storefront's catalogue, its storefront.json, as far as it's to be believed: its name (which
/// names the store's tab), who publishes it, a line saying what it is and its home.
fn catalogue(tree: &std::path::Path) -> Value {
  let kept: Value = fs::read_to_string(tree.join("storefront.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
  let text = |v: &Value, most: usize| v.as_str().map(|s| s.trim().chars().take(most).collect::<String>()).filter(|s| !s.is_empty());
  json!({ "name": text(&kept["name"], 40).unwrap_or_else(|| "Store".into()), "publisher": text(&kept["publisher"], 80), "summary": text(&kept["summary"], 200), "home": text(&kept["home"], 200) })
}
fn tree(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  if !ids(app).iter().any(|i| i == id) { return Err("there’s no such storefront".into()); }
  Ok(root(app).ok_or("there’s no data folder")?.join(id).join("tree"))
}
/// Where a folder of a storefront's is served for its store page (extension.rs's previews).
fn host(id: &str, folder: &str) -> String { format!("p-{id}-{folder}").to_ascii_lowercase() }

/// Every storefront registered, the built-in one first.
#[tauri::command]
pub fn storefronts(app: AppHandle) -> Vec<Value> {
  let mut all = Vec::new();
  // (What's made on this Mac: maker.rs.)
  let made = json!({ "id": crate::maker::FROM, "name": MADE_HERE, "builtin": true, "local": true });
  for id in ids(&app) {
    let Ok(t) = tree(&app, &id) else { continue };
    let mut c = catalogue(&t);
    c["id"] = json!(id);
    c["builtin"] = json!(id == BUILTIN);
    c["from"] = registered(&app).iter().find(|s| s["id"] == id.as_str()).map(|s| s["from"].clone()).unwrap_or(Value::Null);
    all.push(c);
  }
  // (Made on this Mac first, then the built-in one: the user's choice, 2026-12-31.)
  all.insert(0, made);
  all
}

/// The extensions made on this Mac, by the person's AI (maker.rs), as a storefront: each installed,
/// as it is.
const MADE_HERE: &str = "Made on this Mac";
fn made_here(app: &AppHandle) -> Result<Value, String> {
  let mut all = Vec::new();
  for k in extension::kept(app).into_iter().filter(|k| k["from"] == crate::maker::FROM) {
    let id = k["id"].as_str().unwrap_or("");
    let Some(e) = extension::installed().into_iter().find(|e| e.id == id) else { continue };
    let Some(mut i) = extension::store_info(&e.dir, id) else { continue };
    i["folder"] = json!(id);
    i["installed"] = k["version"].clone();
    i["elsewhere"] = json!(false);
    if i["summary"].as_str().is_none_or(str::is_empty) { i["summary"] = json!("Made on this Mac, by your AI."); }
    all.push(i);
  }
  Ok(json!({ "id": crate::maker::FROM, "name": MADE_HERE, "summary": "Kinds of card your AI has made for you, kept on this Mac.", "builtin": true, "local": true, "installed": all.len(), "extensions": all }))
}

/// One storefront (the built-in one, with no id), and its extensions: each one's folder, what its
/// store page says of it, and whether it's installed, from here or elsewhere, and at which version.
#[tauri::command]
pub fn storefront(app: AppHandle, id: Option<String>) -> Result<Value, String> {
  let id = id.unwrap_or_else(|| BUILTIN.into());
  if id == INSTALLED { return installed_all(&app); }
  if id == crate::maker::FROM { return made_here(&app); }
  let t = tree(&app, &id)?;
  let mut c = catalogue(&t);
  let kept = extension::kept(&app);
  let mut found = Vec::new();
  let mut folders: Vec<PathBuf> = fs::read_dir(&t).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join("extension.json").is_file()).collect();
  folders.sort();
  for dir in folders {
    let folder = dir.file_name().unwrap_or_default().to_string_lossy().to_string();
    if !plain(&folder) { continue; }
    let h = host(&id, &folder);
    let Some(mut info) = extension::store_info(&dir, &h) else { continue };
    extension::preview(&h, dir.clone());
    let had = kept.iter().find(|k| k["id"] == info["id"]);
    info["folder"] = json!(folder);
    info["installed"] = had.map(|k| k["version"].clone()).unwrap_or(Value::Null);
    info["elsewhere"] = json!(had.is_some_and(|k| k["from"] != id.as_str()));
    // (A kind another extension already makes, said before it's tried.)
    if info["problem"].is_null() { if let Some(other) = extension::installed().into_iter().find(|e| e.id != info["id"].as_str().unwrap_or("") && e.manifest["data"]["kind"] == info["kind"]) { info["problem"] = json!(format!("{} already makes “{}” cards", other.manifest["name"].as_str().unwrap_or(&other.id), info["kind"].as_str().unwrap_or(""))); } }
    found.push(info);
  }
  c["id"] = json!(id);
  c["builtin"] = json!(id == BUILTIN);
  c["extensions"] = json!(found);
  c["installed"] = json!(kept.len());
  Ok(c)
}

/// Everything installed, from every storefront, as a storefront of its own is shown (the plan: "and
/// everything installed, from every storefront… with any updates waiting"): each as its storefront
/// offers it now, so an update shows, or, if that storefront's gone, as it's installed.
pub const INSTALLED: &str = "installed";
fn installed_all(app: &AppHandle) -> Result<Value, String> {
  let mut all = Vec::new();
  let fronts = storefronts(app.clone());
  for k in extension::kept(app).into_iter().filter(|k| k["from"] != crate::maker::APP) {
    let (id, from) = (k["id"].as_str().unwrap_or(""), k["from"].as_str().unwrap_or(""));
    let offered = storefront(app.clone(), Some(from.to_string())).ok().and_then(|f| f["extensions"].as_array()?.iter().find(|e| e["id"] == id).cloned());
    let mut info = match offered {
      Some(o) => o,
      None => {
        let Some(e) = extension::installed().into_iter().find(|e| e.id == id) else { continue };
        let Some(mut i) = extension::store_info(&e.dir, id) else { continue };
        i["folder"] = json!(id);
        i["installed"] = k["version"].clone();
        i["gone"] = json!(true);
        i
      }
    };
    info["storefront"] = json!(from);
    info["from_name"] = fronts.iter().find(|f| f["id"] == from).map(|f| f["name"].clone()).unwrap_or(json!("a storefront that’s been removed"));
    info["elsewhere"] = json!(false);
    all.push(info);
  }
  Ok(json!({ "id": INSTALLED, "name": "Installed", "summary": "Everything installed, from every storefront.", "builtin": true, "installed": all.len(), "extensions": all }))
}

/// What one of a storefront's says of itself, for its store page.
#[tauri::command]
pub fn store_page(app: AppHandle, id: String, folder: String) -> Result<Value, String> {
  storefront(app, Some(id))?["extensions"].as_array().into_iter().flatten().find(|e| e["folder"] == folder.as_str()).cloned().ok_or_else(|| "it’s not in this storefront".into())
}

/// Its tree at its newest commit, written afresh from its clone: the commit.
fn checkout(dir: &std::path::Path) -> Result<String, String> {
  let git = dir.join("git");
  let commit = String::from_utf8_lossy(&crate::repo::run(crate::repo::git().arg("-C").arg(&git).args(["rev-parse", "--verify", "HEAD^{commit}"]))?).trim().to_string();
  let made = dir.join(".tree-new");
  let _ = fs::remove_dir_all(&made);
  fs::create_dir_all(&made).map_err(|e| e.to_string())?;
  let tar = crate::repo::run(crate::repo::git().arg("-C").arg(&git).args(["archive", "--format=tar", &commit]))?;
  if tar.len() > 200 * 1024 * 1024 { let _ = fs::remove_dir_all(&made); return Err("it’s bigger than 200 MB".into()); }
  use std::io::Write;
  let mut x = std::process::Command::new("/usr/bin/tar").arg("-x").arg("-C").arg(&made).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn().map_err(|e| e.to_string())?;
  x.stdin.take().ok_or("tar")?.write_all(&tar).map_err(|e| e.to_string())?;
  if !x.wait().map_err(|e| e.to_string())?.success() { let _ = fs::remove_dir_all(&made); return Err("its files couldn’t be read".into()); }
  let _ = fs::remove_dir_all(dir.join("tree"));
  fs::rename(&made, dir.join("tree")).map_err(|e| e.to_string())?;
  Ok(commit)
}

/// Registers a storefront by its git address (a web address, ssh, or a folder on this Mac), checked
/// as a repository's is (repo.rs): cloned, and its catalogue read. One that's already registered is
/// that one.
#[tauri::command(async)]
pub fn storefront_add(app: AppHandle, from: String) -> Result<Value, String> {
  let from = crate::repo::checked(&from)?;
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  if let Some(had) = registered(&app).into_iter().find(|s| s["from"] == from.as_str()) { return Ok(had); }
  let r = root(&app).ok_or("there’s no data folder")?;
  let id = crate::space::new_id("s");
  let dir = r.join(&id);
  fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
  let made = (|| {
    crate::repo::run(crate::repo::git().args(["clone", "--bare", "--quiet", "--"]).arg(&from).arg(dir.join("git")))?;
    let commit = checkout(&dir)?;
    if !dir.join("tree").join("storefront.json").is_file() { return Err("it isn’t a storefront: there’s no storefront.json at its root".to_string()); }
    Ok(commit)
  })();
  let commit = match made { Ok(c) => c, Err(e) => { let _ = fs::remove_dir_all(&dir); return Err(e); } };
  let mut all = registered(&app);
  let record = json!({ "id": id, "from": from, "commit": commit });
  all.push(record.clone());
  keep(&app, &all)?;
  let _ = app.emit("storefronts-changed", ());
  Ok(record)
}

/// Looks for what's new in a storefront: fetched, its tree its newest commit's. (The built-in one is
/// cloned from its address the first time.)
#[tauri::command(async)]
pub fn storefront_refresh(app: AppHandle, id: String) -> Result<(), String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let dir = tree(&app, &id)?.parent().ok_or("no folder")?.to_path_buf();
  if id == BUILTIN && !dir.join("git").is_dir() {
    let from = crate::repo::checked(&builtin_address().ok_or("the openp41ge storefront’s address isn’t known")?)?;
    let made = dir.join(".git-new");
    let _ = fs::remove_dir_all(&made);
    crate::repo::run(crate::repo::git().args(["clone", "--bare", "--quiet", "--"]).arg(&from).arg(&made))?;
    fs::rename(&made, dir.join("git")).map_err(|e| e.to_string())?;
  }
  if id == BUILTIN && cfg!(debug_assertions) {
    // (A development build shows the app's copy, which is what's being worked on: fetched, not shown.)
    crate::repo::run(crate::repo::git().arg("-C").arg(dir.join("git")).args(["fetch", "--quiet", "--prune", "origin", "+refs/heads/*:refs/heads/*"]))?;
    let _ = app.emit("storefronts-changed", ());
    return Ok(());
  }
  crate::repo::run(crate::repo::git().arg("-C").arg(dir.join("git")).args(["fetch", "--quiet", "--prune", "origin", "+refs/heads/*:refs/heads/*", "+refs/tags/*:refs/tags/*"]))?;
  let commit = checkout(&dir)?;
  let mut all = registered(&app);
  if let Some(s) = all.iter_mut().find(|s| s["id"] == id.as_str()) { s["commit"] = json!(commit); }
  keep(&app, &all)?;
  let _ = app.emit("storefronts-changed", ());
  Ok(())
}

/// Gives a storefront a new address (the user's choice, 2026-12-31: a storefront edited, from the
/// Stores tab): downloaded again from there, and only if it's a storefront, in place of what it had;
/// what's installed from it stays, its updates from the new address.
#[tauri::command(async)]
pub fn storefront_readdress(app: AppHandle, id: String, from: String) -> Result<Value, String> {
  if id == BUILTIN || id == crate::maker::FROM { return Err("that storefront is built in".into()); }
  let from = crate::repo::checked(&from)?;
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut all = registered(&app);
  let at = all.iter().position(|s| s["id"] == id.as_str()).ok_or("there’s no such storefront")?;
  if all[at]["from"] == from.as_str() { return Ok(all[at].clone()); }
  if all.iter().any(|s| s["from"] == from.as_str()) { return Err("another storefront has that address".into()); }
  let r = root(&app).ok_or("there’s no data folder")?;
  let (dir, made, was) = (r.join(&id), r.join(format!("{id}.new")), r.join(format!("{id}.was")));
  let _ = fs::remove_dir_all(&made);
  fs::create_dir_all(&made).map_err(|e| e.to_string())?;
  let got = (|| {
    crate::repo::run(crate::repo::git().args(["clone", "--bare", "--quiet", "--"]).arg(&from).arg(made.join("git")))?;
    let commit = checkout(&made)?;
    if !made.join("tree").join("storefront.json").is_file() { return Err("it isn’t a storefront: there’s no storefront.json at its root".to_string()); }
    Ok(commit)
  })();
  let commit = match got { Ok(c) => c, Err(e) => { let _ = fs::remove_dir_all(&made); return Err(e); } };
  // (Swapped in whole: the old clone set aside until the new one's in its place.)
  let _ = fs::remove_dir_all(&was);
  fs::rename(&dir, &was).map_err(|e| e.to_string())?;
  if let Err(e) = fs::rename(&made, &dir) { let _ = fs::rename(&was, &dir); return Err(e.to_string()); }
  let _ = fs::remove_dir_all(&was);
  all[at]["from"] = json!(from);
  all[at]["commit"] = json!(commit);
  keep(&app, &all)?;
  let _ = app.emit("storefronts-changed", ());
  Ok(all[at].clone())
}

/// Takes a storefront away, after asking: its clone and tree. What was installed from it stays
/// installed, with no updates. (Not the built-in one.)
#[tauri::command(async)]
pub fn storefront_remove(app: AppHandle, id: String) -> Result<bool, String> {
  if id == BUILTIN { return Err("the openp41ge storefront is built in".into()); }
  let name = catalogue(&tree(&app, &id)?)["name"].as_str().unwrap_or("this storefront").to_string();
  if !crate::tabs::ask_sure(app.clone(), format!("Remove {name}?"), "What you installed from it stays installed, with no updates. You can add it again by its address.".into(), "Remove".into()) { return Ok(false); }
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut all = registered(&app);
  all.retain(|s| s["id"] != id.as_str());
  keep(&app, &all)?;
  if let Some(r) = root(&app) { let _ = fs::remove_dir_all(r.join(&id)); }
  let _ = app.emit("storefronts-changed", ());
  Ok(true)
}

/// Installs, or updates, one of a storefront's extensions, from its tree as it is now.
#[tauri::command(async)]
pub fn extension_install(app: AppHandle, id: String, folder: String) -> Result<Value, String> {
  if !plain(&folder) { return Err("there’s no such extension".into()); }
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  extension::install(&app, &id, &tree(&app, &id)?.join(&folder), commit_of(&app, &id).as_deref())
}

/// Removes an extension, after asking.
#[tauri::command(async)]
pub fn extension_remove(app: AppHandle, id: String) -> Result<bool, String> {
  let name = extension::installed().into_iter().find(|e| e.id == id).map(|e| e.manifest["name"].as_str().unwrap_or(&e.id).to_string()).ok_or("it isn’t installed")?;
  if !crate::tabs::ask_sure(app.clone(), format!("Remove {name}?"), format!("Its cards stay, with what they show, and open again once you install {name} again."), "Remove".into()) { return Ok(false); }
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  extension::remove(&app, &id)?;
  Ok(true)
}
