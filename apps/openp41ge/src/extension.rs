//! Extensions (plans/2026-12-29-extension-format.md; the user's word, never "plugin"): a kind of card
//! that isn't the app's own, a folder of a manifest (extension.json), its card's page, its AI tools
//! (tools.js) and its store page. Installed in the app's data folder, `extensions/<id>/<version>/`,
//! with `extensions.json` saying which; until storefronts, those this repository holds
//! (`extensions/`, built into the program by build.rs) are installed as the app starts, as if from
//! the openp41ge storefront.
//!
//! Its pages are served from `openp41ge-x://<id>/`, so each extension's storage is its own, under a
//! strict content security policy. They get one command of the app's, `extension_call`, and a
//! channel the app tells them things on (capabilities/extensions.json): nothing else of the app's,
//! and only their own card's data, worked out here from the view that called, never from what the
//! page says. A card's page is in a view labelled `x-…`, apart from the app's own pages' (`v-…`),
//! as Tauri tells pages apart by their view's label.

use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::PathBuf, sync::Mutex};
use tauri::{ipc::Channel, AppHandle, Listener, Webview};

pub const SCHEME: &str = "openp41ge-x";
// (BUNDLED: [(path in extensions/, its bytes)], made by build.rs.)
// (And MAKER, maker/'s: src/maker.rs.)
include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

/// An extension installed: its manifest, and its folder. One being made in a tab (`tab`, its key)
/// is that tab's only, its folder the tab's, its files as they're being written (maker.rs; the user's
/// choice, 2026-12-31: "build a new card type in the tab only, to start").
#[derive(Clone)]
/// (`from`: the storefront it was installed from, or "" for one being made in a tab.)
pub struct Ext { pub id: String, pub manifest: Value, pub dir: PathBuf, pub tab: Option<String>, pub from: String }
static INSTALLED: Mutex<Vec<Ext>> = Mutex::new(Vec::new());
/// Each extension page's channel, by its view's label.
static CHANNELS: Mutex<Option<HashMap<String, Channel<Value>>>> = Mutex::new(None);
/// Which extension each view's page is, by its label: set as the app opens it.
static VIEWS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn root(app: &AppHandle) -> Option<PathBuf> { crate::store_dir(app).map(|d| d.join("extensions")) }
/// An id or a version as a folder's name: letters, digits, dots, dashes and underscores.
pub fn plain(s: &str) -> bool { !s.is_empty() && s.len() <= 80 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) }

/// Installs those this repository holds, as the openp41ge storefront's (storefront.rs), if they aren't
/// already at their version and the person hasn't removed them, and reads every one installed.
pub fn ready(app: &AppHandle) {
  let Some(root) = root(app) else { return };
  // (The built-in storefront's tree, written out as a registered one's is: storefront.rs.)
  let tree = crate::storefront::builtin_tree(app);
  // (Once it's been fetched from its repository, its tree is that, not this copy: storefront.rs.)
  if let Some(tree) = tree.as_ref().filter(|_| !crate::storefront::builtin_fetched(app)) {
    let _ = fs::remove_dir_all(tree);
    for (path, bytes) in BUNDLED {
      let to = tree.join(path);
      if to.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) { let _ = fs::write(&to, bytes); }
    }
  }
  // (The first run, the user's choice, 2026-12-29: "a person chooses what to install", with a
  // welcome explaining storefronts and installing cards. So nothing's installed unasked, but for
  // someone who kept cards of a built-in one before there were extensions, whose cards keep working.)
  let first = !root.join("extensions.json").exists();
  let had_kinds = if first { crate::library::kinds_kept(app) } else { Vec::new() };
  if first { let _ = keep_file(&root, &json!({ "installed": [], "removed": [], "welcome": true })); }
  let kept = kept_file(&root);
  let removed: Vec<String> = kept["removed"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
  let installed: Vec<Value> = kept["installed"].as_array().cloned().unwrap_or_default();
  if let Some(tree) = &tree {
    for folder in fs::read_dir(tree).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
      let Some(manifest) = fs::read_to_string(folder.join("extension.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
      let (Some(id), Some(version)) = (manifest["id"].as_str(), manifest["version"].as_str()) else { continue };
      if removed.iter().any(|r| r == id) { continue; }
      // (Only on the first run, if its kind's cards were kept before; never over one from another
      // storefront, and never updated without the person's say: a newer one's offered in the store.
      // In a development build, one installed is always as the repository has it, as it's what's
      // being worked on.)
      let had = installed.iter().find(|k| k["id"] == id);
      if had.is_none() && !(first && manifest["data"]["kind"].as_str().is_some_and(|k| had_kinds.iter().any(|h| h == k))) { continue; }
      if had.is_some_and(|k| k["from"] != crate::storefront::BUILTIN) { continue; }
      if had.is_some_and(|k| root.join(id).join(k["version"].as_str().unwrap_or("")).exists()) && !cfg!(debug_assertions) { continue; }
      let _ = version;
      if let Err(e) = install(app, crate::storefront::BUILTIN, &folder, None) { eprintln!("extension {id} not installed: {e}"); }
    }
  }
  crate::maker::ready(app);
  load(app);
  crate::maker::watch(app.clone());
  reap(app.clone());
  // What changes in the library, told to each extension page about its own document only.
  let heard = app.clone();
  app.listen_any("library-changed", move |event| {
    let Ok(said) = serde_json::from_str::<Value>(event.payload()) else { return };
    let labels: Vec<String> = CHANNELS.lock().unwrap().as_ref().map(|c| c.keys().cloned().collect()).unwrap_or_default();
    for label in labels {
      if let Some(document) = card_document_moved(&said["library"], &label, &said["moved"]) { tell(&heard, &label, "library-changed", json!({ "library": { "documents": [document] }, "moved": said["moved"] })); }
    }
  });
}

/// extensions.json: what's installed (`installed`: each one's id, version, the storefront it's from and
/// the commit), and the built-in storefront's the person removed (`removed`), not put back as the app
/// starts.
fn kept_file(root: &std::path::Path) -> Value {
  let kept: Value = fs::read_to_string(root.join("extensions.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
  let list = |k: &str| kept[k].as_array().cloned().unwrap_or_default();
  json!({ "installed": list("installed"), "removed": list("removed"), "welcome": kept["welcome"].as_bool().unwrap_or(false) })
}
fn keep_file(root: &std::path::Path, kept: &Value) -> Result<(), String> {
  fs::create_dir_all(root).map_err(|e| e.to_string())?;
  fs::write(root.join("extensions.json"), serde_json::to_string_pretty(kept).unwrap_or_default()).map_err(|e| e.to_string())
}
/// What's installed, as extensions.json says: each one's id, version, storefront and commit.
pub fn kept(app: &AppHandle) -> Vec<Value> { root(app).map(|r| kept_file(&r)["installed"].as_array().cloned().unwrap_or_default()).unwrap_or_default() }
/// Reads every one installed.
fn load(app: &AppHandle) {
  let Some(root) = root(app) else { return };
  let mut all = Vec::new();
  for k in kept_file(&root)["installed"].as_array().into_iter().flatten() {
    let (Some(id), Some(version)) = (k["id"].as_str().filter(|s| plain(s)), k["version"].as_str().filter(|s| plain(s))) else { continue };
    let dir = root.join(id).join(version);
    if let Some(manifest) = fs::read_to_string(dir.join("extension.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|m| m["id"] == id) {
      all.push(Ext { id: id.into(), manifest, dir, tab: None, from: k["from"].as_str().unwrap_or("").into() });
    }
  }
  // (And those being made in a tab, from its folder, as they are: one whose extension.json can't be
  // read just now keeps the manifest it had.)
  let had = installed();
  for (key, dir) in crate::place::every_tab(app) {
    for e in fs::read_dir(dir.join("extensions")).into_iter().flatten().flatten() {
      let id = e.file_name().to_string_lossy().to_string();
      if !plain(&id) || all.iter().any(|x| x.id == id) { continue; }
      let read = fs::read_to_string(e.path().join("extension.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|m| m["id"] == id.as_str());
      let Some(manifest) = read.or_else(|| had.iter().find(|x| x.id == id && x.tab.as_deref() == Some(key.as_str())).map(|x| x.manifest.clone())) else { continue };
      all.push(Ext { id, manifest, dir: e.path(), tab: Some(key.clone()), from: String::new() });
    }
  }
  *INSTALLED.lock().unwrap() = all;
}

/// The kinds of card that are the app's own, and the names it keeps for itself, which no extension
/// may take.
const APP_KINDS: &[&str] = &["pdf", "note", "notes", "table", "tables", "code", "codes", "diagrams", "web", "start", "thread", "threads", "topic", "home", "settings", "store", "markdown", "repo"];
const MOST_FILES: usize = 400;
const MOST_BYTES: u64 = 25 * 1024 * 1024;

/// Whether a manifest is one this app can install: its id, version and kind plain, its kind not the
/// app's own, and its AI tools named for its kind (`read_<kind>`, `change_<kind>`, `new_<kind>`…), so
/// no two extensions' tools, nor the app's, can share a name. What's wrong, if it isn't.
pub fn checked(manifest: &Value) -> Result<(), String> {
  let id = manifest["id"].as_str().filter(|s| plain(s) && !s.starts_with("p-")).ok_or("its id isn’t plain (letters, digits, dots, dashes)")?;
  manifest["version"].as_str().filter(|s| plain(s)).ok_or("its version isn’t plain")?;
  if manifest["app"].as_u64() != Some(1) { return Err(format!("{id} is made for another version of openp41ge")); }
  let kind = manifest["data"]["kind"].as_str().filter(|k| !k.is_empty() && k.len() <= 40 && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())).ok_or("its kind of card isn’t plain (lower-case letters and digits)")?;
  if APP_KINDS.contains(&kind) { return Err(format!("“{kind}” cards are the app’s own")); }
  for t in manifest["tools"].as_array().into_iter().flatten() {
    let name = t["name"].as_str().unwrap_or("");
    let ok = name.strip_suffix(&format!("_{kind}")).is_some_and(|verb| !verb.is_empty() && verb.chars().all(|c| c.is_ascii_lowercase()));
    if !ok { return Err(format!("its AI tool “{name}” isn’t named for its kind, as a verb and _{kind}")); }
    if !matches!(t["does"].as_str(), Some("read" | "change" | "make")) { return Err(format!("its AI tool “{name}” doesn’t say whether it reads, changes or makes")); }
  }
  Ok(())
}

/// Whether the store's welcome is still to be seen (the first run's), and seen.
#[tauri::command]
pub fn store_welcome(app: AppHandle) -> bool { root(&app).is_some_and(|r| kept_file(&r)["welcome"] == true) }
#[tauri::command]
pub fn store_welcomed(app: AppHandle) -> Result<(), String> {
  let root = root(&app).ok_or("there’s no data folder")?;
  let mut kept = kept_file(&root);
  kept["welcome"] = json!(false);
  keep_file(&root, &kept)
}

/// Installs the extension in a folder of a storefront's (`from`, the storefront's id; `commit`, the
/// commit it's from, if it's a repository's), over any other version of it, so long as it's not
/// another storefront's, and its kind isn't another extension's. Only its plain files are copied
/// (never a link), so many and so big at most.
pub fn install(app: &AppHandle, from: &str, folder: &std::path::Path, commit: Option<&str>) -> Result<Value, String> {
  let root = root(app).ok_or("there’s no data folder")?;
  let manifest: Value = fs::read_to_string(folder.join("extension.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or("it has no extension.json")?;
  checked(&manifest)?;
  let (id, version, kind) = (manifest["id"].as_str().unwrap_or(""), manifest["version"].as_str().unwrap_or(""), manifest["data"]["kind"].as_str().unwrap_or(""));
  let mut kept = kept_file(&root);
  if let Some(other) = kept["installed"].as_array().into_iter().flatten().find(|k| k["id"] == id && k["from"] != from) {
    return Err(format!("{id} is already installed from another storefront ({}): remove it first", other["from"].as_str().unwrap_or("")));
  }
  if let Some(other) = installed().into_iter().find(|e| e.id != id && e.manifest["data"]["kind"] == kind) {
    return Err(format!("{} already makes “{kind}” cards", other.manifest["name"].as_str().unwrap_or(&other.id)));
  }
  // Its files, plain ones only.
  let mut files = Vec::new();
  fn walk(dir: &std::path::Path, under: &std::path::Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for e in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
      let kind = e.file_type().map_err(|e| e.to_string())?;
      if e.file_name().to_string_lossy().starts_with('.') || kind.is_symlink() { continue; }
      if kind.is_dir() { walk(&e.path(), under, files)?; } else if kind.is_file() { files.push(e.path().strip_prefix(under).map_err(|e| e.to_string())?.to_path_buf()); }
      if files.len() > MOST_FILES { return Err(format!("it has more than {MOST_FILES} files")); }
    }
    Ok(())
  }
  walk(folder, folder, &mut files)?;
  let bytes: u64 = files.iter().filter_map(|f| fs::metadata(folder.join(f)).ok()).map(|m| m.len()).sum();
  if bytes > MOST_BYTES { return Err("it’s bigger than 25 MB".into()); }
  let made = root.join(id).join(format!(".{version}-new"));
  let _ = fs::remove_dir_all(&made);
  for f in &files {
    let to = made.join(f);
    if !to.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) || fs::copy(folder.join(f), &to).is_err() { let _ = fs::remove_dir_all(&made); return Err("its files couldn’t be copied".into()); }
  }
  // In its place, any other version of it gone.
  for old in fs::read_dir(root.join(id)).into_iter().flatten().flatten() { if old.file_name() != made.file_name().unwrap_or_default() { let _ = fs::remove_dir_all(old.path()); } }
  fs::rename(&made, root.join(id).join(version)).map_err(|e| e.to_string())?;
  let record = json!({ "id": id, "version": version, "from": from, "commit": commit });
  if let Some(all) = kept["installed"].as_array_mut() { all.retain(|k| k["id"] != id); all.push(record.clone()); }
  if let Some(r) = kept["removed"].as_array_mut() { r.retain(|r| r != id); }
  keep_file(&root, &kept)?;
  changed(app, kind);
  Ok(record)
}

/// Takes an extension away (the person's choice, asked first in store.html's tab): its folder, and its
/// line in extensions.json. What its cards show is the person's, and stays, to open again once it's
/// installed again. One of the built-in storefront's isn't put back as the app starts.
pub fn remove(app: &AppHandle, id: &str) -> Result<(), String> {
  let root = root(app).ok_or("there’s no data folder")?;
  let ext = by_id(id).ok_or("it isn’t installed")?;
  let mut kept = kept_file(&root);
  if kept["installed"].as_array().into_iter().flatten().any(|k| k["id"] == id && k["from"] == crate::maker::APP) { return Err("it’s the app’s own".into()); }
  let builtin = kept["installed"].as_array().into_iter().flatten().any(|k| k["id"] == id && k["from"] == crate::storefront::BUILTIN);
  if let Some(all) = kept["installed"].as_array_mut() { all.retain(|k| k["id"] != id); }
  if builtin { match kept["removed"].as_array_mut() { Some(r) => r.push(json!(id)), None => kept["removed"] = json!([id]) } }
  keep_file(&root, &kept)?;
  let _ = fs::remove_dir_all(root.join(id));
  changed(app, ext.manifest["data"]["kind"].as_str().unwrap_or(""));
  Ok(())
}

/// After one's installed, updated or removed: read again, its tools' view closed and what they said
/// of themselves forgotten, and the window told.
pub fn changed(app: &AppHandle, kind: &str) {
  use tauri::{Emitter, Manager};
  load(app);
  if let Some(a) = ABOUT.lock().unwrap().as_mut() { a.remove(kind); }
  let tools: Vec<String> = USED.lock().unwrap().as_mut().map(|u| u.drain().map(|(l, _)| l).collect()).unwrap_or_default();
  for label in tools { closed(&label); if let Some(v) = app.get_webview(&label) { let _ = v.close(); } }
  let _ = app.emit("extensions-changed", extensions());
  crate::menu_again(app);
  crate::agent::tools_changed();
}

pub fn installed() -> Vec<Ext> { INSTALLED.lock().unwrap().clone() }
pub fn by_id(id: &str) -> Option<Ext> { INSTALLED.lock().unwrap().iter().find(|e| e.id == id).cloned() }
/// The extension whose cards show documents of a kind (`data.kind` in its manifest).
pub fn for_kind(kind: &str) -> Option<Ext> { INSTALLED.lock().unwrap().iter().find(|e| e.manifest["data"]["kind"] == kind).cloned() }
/// What the window's page needs of each: its id, the kind of document its cards show, its name and
/// its card's page.
#[tauri::command]
pub fn extensions() -> Vec<Value> {
  installed().iter().map(|e| {
    let d = &e.manifest["data"];
    let name = e.manifest["name"].as_str().unwrap_or(&e.id).to_string();
    json!({ "id": e.id, "kind": d["kind"], "name": name, "page": format!("{SCHEME}://{}/{}", e.id, e.manifest["card"].as_str().unwrap_or("card.html")),
      "called": d["called"].as_str().unwrap_or(&name.to_lowercase()), "plural": d["plural"].as_str().map(String::from).unwrap_or_else(|| { let w = d["called"].as_str().unwrap_or(&name); let mut c = w.chars(); c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default() + "s" }),
      "icon": icon_of(&e.manifest, &e.dir, &e.id),
      // (The maker's: the Extensions tab's page, never a card offered: maker.rs.)
      "app": e.id == crate::maker::ID,
      // (One being made in a tab: offered in that tab only.)
      "tab": e.tab })
  }).collect()
}

/// Its icon's address: its own, or, with none (or none there), openp41ge's (the user's choice,
/// 2026-12-31: every card has an icon), served under its own address as /_app/1/icon.svg.
fn icon_of(manifest: &Value, dir: &std::path::Path, host: &str) -> String {
  match manifest["icon"].as_str().filter(|n| plain(n) && dir.join(n).is_file()) {
    Some(n) => format!("{SCHEME}://{host}/{n}"),
    None => format!("{SCHEME}://{host}/_app/1/icon.svg"),
  }
}
/// An extension's store page, from a folder of a storefront's tree (storefront.rs), served at `host`
/// for its banner: its name, version, icon and what it asks for, read from its manifest, never from
/// what it says of itself; and from its store.json, its summary, who publishes it, its tags, its
/// about (Markdown) and its banner's page.
pub fn store_info(dir: &std::path::Path, host: &str) -> Option<Value> {
  let manifest: Value = fs::read_to_string(dir.join("extension.json")).ok().and_then(|t| serde_json::from_str(&t).ok())?;
  let store: Value = fs::read_to_string(dir.join("store.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
  let file = |name: &Value| name.as_str().filter(|n| plain(n)).map(|n| dir.join(n));
  let about = file(&store["about"]).and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default();
  let banner = store["showcase"]["page"].as_str().filter(|p| *p == "store.html" && dir.join(p).exists()).map(|p| format!("{SCHEME}://{host}/{p}"));
  let text = |v: &Value, most: usize| v.as_str().map(|s| s.chars().take(most).collect::<String>()).unwrap_or_default();
  Some(json!({
    "id": text(&manifest["id"], 80), "name": text(&manifest["name"], 60), "version": text(&manifest["version"], 40), "kind": manifest["data"]["kind"],
    "icon": icon_of(&manifest, dir, host),
    "asks": manifest["asks"].as_array().cloned().unwrap_or_default(),
    "summary": text(&store["summary"], 200), "publisher": text(&store["publisher"], 80),
    "tags": store["tags"].as_array().map(|t| t.iter().filter_map(|x| x.as_str()).take(8).map(String::from).collect::<Vec<_>>()).unwrap_or_default(),
    "about": about.chars().take(20000).collect::<String>(), "banner": banner,
    "problem": checked(&manifest).err(),
  }))
}
/// The folders of storefronts' trees shown before they're installed, by the host they're served at
/// (`p-…`, which no extension's id may be): only as store pages are, sandboxed, with no network.
static PREVIEWS: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);
pub fn preview(host: &str, dir: PathBuf) { PREVIEWS.lock().unwrap().get_or_insert_with(HashMap::new).insert(host.into(), dir); }

/// The extension an address of ours is, by its host.
pub fn of_url(url: &str) -> Option<String> {
  let url = tauri::Url::parse(url).ok().filter(|u| u.scheme() == SCHEME)?;
  url.host_str().filter(|h| by_id(h).is_some()).map(String::from)
}
/// An app page of a kind an extension has taken (`diagram.html?…`, as the library's lists and cards
/// kept from before open them): the extension's card page, with the same query.
pub fn page_for(url: &str) -> Option<String> {
  let url = tauri::Url::parse(url).ok()?;
  let kind = url.path().trim_start_matches('/').strip_suffix(".html")?;
  let e = for_kind(kind)?;
  Some(format!("{SCHEME}://{}/{}{}", e.id, e.manifest["card"].as_str().unwrap_or("card.html"), url.query().map(|q| format!("?{q}")).unwrap_or_default()))
}
/// A view of an extension's opened, or closed.
pub fn opened(label: &str, url: &str) { if let Some(id) = of_url(url) { VIEWS.lock().unwrap().get_or_insert_with(HashMap::new).insert(label.into(), id); } }
pub fn closed(label: &str) {
  if let Some(v) = VIEWS.lock().unwrap().as_mut() { v.remove(label); }
  if let Some(c) = CHANNELS.lock().unwrap().as_mut() { c.remove(label); }
  if let Some(t) = TRIED.lock().unwrap().as_mut() { t.remove(label); }
}
/// Something told to an extension's page, on its channel: `what`, and what it is.
pub fn tell(_app: &AppHandle, label: &str, what: &str, payload: Value) -> bool {
  CHANNELS.lock().unwrap().as_ref().and_then(|c| c.get(label)).is_some_and(|c| c.send(json!({ "what": what, "payload": payload })).is_ok())
}

// --- Served ------------------------------------------------------------------------------------------

/// The app's side, served under every extension's own address at /_app/1/ (so it's the same origin
/// as the page: no cross-origin modules): only these of ui/.
const APP_FILES: &[(&str, &str)] = &[("card.js", "extension-card.js"), ("doc-bar.js", "doc-bar.js"), ("doc-bar.css", "doc-bar.css"), ("suggest-icons.js", "suggest-icons.js"), ("zoom.js", "zoom.js"), ("ask.js", "ask.js"), ("ask.css", "ask.css"), ("buttons.css", "buttons.css"), ("scrollbars.css", "scrollbars.css"), ("word-diff.js", "word-diff.js"), ("tools.html", "extension-tools.html"), ("tools-run.js", "extension-tools.js"), ("icon.svg", "extension-icon.svg")];

fn mime(path: &str) -> &'static str {
  match path.rsplit('.').next().unwrap_or("") {
    "html" => "text/html; charset=utf-8", "js" | "mjs" => "text/javascript; charset=utf-8", "css" => "text/css; charset=utf-8",
    "json" => "application/json", "svg" => "image/svg+xml", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp",
    "woff2" => "font/woff2", "md" => "text/markdown; charset=utf-8", _ => "application/octet-stream",
  }
}
/// Its pages' policy: its own files only, nothing inline, no network but the app's IPC (no host it
/// could ask for is in version 1). A store page's is stricter still: no IPC, and sandboxed, its
/// origin opaque, so not even its extension's own storage.
fn policy(id: &str, path: &str, shown: bool) -> String {
  let store = shown || path == "store.html";
  let connect = if store { "'none'" } else { "ipc: http://ipc.localhost" };
  // (Sandboxed, its origin is opaque, which 'self' never matches: its own address, named.)
  // (The maker's card shows a draft tried, in a frame: maker.rs.)
  let frames = if id == crate::maker::ID && !store { format!("{SCHEME}:") } else { "'none'".into() };
  let own = if store { format!("{SCHEME}://{id}") } else { "'self'".into() };
  format!("default-src 'none'; script-src {own}; style-src {own}; img-src {own} data: blob:; font-src {own}; media-src {own}; connect-src {connect}; base-uri 'none'; form-action 'none'; frame-src {frames}; object-src 'none'{}", if store { "; sandbox allow-scripts" } else { "" })
}
fn answer(status: u16, kind: &str, csp: Option<String>, body: Vec<u8>) -> tauri::http::Response<Vec<u8>> {
  let r = tauri::http::Response::builder().status(status).header("Content-Type", kind).header("X-Content-Type-Options", "nosniff").header("Cache-Control", "no-store");
  let r = match csp { Some(csp) => r.header("Content-Security-Policy", csp), None => r };
  r.body(body).unwrap_or_default()
}
/// (A store page's own files, which its sandbox, its origin opaque, asks for as `null`: answered for
/// that origin only, as its modules are fetched across origins.)
fn for_sandbox(request: &tauri::http::Request<Vec<u8>>, mut r: tauri::http::Response<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
  if request.headers().get("Origin").is_some_and(|o| o == "null") { r.headers_mut().insert("Access-Control-Allow-Origin", tauri::http::HeaderValue::from_static("null")); }
  r
}
/// A request for `openp41ge-x://<id>/<path>`.
pub fn serve(app: &AppHandle, request: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
  for_sandbox(request, serve_file(app, request))
}
fn serve_file(app: &AppHandle, request: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
  let uri = request.uri();
  let (Some(id), path) = (uri.host(), uri.path().trim_start_matches('/')) else { return answer(400, "text/plain", None, b"no extension".to_vec()) };
  // (An extension installed, or one of a storefront's shown before it is, only as a store page is.)
  let (dir, shown) = match by_id(id) { Some(e) => (e.dir, false), None => match PREVIEWS.lock().unwrap().as_ref().and_then(|p| p.get(id).cloned()) { Some(d) => (d, true), None => return answer(404, "text/plain", None, b"no such extension".to_vec()) } };
  if let Some(name) = path.strip_prefix("_app/1/") {
    // (A draft tried in the maker's card answers from its sample data only: maker.rs.)
    if shown && id.starts_with("p-try-") {
      if name == "sample.js" { return answer(200, mime(name), Some(policy(id, name, shown)), crate::maker::sample_module(&dir)); }
      if name == "card.js" { return match app.asset_resolver().get("extension-sample.js".to_string()) { Some(a) => answer(200, mime(name), Some(policy(id, name, shown)), a.bytes), None => answer(404, "text/plain", None, vec![]) }; }
    }
    let Some((_, file)) = APP_FILES.iter().find(|(n, _)| *n == name) else { return answer(404, "text/plain", None, vec![]) };
    return match app.asset_resolver().get(file.to_string()) { Some(a) => answer(200, mime(name), Some(policy(id, name, shown)), a.bytes), None => answer(404, "text/plain", None, vec![]) };
  }
  // (Nothing outside its folder: no `..`, nothing hidden.)
  if path.is_empty() || path.split('/').any(|p| p.is_empty() || p.starts_with('.')) { return answer(404, "text/plain", None, vec![]) }
  let file = dir.join(path);
  let inside = file.canonicalize().ok().zip(dir.canonicalize().ok()).is_some_and(|(f, d)| f.starts_with(d));
  if !inside { return answer(404, "text/plain", None, vec![]) }
  match fs::read(&file) { Ok(bytes) => answer(200, mime(path), Some(policy(id, path, shown)), bytes), Err(_) => answer(404, "text/plain", None, vec![]) }
}

// --- Its one door ---------------------------------------------------------------------------------

/// The document a card's view shows, in a library: the one with its draft.
fn card_document(library: &Value, label: &str) -> Option<Value> { card_document_moved(library, label, &Value::Null) }
/// (The same, its draft followed where it's moved, a preview discarded or written again, so its card's
/// told and goes to the one in its place: doc-bar.js.)
fn card_document_moved(library: &Value, label: &str, moved: &Value) -> Option<Value> {
  let draft = crate::manager::card_of(label)?.doc?;
  let draft = moved[draft.as_str()].as_str().map(String::from).unwrap_or(draft);
  library["documents"].as_array()?.iter().find(|d| files(d).iter().any(|f| *f == draft)).cloned()
}
fn files(document: &Value) -> Vec<String> {
  document["variations"].as_array().into_iter().flatten().flat_map(|v| v["drafts"].as_array().into_iter().flatten().chain(Some(&v["preview"]))).filter_map(|d| d["id"].as_str().map(String::from)).collect()
}

/// Everything an extension's page asks of the app (card.js, the app's side): `what`, with `args`.
/// Answered only for the card the asking view shows, of the extension it is.
/// The extension the asking view's page is, if it's one's card and still on its own pages.
fn asker(webview: &Webview) -> Result<Ext, String> {
  let label = webview.label();
  if !label.starts_with("x-") && !label.starts_with("xt-") { return Err("not an extension’s card".into()); }
  let id = VIEWS.lock().unwrap().as_ref().and_then(|v| v.get(label).cloned()).ok_or("not an extension’s card")?;
  if webview.url().ok().and_then(|u| of_url(u.as_str())).as_deref() != Some(id.as_str()) { return Err("not an extension’s card".into()); }
  by_id(&id).ok_or_else(|| "not installed".into())
}
/// The channel an extension's page hears the app on (`tell`).
#[tauri::command]
pub fn extension_listen(webview: Webview, channel: Channel<Value>) -> Result<(), String> {
  asker(&webview)?;
  CHANNELS.lock().unwrap().get_or_insert_with(HashMap::new).insert(webview.label().into(), channel);
  Ok(())
}
#[tauri::command(async)]
pub fn extension_call(app: AppHandle, webview: Webview, what: String, args: Option<Value>) -> Result<Value, String> {
  let ext = asker(&webview)?;
  let label = webview.label().to_string();
  let args = args.unwrap_or(Value::Null);
  // Its tools' view answers what it was asked to run, and nothing else.
  if label.starts_with("xt-") {
    if what != "result" { return Err("not a card".into()); }
    let mut runs = RUNS.lock().unwrap();
    let runs = runs.get_or_insert_with(HashMap::new);
    let key = if args["ready"] == true { format!("{}:ready", ext.id) } else { format!("{}:{}", ext.id, args["id"].as_u64().unwrap_or(0)) };
    if let Some(say) = runs.remove(&key) { let _ = say.send(if args["ready"] == true || args["ok"] == true { Ok(args["value"].clone()) } else { Err(args["error"].as_str().unwrap_or("it failed").to_string()) }); }
    return Ok(Value::Null);
  }
  // What went wrong in its page, or that it's shown (WATCH, run before its own scripts).
  if what == "report" { report(&label, &args); return Ok(Value::Null); }
  let card = crate::manager::card_of(&label).ok_or("this card isn’t in a tab")?;
  let kind = ext.manifest["data"]["kind"].as_str().unwrap_or("");
  let ending = ext.manifest["data"]["ext"].as_str().unwrap_or(kind);
  if card.kind != kind { return Err("not this extension’s card".into()); }
  let draft = card.doc.clone().ok_or("this card shows nothing yet")?;
  let library = crate::library::for_tab(crate::library::all(app.clone())?, Some(card.tab.as_str()));
  let document = card_document(&library, &label).ok_or("its document is no longer kept")?;
  match what.as_str() {
    // Its draft, or another of its document's (to compare with), as the extension's data.
    "data" => {
      let id = args["id"].as_str().unwrap_or(&draft).to_string();
      if !files(&document).contains(&id) { return Err("that isn’t one of this card’s drafts".into()); }
      let text = fs::read_to_string(crate::doc_file(&app, &id, ending)?).map_err(|_| "it’s no longer kept on this Mac")?;
      serde_json::from_str::<Value>(&text).map_err(|e| format!("it can’t be read: {e}"))
    }
    // The library as the row along the bottom needs it: this document only.
    "library" => Ok(json!({ "documents": [document] })),
    // A preview accepted or discarded, from the row.
    "library_change" => {
      let change = &args["what"];
      if !matches!(change["do"].as_str(), Some("draft-accept" | "draft-discard")) || change["id"] != document["id"] { return Err("not this card’s to change".into()); }
      crate::library::library_change(app.clone(), change.clone())?;
      // (An extension made here, accepted, is installed as it is: maker.rs.)
      if ext.id == crate::maker::ID && change["do"] == "draft-accept" { crate::maker::install_doc(&app, &draft).map_err(|e| format!("It’s accepted, but not installed: {e}"))?; }
      Ok(Value::Null)
    }
    // The maker's own, answered only for its card (maker.rs): a draft of this card's tried, its folder
    // shown in the Finder, or what's changed there made a draft.
    "maker_try" | "maker_finder" | "maker_sync" => {
      let own = ext.id == crate::maker::ID && kept(&app).iter().any(|k| k["id"] == crate::maker::ID && k["from"] == crate::maker::APP);
      if !own { return Err("not this extension’s to ask".into()); }
      let id = args["id"].as_str().unwrap_or(&draft).to_string();
      if !files(&document).contains(&id) { return Err("that isn’t one of this card’s drafts".into()); }
      match what.as_str() {
        "maker_try" => crate::maker::try_out(&app, &id),
        "maker_finder" => crate::maker::finder(&app, &id).map(|_| Value::Null),
        _ => crate::maker::sync(&app, &id).map(Value::Bool),
      }
    }
    // What its head and row show, as a document card's page says it (pdf-state).
    "state" => {
      use tauri::Emitter;
      let mut s = if args.is_object() { args.clone() } else { json!({}) };
      s["view"] = label.clone().into();
      let _ = app.emit_to("main", "pdf-state", s);
      Ok(Value::Null)
    }
    // Where it was looked at, kept by the window's page with the documents', which they're sorted by.
    "place" => {
      use tauri::Emitter;
      let _ = app.emit_to("main", "extension-place", json!({ "doc": draft, "place": args["place"] }));
      Ok(Value::Null)
    }
    // An answer to what the app asked it, for the tab's threads (reading.rs).
    "answer" => { crate::reading::answer(&label, args["id"].as_u64().unwrap_or(0), args["said"].clone()); Ok(Value::Null) }
    _ => Err(format!("no such call: {what}")),
  }
}

// --- Tried, as it's made ----------------------------------------------------------------------------

/// Run in every extension's card before its own scripts (main.rs's view_open): what goes wrong in it
/// (a script's error, a file that doesn't load, something its policy blocks, an error it logs) told
/// to the app, and once it's loaded, that it has, and whether it shows anything. For one being made,
/// so its AI hears what happened when its card was tried (the user's choice, 2026-12-31: a card that
/// reloads as it's made). Its own scripts may not run at all, so not card.js's.
pub const WATCH: &str = r#"(() => {
  if (!location.protocol.startsWith('openp41ge-x')) return;
  const tell = (args) => { try { window.__TAURI_INTERNALS__.invoke('extension_call', { what: 'report', args }); } catch {} };
  const where = (f, l) => (f ? ` (${String(f).split('/').pop()}${l ? `:${l}` : ''})` : '');
  addEventListener('error', (e) => {
    const t = e.target;
    if (t && t !== window && (t.src || t.href)) tell({ error: `${t.src || t.href} didn’t load` });
    else tell({ error: `${e.message || 'An error'}${where(e.filename, e.lineno)}` });
  }, true);
  addEventListener('unhandledrejection', (e) => tell({ error: `Not caught: ${e.reason?.message ?? e.reason}` }));
  addEventListener('securitypolicyviolation', (e) => tell({ error: `Blocked by its policy (${e.effectiveDirective}): ${e.blockedURI || 'inline'}${where(e.sourceFile, e.lineNumber)}` }));
  const logged = console.error;
  console.error = (...said) => { tell({ error: said.map((x) => x?.stack ?? String(x)).join(' ') }); logged.apply(console, said); };
  addEventListener('load', () => setTimeout(() => {
    const b = document.body;
    const shows = !!b && (b.innerText.trim() !== '' || !!b.querySelector('canvas, svg, img, video'));
    tell({ ready: true, shows, size: [innerWidth, innerHeight] });
  }, 600));
})();"#;

/// What each of its cards has told since it last loaded, by its view's label.
#[derive(Default, Clone)]
pub struct Tried { pub ready: bool, pub shows: bool, pub errors: Vec<String> }
static TRIED: Mutex<Option<HashMap<String, Tried>>> = Mutex::new(None);
fn report(label: &str, args: &Value) {
  let mut all = TRIED.lock().unwrap();
  let t = all.get_or_insert_with(HashMap::new).entry(label.into()).or_default();
  if let Some(e) = args["error"].as_str() { if t.errors.len() < 30 && !t.errors.iter().any(|x| x == e) { t.errors.push(e.chars().take(1000).collect()); } }
  if args["ready"] == true { t.ready = true; t.shows = args["shows"] == true; }
}
/// The views showing an extension's cards.
fn views_of(id: &str) -> Vec<String> { VIEWS.lock().unwrap().as_ref().map(|v| v.iter().filter(|(l, x)| l.starts_with("x-") && *x == id).map(|(l, _)| l.clone()).collect()).unwrap_or_default() }
/// One being made changed: read again, and its cards loaded again, what they told forgotten.
pub fn rebuilt(app: &AppHandle, id: &str) {
  use tauri::Manager;
  let kind = by_id(id).and_then(|e| e.manifest["data"]["kind"].as_str().map(String::from)).unwrap_or_default();
  changed(app, &kind);
  for label in views_of(id) {
    if let Some(t) = TRIED.lock().unwrap().as_mut() { t.remove(&label); }
    if let Some(v) = app.get_webview(&label) { let _ = v.eval("location.reload()"); }
  }
}
/// How its cards went, waited for a while (`wait`): how many there are, and what each told.
pub fn tried(id: &str, wait: std::time::Duration) -> Vec<Tried> {
  let until = std::time::Instant::now() + wait;
  loop {
    let labels = views_of(id);
    let all: Vec<Tried> = labels.iter().map(|l| TRIED.lock().unwrap().as_ref().and_then(|t| t.get(l).cloned()).unwrap_or_default()).collect();
    if (!all.is_empty() && all.iter().all(|t| t.ready)) || std::time::Instant::now() >= until { return all; }
    std::thread::sleep(std::time::Duration::from_millis(150));
  }
}

// --- Its tools --------------------------------------------------------------------------------------

/// What's waiting for an answer from a tools view: `<id>:<n>` a run, `<id>:ready` its page.
static RUNS: Mutex<Option<HashMap<String, std::sync::mpsc::Sender<Result<Value, String>>>>> = Mutex::new(None);
/// A tools view's label: `xt-` and the extension's id, its dots as dashes (labels have no dots).
fn tools_label(id: &str) -> String { format!("xt-{}", id.replace('.', "_")) }
fn waiting(key: String) -> std::sync::mpsc::Receiver<Result<Value, String>> {
  let (say, heard) = std::sync::mpsc::channel();
  RUNS.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, say);
  heard
}
/// Runs one of an extension's tools (a function of its tools.js), with what it's given: its answer,
/// or why it couldn't. Its view is made the first time, never shown. Not from the main thread.
pub fn run(app: &AppHandle, id: &str, name: &str, input: Vec<Value>) -> Result<Value, String> {
  // (Once more if its view was closed for being idle as it was asked.)
  match run_once(app, id, name, input.clone()) { Err(e) if e == GONE => run_once(app, id, name, input), said => said }
}
const GONE: &str = "its tools aren’t running";
/// When each tools view last ran something, by its label: closed after a while of nothing.
static USED: Mutex<Option<HashMap<String, std::time::Instant>>> = Mutex::new(None);
const IDLE: std::time::Duration = std::time::Duration::from_secs(300);
/// Closes the tools views idle a while, every minute.
fn reap(app: AppHandle) {
  use tauri::Manager;
  std::thread::spawn(move || loop {
    std::thread::sleep(std::time::Duration::from_secs(60));
    let idle: Vec<String> = USED.lock().unwrap().as_mut().map(|u| { let gone: Vec<String> = u.iter().filter(|(_, at)| at.elapsed() > IDLE).map(|(l, _)| l.clone()).collect(); for l in &gone { u.remove(l); } gone }).unwrap_or_default();
    for label in idle { closed(&label); if let Some(v) = app.get_webview(&label) { let _ = v.close(); } }
  });
}
fn run_once(app: &AppHandle, id: &str, name: &str, input: Vec<Value>) -> Result<Value, String> {
  use tauri::Manager;
  let ext = by_id(id).ok_or_else(|| format!("the {id} extension isn’t installed"))?;
  let label = tools_label(&ext.id);
  if app.get_webview(&label).is_none() {
    let ready = waiting(format!("{}:ready", ext.id));
    let url = format!("{SCHEME}://{}/_app/1/tools.html", ext.id);
    opened(&label, &url);
    let window = app.get_window("main").ok_or("no window")?;
    let (own, start) = (label.clone(), tauri::Url::parse(&url).map_err(|e| e.to_string())?);
    let builder = tauri::webview::WebviewBuilder::new(&label, tauri::WebviewUrl::External(start.clone()))
      .on_navigation(move |to| { let _ = &own; *to == start });
    let view = window.add_child(builder, tauri::LogicalPosition::new(-20000.0, -20000.0), tauri::LogicalSize::new(10.0, 10.0)).map_err(|e| e.to_string())?;
    let _ = view.hide();
    if let Err(e) = ready.recv_timeout(std::time::Duration::from_secs(20)).map_err(|_| "its tools didn’t start".to_string()).and_then(|r| r) {
      closed(&label);
      let _ = view.close();
      return Err(e);
    }
  }
  static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
  let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
  let answer = waiting(format!("{}:{n}", ext.id));
  USED.lock().unwrap().get_or_insert_with(HashMap::new).insert(label.clone(), std::time::Instant::now());
  if !tell(app, &label, "run", json!({ "id": n, "name": name, "input": input })) { if let Some(r) = RUNS.lock().unwrap().as_mut() { r.remove(&format!("{}:{n}", ext.id)); } return Err(GONE.into()); }
  let said = answer.recv_timeout(std::time::Duration::from_secs(20)).map_err(|_| format!("its {name} didn’t answer"));
  if let Some(r) = RUNS.lock().unwrap().as_mut() { r.remove(&format!("{}:{n}", ext.id)); }
  said?
}
/// A kind's extension's tool, by the kind of document (`diagram`).
pub fn run_for(app: &AppHandle, kind: &str, name: &str, input: Vec<Value>) -> Result<Value, String> {
  let ext = for_kind(kind).ok_or_else(|| format!("no extension shows {kind} cards"))?;
  run(app, &ext.id, name, input)
}
/// The ending of a kind's files, its extension's (`data.ext`).
pub fn ending(kind: &str) -> Option<String> { for_kind(kind).and_then(|e| e.manifest["data"]["ext"].as_str().map(String::from)) }
/// Every kind of card installed extensions show (their manifests' `data.kind`).
pub fn kinds() -> Vec<String> { installed().iter().filter_map(|e| e.manifest["data"]["kind"].as_str().map(String::from)).collect() }
/// Those a card can be made of: not the maker's, whose are the Extensions tab's (maker.rs).
/// Not those being made in a tab, which are only that tab's (`tab_kinds`).
pub fn card_kinds() -> Vec<String> { installed().iter().filter(|e| e.id != crate::maker::ID && e.tab.is_none()).filter_map(|e| e.manifest["data"]["kind"].as_str().map(String::from)).collect() }
/// The tab a kind of card is being made in, if it is.

/// Whether a kind of card is an extension's.
pub fn is_kind(kind: &str) -> bool { for_kind(kind).is_some() }
/// The kind an extension's empty card (its list) is made to hold: `<kind>s`, its list.
pub fn kind_of_list(list: &str) -> Option<String> { list.strip_suffix('s').filter(|k| is_kind(k)).map(String::from) }
/// The files every extension's drafts are kept as.
pub fn endings() -> Vec<String> { installed().iter().filter_map(|e| e.manifest["data"]["ext"].as_str().map(String::from)).collect() }
/// The letter an extension's cards are called by in a thread (D1, D2…), its manifest's.
pub fn letter(kind: &str) -> String { for_kind(kind).and_then(|e| e.manifest["data"]["letter"].as_str().map(String::from)).unwrap_or_else(|| "X".into()) }
/// An extension's own word for one of its cards ("diagram"), or its kind.
pub fn called(kind: &str) -> String { for_kind(kind).and_then(|e| e.manifest["data"]["called"].as_str().map(String::from)).unwrap_or_else(|| kind.to_string()) }
/// What an extension's `about` says, asked once.
pub fn about(app: &AppHandle, kind: &str) -> Value {
  if let Some(v) = ABOUT.lock().unwrap().as_ref().and_then(|k| k.get(kind)) { return v.clone(); }
  let v = run_for(app, kind, "about", vec![]).unwrap_or(Value::Null);
  if !v.is_null() { ABOUT.lock().unwrap().get_or_insert_with(HashMap::new).insert(kind.into(), v.clone()); }
  v
}

/// One of an extension's AI tools, as its manifest declares it: what it does (`read` a card,
/// `change` one, writing its next draft, or `make` a new one), the function of its tools.js that
/// does it, and the kind of document its cards show.
#[derive(Clone)]
pub struct Tool { pub name: String, pub does: String, pub run: String, pub kind: String, pub called: String, pub manifest: Value }
fn tools_of(e: &Ext) -> Vec<Tool> {
  let kind = e.manifest["data"]["kind"].as_str().unwrap_or("").to_string();
  let called = e.manifest["data"]["called"].as_str().unwrap_or(&kind).to_string();
  e.manifest["tools"].as_array().into_iter().flatten().filter_map(|t| {
    let (name, does, run) = (t["name"].as_str()?, t["does"].as_str()?, t["run"].as_str()?);
    (matches!(does, "read" | "change" | "make") && name.chars().all(|c| c.is_ascii_lowercase() || c == '_')).then(|| Tool { name: name.into(), does: does.into(), run: run.into(), kind: kind.clone(), called: called.clone(), manifest: t.clone() })
  }).collect()
}
/// The extension's tool the AI called by that name, if it's one.
pub fn tool_of(name: &str) -> Option<Tool> { installed().iter().flat_map(tools_of).find(|t| t.name == name) }
/// A kind's tool that does that (`read`, `change` or `make`), if its extension has one.
pub fn tool_doing(kind: &str, does: &str) -> Option<Tool> { for_kind(kind).and_then(|e| tools_of(&e).into_iter().find(|t| t.does == does)) }
/// The kinds of card each extension's tools can make, by the tool's name: for the tab's type.
pub fn maker(name: &str) -> Option<String> { tool_of(name).filter(|t| t.does == "make").map(|t| t.kind) }
/// Every extension's tools, as the AI's told them: those reading and changing a kind only if the
/// tab has its cards (`has`), those making one unless it's `deciding` a suggestion. The app adds
/// what every tool of what it does needs: the card (`card`, its id as the tab names it), a summary
/// of a change (`summary`), a name and where it's kept (`kept`) for what's made.
/// (One being made in a tab, only in that tab's, `tab`; all of them for an agent told every tool.)
pub fn tool_list(has: &dyn Fn(&str) -> bool, deciding: bool, kept: &str, summary: &Value, tab: &str, every: bool) -> Vec<Value> {
  let mut all = Vec::new();
  for e in installed() {
    if !every && e.tab.as_deref().is_some_and(|t| t != tab) { continue; }
    let letter = e.manifest["data"]["letter"].as_str().unwrap_or("X").to_string();
    for t in tools_of(&e) {
      if t.does == "make" && deciding { continue; }
      if t.does != "make" && (!has(&t.kind) || (deciding && t.does == "change")) { continue; }
      let mut properties = serde_json::Map::new();
      let mut required: Vec<String> = Vec::new();
      if t.does != "make" { properties.insert("card".into(), json!({ "type": "string", "description": format!("The {}'s id, such as {letter}1", t.called) })); required.push("card".into()); }
      if t.does == "make" { properties.insert("name".into(), json!({ "type": "string", "description": "What it's called, in a few words" })); required.push("name".into()); }
      for (k, v) in t.manifest["input"].as_object().into_iter().flatten() {
        if matches!(k.as_str(), "card" | "name" | "summary" | "into") { continue; }
        properties.insert(k.clone(), v.clone());
        required.push(k.clone());
      }
      if t.does == "change" { properties.insert("summary".into(), summary.clone()); required.push("summary".into()); }
      let mut description = t.manifest["description"].as_str().unwrap_or("").to_string();
      // (What's made is kept where the tab keeps it: said by the app, before what the extension says
      // of its kinds.)
      if t.does == "make" { description = format!("{} What it makes is kept {kept}.", description.trim_end()).trim_start().to_string(); }
      if let Some(field) = t.manifest["about"].as_str() { if let Some(more) = about_known(&t.kind)[field].as_str() { description = format!("{}\n{more}", description.trim_end()); } }
      all.push(json!({ "name": t.name, "description": description.trim_end(), "inputSchema": { "type": "object", "additionalProperties": false, "required": required, "properties": properties } }));
    }
  }
  all
}

/// What an extension's `about` said, if it's been asked (`about`).
pub fn about_known(kind: &str) -> Value { ABOUT.lock().unwrap().as_ref().and_then(|k| k.get(kind).cloned()).unwrap_or(Value::Null) }
static ABOUT: Mutex<Option<HashMap<String, Value>>> = Mutex::new(None);

/// The address a view of an extension's may go to: its own pages only.
/// Whether the view's the maker's card, and the address a draft tried in it (maker.rs's `try_out`).
pub fn may_frame(label: &str, url: &str) -> bool {
  let maker = VIEWS.lock().unwrap().as_ref().and_then(|v| v.get(label).cloned()).is_some_and(|id| id == crate::maker::ID);
  maker && tauri::Url::parse(url).ok().is_some_and(|u| u.scheme() == SCHEME && u.host_str().is_some_and(|h| h.starts_with("p-try-") && PREVIEWS.lock().unwrap().as_ref().is_some_and(|p| p.contains_key(h))))
}
pub fn may_go(label: &str, url: &str) -> bool {
  VIEWS.lock().unwrap().as_ref().and_then(|v| v.get(label).cloned()).is_some_and(|id| of_url(url).as_deref() == Some(id.as_str()))
}

#[cfg(test)]
mod tests {
  use serde_json::Value;
  /// Every rule, as the storefront's package checks it too (openp41ge/storefront's
  /// packages/create-storefront, the app's copy in extensions/): both must agree with each example.
  #[test]
  fn the_rules_as_the_storefront_package_has_them() {
    let all: Value = serde_json::from_str(include_str!("../extensions/packages/create-storefront/test/cases.json")).unwrap();
    for c in all["cases"].as_array().unwrap() {
      let mut m = all["base"].clone();
      for (k, v) in c["change"].as_object().unwrap() { m[k] = v.clone(); }
      let said = super::checked(&m);
      match c["refused"].as_str() {
        None => assert!(said.is_ok(), "{}: {:?}", c["change"], said),
        Some(part) => assert!(said.as_ref().err().is_some_and(|e| e.contains(part)), "{}: {:?}", c["change"], said),
      }
    }
  }
}
