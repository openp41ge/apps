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
include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

/// An extension installed: its manifest, and its folder.
#[derive(Clone)]
pub struct Ext { pub id: String, pub manifest: Value, pub dir: PathBuf }
static INSTALLED: Mutex<Vec<Ext>> = Mutex::new(Vec::new());
/// Each extension page's channel, by its view's label.
static CHANNELS: Mutex<Option<HashMap<String, Channel<Value>>>> = Mutex::new(None);
/// Which extension each view's page is, by its label: set as the app opens it.
static VIEWS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn root(app: &AppHandle) -> Option<PathBuf> { crate::store_dir(app).map(|d| d.join("extensions")) }
/// An id or a version as a folder's name: letters, digits, dots, dashes and underscores.
fn plain(s: &str) -> bool { !s.is_empty() && s.len() <= 80 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) }

/// Installs those this repository holds, if they aren't already at their version, and reads every
/// one installed.
pub fn ready(app: &AppHandle) {
  let Some(root) = root(app) else { return };
  let mut folders: HashMap<&str, Vec<(&str, &[u8])>> = HashMap::new();
  for (path, bytes) in BUNDLED { if let Some((top, rest)) = path.split_once('/') { folders.entry(top).or_default().push((rest, bytes)); } }
  let mut kept: Vec<Value> = fs::read_to_string(root.join("extensions.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["installed"].as_array().cloned()).unwrap_or_default();
  for files in folders.values() {
    let Some(manifest) = files.iter().find(|(p, _)| *p == "extension.json").and_then(|(_, b)| serde_json::from_slice::<Value>(b).ok()) else { continue };
    let (Some(id), Some(version)) = (manifest["id"].as_str().filter(|s| plain(s)), manifest["version"].as_str().filter(|s| plain(s))) else { continue };
    let dir = root.join(id).join(version);
    // (In a development build, always as the repository has it: it's what's being worked on.)
    if !dir.exists() || cfg!(debug_assertions) {
      let made = root.join(id).join(format!(".{version}-new"));
      let _ = fs::remove_dir_all(&made);
      let ok = files.iter().all(|(p, b)| {
        let to = made.join(p);
        to.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) && fs::write(&to, b).is_ok()
      });
      if !ok { eprintln!("extension {id} not installed"); let _ = fs::remove_dir_all(&made); continue; }
      let _ = fs::remove_dir_all(&dir);
      if fs::rename(&made, &dir).is_err() { continue; }
    }
    kept.retain(|k| k["id"] != id);
    kept.push(json!({ "id": id, "version": version, "from": "openp41ge" }));
  }
  let _ = fs::create_dir_all(&root);
  let _ = fs::write(root.join("extensions.json"), serde_json::to_string_pretty(&json!({ "installed": kept })).unwrap_or_default());
  let mut all = Vec::new();
  for k in &kept {
    let (Some(id), Some(version)) = (k["id"].as_str().filter(|s| plain(s)), k["version"].as_str().filter(|s| plain(s))) else { continue };
    let dir = root.join(id).join(version);
    if let Some(manifest) = fs::read_to_string(dir.join("extension.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|m| m["id"] == id) {
      all.push(Ext { id: id.into(), manifest, dir });
    }
  }
  *INSTALLED.lock().unwrap() = all;
  reap(app.clone());
  // What changes in the library, told to each extension page about its own document only.
  let heard = app.clone();
  app.listen_any("library-changed", move |event| {
    let Ok(said) = serde_json::from_str::<Value>(event.payload()) else { return };
    let labels: Vec<String> = CHANNELS.lock().unwrap().as_ref().map(|c| c.keys().cloned().collect()).unwrap_or_default();
    for label in labels {
      if let Some(document) = card_document(&said["library"], &label) { tell(&heard, &label, "library-changed", json!({ "library": { "documents": [document] }, "moved": said["moved"] })); }
    }
  });
}

pub fn installed() -> Vec<Ext> { INSTALLED.lock().unwrap().clone() }
fn by_id(id: &str) -> Option<Ext> { INSTALLED.lock().unwrap().iter().find(|e| e.id == id).cloned() }
/// The extension whose cards show documents of a kind (`data.kind` in its manifest).
pub fn for_kind(kind: &str) -> Option<Ext> { INSTALLED.lock().unwrap().iter().find(|e| e.manifest["data"]["kind"] == kind).cloned() }
/// What the window's page needs of each: its id, the kind of document its cards show, its name and
/// its card's page.
#[tauri::command]
pub fn extensions() -> Vec<Value> {
  installed().iter().map(|e| json!({ "id": e.id, "kind": e.manifest["data"]["kind"], "name": e.manifest["name"], "page": format!("{SCHEME}://{}/{}", e.id, e.manifest["card"].as_str().unwrap_or("card.html")) })).collect()
}

/// The storefront a tab of its own shows (the user's choice, 2026-12-29: "a new 'openp41ge store'
/// tab", its name "defined by the config file in the repo we reference when connecting it"): the
/// catalogue at its repository's root, storefront.json. The openp41ge storefront, the only one yet,
/// is extensions/ until openp41ge/storefront is made (step 3), and its extensions those installed
/// from there.
pub fn storefront_of() -> Value {
  let kept: Value = BUNDLED.iter().find(|(p, _)| *p == "storefront.json").and_then(|(_, b)| serde_json::from_slice(b).ok()).unwrap_or(json!({}));
  let text = |v: &Value, most: usize| v.as_str().map(|s| s.chars().take(most).collect::<String>()).filter(|s| !s.trim().is_empty());
  json!({
    "id": "openp41ge",
    "name": text(&kept["name"], 40).unwrap_or_else(|| "Store".into()),
    "publisher": text(&kept["publisher"], 80), "summary": text(&kept["summary"], 200), "home": text(&kept["home"], 200),
    "extensions": installed().iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
  })
}
#[tauri::command]
pub fn storefront() -> Value { storefront_of() }

/// What its store page shows (plans/2026-12-29-extension-format.md): its name, version, icon and
/// what it asks for, read from its manifest, never from what it says of itself; and from its
/// store.json, its summary, who publishes it, its tags, its about (Markdown) and its banner's page.
#[tauri::command]
pub fn extension_store(id: String) -> Result<Value, String> {
  let e = by_id(&id).ok_or("it isn’t installed")?;
  let store: Value = fs::read_to_string(e.dir.join("store.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
  let file = |name: &Value| name.as_str().filter(|n| plain(n) && !n.contains('/')).map(|n| e.dir.join(n));
  let about = file(&store["about"]).and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default();
  let banner = store["showcase"]["page"].as_str().filter(|p| *p == "store.html" && e.dir.join(p).exists()).map(|p| format!("{SCHEME}://{}/{p}", e.id));
  let text = |v: &Value, most: usize| v.as_str().map(|s| s.chars().take(most).collect::<String>()).unwrap_or_default();
  Ok(json!({
    "id": e.id, "name": text(&e.manifest["name"], 60), "version": text(&e.manifest["version"], 40), "kind": e.manifest["data"]["kind"],
    "icon": e.manifest["icon"].as_str().filter(|n| plain(n)).map(|n| format!("{SCHEME}://{}/{n}", e.id)),
    "asks": e.manifest["asks"].as_array().cloned().unwrap_or_default(),
    "summary": text(&store["summary"], 200), "publisher": text(&store["publisher"], 80),
    "tags": store["tags"].as_array().map(|t| t.iter().filter_map(|x| x.as_str()).take(8).map(String::from).collect::<Vec<_>>()).unwrap_or_default(),
    "about": about.chars().take(20000).collect::<String>(), "banner": banner,
    "from": "openp41ge",
  }))
}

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
}
/// Something told to an extension's page, on its channel: `what`, and what it is.
pub fn tell(_app: &AppHandle, label: &str, what: &str, payload: Value) -> bool {
  CHANNELS.lock().unwrap().as_ref().and_then(|c| c.get(label)).is_some_and(|c| c.send(json!({ "what": what, "payload": payload })).is_ok())
}

// --- Served ------------------------------------------------------------------------------------------

/// The app's side, served under every extension's own address at /_app/1/ (so it's the same origin
/// as the page: no cross-origin modules): only these of ui/.
const APP_FILES: &[(&str, &str)] = &[("card.js", "extension-card.js"), ("doc-bar.js", "doc-bar.js"), ("doc-bar.css", "doc-bar.css"), ("suggest-icons.js", "suggest-icons.js"), ("zoom.js", "zoom.js"), ("ask.js", "ask.js"), ("ask.css", "ask.css"), ("buttons.css", "buttons.css"), ("scrollbars.css", "scrollbars.css"), ("word-diff.js", "word-diff.js"), ("tools.html", "extension-tools.html"), ("tools-run.js", "extension-tools.js")];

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
fn policy(id: &str, path: &str) -> String {
  let store = path == "store.html";
  let connect = if store { "'none'" } else { "ipc: http://ipc.localhost" };
  // (Sandboxed, its origin is opaque, which 'self' never matches: its own address, named.)
  let own = if store { format!("{SCHEME}://{id}") } else { "'self'".into() };
  format!("default-src 'none'; script-src {own}; style-src {own}; img-src {own} data: blob:; font-src {own}; media-src {own}; connect-src {connect}; base-uri 'none'; form-action 'none'; frame-src 'none'; object-src 'none'{}", if store { "; sandbox allow-scripts" } else { "" })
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
  let Some(ext) = by_id(id) else { return answer(404, "text/plain", None, b"no such extension".to_vec()) };
  if let Some(name) = path.strip_prefix("_app/1/") {
    let Some((_, file)) = APP_FILES.iter().find(|(n, _)| *n == name) else { return answer(404, "text/plain", None, vec![]) };
    return match app.asset_resolver().get(file.to_string()) { Some(a) => answer(200, mime(name), Some(policy(&ext.id, name)), a.bytes), None => answer(404, "text/plain", None, vec![]) };
  }
  // (Nothing outside its folder: no `..`, nothing hidden.)
  if path.is_empty() || path.split('/').any(|p| p.is_empty() || p.starts_with('.')) { return answer(404, "text/plain", None, vec![]) }
  let file = ext.dir.join(path);
  let inside = file.canonicalize().ok().zip(ext.dir.canonicalize().ok()).is_some_and(|(f, d)| f.starts_with(d));
  if !inside { return answer(404, "text/plain", None, vec![]) }
  match fs::read(&file) { Ok(bytes) => answer(200, mime(path), Some(policy(&ext.id, path)), bytes), Err(_) => answer(404, "text/plain", None, vec![]) }
}

// --- Its one door ---------------------------------------------------------------------------------

/// The document a card's view shows, in a library: the one with its draft.
fn card_document(library: &Value, label: &str) -> Option<Value> {
  let draft = crate::manager::card_of(label)?.doc?;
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
      crate::library::library_change(app.clone(), change.clone()).map(|_| Value::Null)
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
pub fn tool_list(has: &dyn Fn(&str) -> bool, deciding: bool, kept: &str, summary: &Value) -> Vec<Value> {
  let mut all = Vec::new();
  for e in installed() {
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
pub fn may_go(label: &str, url: &str) -> bool {
  VIEWS.lock().unwrap().as_ref().and_then(|v| v.get(label).cloned()).is_some_and(|id| of_url(url).as_deref() == Some(id.as_str()))
}
