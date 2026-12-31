// An agent outside the app, such as a Claude Code session, working in it (the user's choice,
// 2026-12-29): a server of the Model Context Protocol, which the agent starts as `openp41ge mcp`.
// That copy of the program is only a relay: it connects to the app running (starting it if it isn't)
// over a socket in the app's own data folder, which only the user's account can open, and passes
// messages each way. Nothing listens on the network.
//
// What it can do (the user's choices, that day): the window and what's in it, in whatever tab it
// names, the one in front if it names none: list the tabs and their cards, open, bring forward and
// close cards, see one; and read the tab's documents, tables, diagrams and code, make new ones, and
// write a document's next draft, a preview the user accepts or discards, with the tools the app's own
// AI has (reading.rs). Not threads: it doesn't post in them, so it never runs the user's AI. The user
// allows each session a tab at a time, the first time it works in one, and it sees nothing of the
// others, nor of documents not open in a tab it's allowed in (the user's choice, that day).
use crate::reading::{Desk, Who};
use crate::threads::Part;
use serde_json::{json, Value};
use std::{
  collections::{HashMap, HashSet},
  io::{BufRead, BufReader, Read, Write},
  os::unix::net::{UnixListener, UnixStream},
  path::PathBuf,
  sync::{atomic::{AtomicU64, Ordering}, mpsc::{channel, Sender}, Mutex},
  time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, Webview};

/// The socket, in the app's data folder (a development build's apart, as the rest of its data).
fn socket_in(store: &std::path::Path) -> PathBuf { store.join("agent.sock") }
/// The data folder, as the relay finds it without the app: as Tauri's app_data_dir is on a Mac.
fn store_dir() -> Option<PathBuf> {
  let dir = PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/net.tw050x.openp41ge");
  Some(if cfg!(debug_assertions) { dir.join("Development") } else { dir })
}

// --- The relay: `openp41ge mcp` ------------------------------------------------------------------

/// Passes the agent's messages to the app and its answers back, until either end closes. The app's
/// started if it isn't running.
pub fn relay() {
  let Some(path) = store_dir().map(|d| socket_in(&d)) else { eprintln!("openp41ge: no home folder"); std::process::exit(1) };
  let stream = UnixStream::connect(&path).or_else(|_| {
    start_app();
    let mut tries = 0;
    loop {
      std::thread::sleep(Duration::from_millis(250));
      tries += 1;
      match UnixStream::connect(&path) { Ok(s) => break Ok(s), Err(e) if tries > 120 => break Err(e), Err(_) => {} }
    }
  });
  let Ok(stream) = stream else { eprintln!("openp41ge: couldn't reach the app"); std::process::exit(1) };
  let mut to_app = stream.try_clone().expect("the socket, twice");
  std::thread::spawn(move || {
    let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_app);
    let _ = to_app.shutdown(std::net::Shutdown::Write);
  });
  let mut from_app = stream;
  let mut out = std::io::stdout().lock();
  let mut buf = [0u8; 65536];
  loop {
    match from_app.read(&mut buf) { Ok(0) | Err(_) => break, Ok(n) => { if out.write_all(&buf[..n]).and_then(|_| out.flush()).is_err() { break; } } }
  }
}
/// The app opened as the user would open it: its bundle, or a development build's program, apart
/// from this one.
fn start_app() {
  let Ok(me) = std::env::current_exe() else { return };
  let bundle = me.ancestors().nth(3).filter(|b| b.extension().is_some_and(|e| e == "app"));
  let started = match bundle {
    Some(b) => std::process::Command::new("/usr/bin/open").arg("-g").arg(b).status().map(|_| ()),
    None => std::process::Command::new(&me).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(|_| ()),
  };
  if started.is_err() { eprintln!("openp41ge: couldn't start the app"); }
}

// --- In the app: the socket, and each session ----------------------------------------------------

/// Listens for agents, each connection a session of its own.
pub fn listen(app: &AppHandle) {
  let Some(store) = crate::store_dir(app) else { return };
  let path = socket_in(&store);
  let _ = std::fs::create_dir_all(&store);
  // (One left by a copy that didn't quit cleanly.)
  if UnixStream::connect(&path).is_err() { let _ = std::fs::remove_file(&path); }
  let listener = match UnixListener::bind(&path) { Ok(l) => l, Err(e) => { eprintln!("agent: can't listen at {}: {e}", path.display()); return } };
  use std::os::unix::fs::PermissionsExt;
  let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
  let app = app.clone();
  std::thread::spawn(move || {
    for stream in listener.incoming().flatten() {
      // (Only this account's: the socket's folder is the user's own, and this checks who's at the other end.)
      if !same_user(&stream) { continue; }
      let app = app.clone();
      std::thread::spawn(move || serve(&app, stream));
    }
  });
}
fn same_user(stream: &UnixStream) -> bool {
  use std::os::fd::AsRawFd;
  let (mut uid, mut gid) = (0, 0);
  unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) == 0 && uid == libc::getuid() }
}

/// A session: who it says it is, the tabs the user's allowed it in (by their keys) and those they
/// haven't, whether it may open tabs of its own, and what it's been told of each tab, the ids it
/// reads and changes documents by.
/// (`working`, the tab it's working in, whose tools it's offered, and `listed`, the names it was last
/// given, so it's told when they change.)
struct Session { number: u64, client: String, allowed: HashSet<String>, refused: HashSet<String>, may_open: Option<bool>, desks: HashMap<String, Desk>, working: Option<String>, listed: Vec<String> }

/// Each session's way out, so the app can tell it something unasked: that its tools have changed.
static OUTS: Mutex<Option<HashMap<u64, UnixStream>>> = Mutex::new(None);
/// Tells every agent connected that the tools have changed (an extension installed, updated or
/// removed: extension.rs), so it asks for them again, as MCP has it (tools.listChanged).
pub fn tools_changed() {
  let note = json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" });
  if let Some(outs) = OUTS.lock().unwrap().as_mut() { outs.retain(|_, out| send(out, note.clone()).is_ok()); }
}
fn serve(app: &AppHandle, stream: UnixStream) {
  static SESSIONS: AtomicU64 = AtomicU64::new(1);
  let mut session = Session { number: SESSIONS.fetch_add(1, Ordering::Relaxed), client: "An agent".into(), allowed: HashSet::new(), refused: HashSet::new(), may_open: None, desks: HashMap::new(), working: None, listed: Vec::new() };
  let Ok(out) = stream.try_clone() else { return };
  let number = session.number;
  OUTS.lock().unwrap().get_or_insert_with(HashMap::new).insert(number, out);
  // (Its answers go out the same way, one at a time with anything told it unasked.)
  let out = |m: Value| -> std::io::Result<()> { match OUTS.lock().unwrap().as_mut().and_then(|o| o.get_mut(&number)) { Some(o) => send(o, m), None => Err(std::io::ErrorKind::BrokenPipe.into()) } };
  for line in BufReader::new(stream).lines() {
    let Ok(line) = line else { break };
    if line.trim().is_empty() { continue; }
    let asked: Value = match serde_json::from_str(&line) { Ok(v) => v, Err(_) => { let _ = out(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "not JSON" } })); continue } };
    // (Notifications have no id, and get no answer.)
    if asked.get("id").is_none_or(Value::is_null) { continue; }
    let answer = handle(app, &mut session, &asked);
    if out(answer).is_err() { break; }
    // (Its tools changed, by working in another tab or that tab's cards changing: told, to ask again.)
    if asked["method"] == "tools/call" && !session.listed.is_empty() {
      let now: Vec<String> = tools(app, &session).iter().filter_map(|t| t["name"].as_str().map(String::from)).collect();
      if now != session.listed { session.listed = now; if out(json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" })).is_err() { break; } }
    }
  }
  if let Some(o) = OUTS.lock().unwrap().as_mut() { o.remove(&number); }
  // (Gone: anything it had the bar's page keeping for it goes too.)
  let _ = app.emit_to("main", "agent-gone", json!({ "session": session.number }));
}
fn send(out: &mut UnixStream, m: Value) -> std::io::Result<()> { writeln!(out, "{m}").and_then(|_| out.flush()) }

fn handle(app: &AppHandle, session: &mut Session, asked: &Value) -> Value {
  let id = &asked["id"];
  let done = match asked["method"].as_str() {
    Some("initialize") => {
      let c = &asked["params"]["clientInfo"];
      let name = c["title"].as_str().or(c["name"].as_str()).unwrap_or("").trim();
      session.client = match name { "" => "An agent".into(), "claude-code" => "Claude Code".into(), n => n.chars().take(60).collect() };
      json!({ "protocolVersion": asked["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": { "tools": { "listChanged": true } }, "serverInfo": { "name": "openp41ge", "version": app.package_info().version.to_string() },
        "instructions": "openp41ge is the user's app of tabs, each holding cards: web pages, PDFs, Markdown, tables, diagrams, code explained, and threads with their AI. These tools work in it as the user sees it, in a tab at a time, each one the user allows you in (they're asked the first time you use it), or one of your own from new_tab. A tool works in the tab it names (its key, from list_tabs), or the one in front. list_tabs lists only those you're allowed in. To work with a document that isn't in your tab, ask the user to open it there. Before reading or changing a tab's documents, call look_at_tab: it names them (P1, M1, T1, D1, C1…), and those ids are what the other tools take, until you look again. Changes to a document are drafts, waiting for the user to accept or discard in its card; what you make opens as a card in the tab." })
    }
    Some("ping") => json!({}),
    Some("tools/list") => { let all = tools(app, session); session.listed = all.iter().filter_map(|t| t["name"].as_str().map(String::from)).collect(); json!({ "tools": all }) }
    Some("tools/call") => {
      let name = asked["params"]["name"].as_str().unwrap_or("");
      let args = if asked["params"]["arguments"].is_object() { asked["params"]["arguments"].clone() } else { json!({}) };
      let done = call(app, session, name, &args);
      // (Done: its tabs' marks at rest again.)
      let _ = app.emit_to("main", "agent-tabs", json!({ "session": session.number, "client": session.client, "tabs": session.allowed, "working": null }));
      match done {
        Ok(parts) => json!({ "content": parts.iter().map(|p| match p { Part::Text(t) => json!({ "type": "text", "text": t }), Part::Picture(data) => json!({ "type": "image", "data": data, "mimeType": "image/jpeg" }) }).collect::<Vec<_>>() }),
        Err(why) => json!({ "isError": true, "content": [{ "type": "text", "text": why }] }),
      }
    }
    _ => return json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "no such method" } }),
  };
  json!({ "jsonrpc": "2.0", "id": id, "result": done })
}

/// Whether the user allows this session in a tab, asked in the app the first time it works in it
/// (the user's choice, 2026-12-29: a tab at a time, for as long as the session lasts). A no stays a no.
fn allowed_in(app: &AppHandle, session: &mut Session, tab: &str, name: &str) -> Result<(), String> {
  if session.allowed.contains(tab) { return Ok(()); }
  if !session.refused.contains(tab) {
    let ask = Ask::Tab(name.to_string());
    if ask_user(app, &session.client, ask) { session.allowed.insert(tab.into()); return Ok(()); }
    session.refused.insert(tab.into());
  }
  Err(format!("The user didn’t allow this session in the tab {}.", json!(name)))
}
enum Ask { Tab(String), Open }
fn ask_user(app: &AppHandle, who: &str, what: Ask) -> bool {
  let (say, heard) = channel();
  let who = who.to_string();
  let _ = app.run_on_main_thread(move || {
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication};
    use objc2_foundation::{MainThreadMarker, NSString};
    let Some(mtm) = MainThreadMarker::new() else { let _ = say.send(false); return };
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    let alert = NSAlert::new(mtm);
    let could = "see its cards and what's in them (documents, tables, diagrams, code, and web pages, signed in as you), open and close cards in it, and make new documents or write drafts for you to accept or discard";
    let (head, body) = match what {
      Ask::Tab(name) => (format!("{who} wants to work in the tab “{name}”"), format!("It could {could}. Not your other tabs or documents, and it can’t post in threads. Until it disconnects.")),
      Ask::Open => (format!("{who} wants to open tabs of its own"), format!("In a tab it opens, it could {could}. Not your other tabs or documents, and it can’t post in threads. Until it disconnects.")),
    };
    alert.setMessageText(&NSString::from_str(&head));
    alert.setInformativeText(&NSString::from_str(&body));
    alert.addButtonWithTitle(&NSString::from_str("Allow"));
    alert.addButtonWithTitle(&NSString::from_str("Don’t Allow"));
    let _ = say.send(alert.runModal() == NSAlertFirstButtonReturn);
  });
  heard.recv().unwrap_or(false)
}

// --- Its tools -------------------------------------------------------------------------------------

/// The app's own AI's, which aren't for an agent outside: a thread's own (its suggestion, its earlier
/// messages, a card under its reply), or asking the user on a card in it.
const NOT_OURS: [&str; 5] = ["change_suggestion", "suggest_changes", "offer_card", "earlier_messages", "open_repo"];
const WINDOW: [&str; 9] = ["list_tabs", "look_at_tab", "show_tab", "new_tab", "open_card", "show_card", "close_card", "see_card", "see_tab"];

/// The window's tools, and the tab's it's working in, only (the user's choice, 2026-12-29: "isolate
/// tools per tab from the agent's perspective… to avoid overloading the agent with tools"): those
/// for its cards, and the kinds of card it may have, extensions' too. Working in another tab, it's
/// told its tools have changed.
fn tools(app: &AppHandle, session: &Session) -> Vec<Value> {
  let tab = json!({ "type": "string", "description": "The tab's key, from list_tabs. Left out, the tab in front" });
  let card = json!({ "type": "string", "description": "The card's key, from list_tabs" });
  let tool = |name: &str, about: &str, keys: Value, required: &[&str]| json!({ "name": name, "description": about, "inputSchema": { "type": "object", "additionalProperties": false, "required": required, "properties": keys } });
  let mut all = vec![
    tool("list_tabs", "The tabs you're allowed in, and each one's cards (back to front), with their keys, kinds and names, and the name of the tab in front, which a tool naming no tab works in once the user allows it.", json!({}), &[]),
    tool("look_at_tab", "What's in a tab for reading and changing: its documents, tables, diagrams and code cards, named P1, M1, T1, D1, C1 and so on, the repositories its code is from (R1…), and its empty cards (E1…). The other tools take these ids, until you look again: do, after cards open or close.", json!({ "tab": tab }), &[]),
    tool("show_tab", "Brings a tab to the front of the window.", json!({ "tab": tab }), &["tab"]),
    tool("new_tab", "Opens a new, empty tab of your own, in front, and gives its key.", json!({}), &[]),
    tool("open_card", "Opens a card in a tab, in front there (the tab isn't brought to the front): a web page (url), or an empty card of a kind, waiting to be filled (empty).", json!({ "tab": tab,
      "url": { "type": "string", "description": "A web page's address, https://…" },
      "empty": { "type": "string", "enum": std::iter::once("web".to_string()).chain(crate::tabs::kinds()).chain(Some("thread".into())).collect::<Vec<_>>(), "description": format!("An empty card: web (a search), pdf, note (Markdown), table, {}code or thread", crate::extension::card_kinds().iter().map(|k| format!("{k}, ")).collect::<String>()) } }), &[]),
    tool("show_card", "Brings a card to the front, and its tab with it, for the user to see.", json!({ "card": card }), &["card"]),
    tool("close_card", "Closes a card. What it showed stays kept, as when the user closes one. A topic's own cards don't close.", json!({ "card": card }), &["card"]),
    tool("see_card", "A picture of a card's page, as it looks now.", json!({ "card": card }), &["card"]),
    tool("see_tab", "A picture of a tab as the user sees it, its cards laid out, to review how it looks. Only while it's in front: bring it there with show_tab, if the user doesn't mind.", json!({ "tab": tab }), &[]),
  ];
  // (And the app's own AI's, in the tab it's working in: reading.rs's.)
  let Some(working) = session.working.as_deref() else { return all };
  let (desk, _) = Desk::new(app, working, who(session), None);
  for mut t in desk.tools().into_iter().filter(|t| !NOT_OURS.contains(&t["name"].as_str().unwrap_or(""))) {
    t["inputSchema"]["properties"]["tab"] = tab.clone();
    let about = t["description"].as_str().unwrap_or("").to_string();
    t["description"] = format!("{about} Its ids are look_at_tab's for the tab. (For the tab you're working in: another tab's tools are offered as you work in it.)").into();
    all.push(t);
  }
  all
}

fn call(app: &AppHandle, session: &mut Session, name: &str, args: &Value) -> Result<Vec<Part>, String> {
  let text = |t: String| Ok(vec![Part::Text(t)]);
  if WINDOW.contains(&name) {
    return match name {
      "list_tabs" => {
        let all = ask_bar(app, session, json!({ "what": "tabs" }))?;
        let front = all["tabs"].as_array().into_iter().flatten().find(|t| t["showing"] == true).map(|t| t["name"].clone()).unwrap_or(Value::Null);
        let mine: Vec<Value> = all["tabs"].as_array().into_iter().flatten().filter(|t| session.allowed.contains(t["tab"].as_str().unwrap_or(""))).cloned().collect();
        text(serde_json::to_string_pretty(&json!({ "tabs": mine, "in_front": front })).unwrap_or_default())
      }
      "look_at_tab" => {
        let tab = tab_of(app, session, args)?;
        let (desk, words) = Desk::new(app, &tab, who(session), None);
        session.desks.insert(tab.clone(), desk);
        text(if words.is_empty() { "There's nothing in this tab to read or change yet.".into() } else { words })
      }
      "new_tab" => {
        if session.may_open.is_none() { session.may_open = Some(ask_user(app, &session.client, Ask::Open)); }
        if session.may_open != Some(true) { return Err("The user didn’t allow this session to open tabs.".into()); }
        let said = ask_bar(app, session, json!({ "what": "new_tab" }))?;
        session.allowed.insert(said["tab"].as_str().unwrap_or("").into());
        working(app, session, said["tab"].as_str().unwrap_or(""));
        text(said["said"].as_str().unwrap_or("").into())
      }
      "see_tab" => {
        let tab = tab_of(app, session, args)?;
        let tabs = ask_bar(app, session, json!({ "what": "tabs" }))?;
        if !tabs["tabs"].as_array().into_iter().flatten().any(|t| t["tab"] == tab.as_str() && t["showing"] == true) { return Err("that tab isn't in front: only the one in front can be pictured (show_tab brings it there)".into()); }
        // (Its cards' pages loaded, and done moving, as one just opened glides into place.)
        let views = ask_bar(app, session, json!({ "what": "views", "tab": tab }))?;
        for v in views["views"].as_array().into_iter().flatten().filter_map(Value::as_str) { if let Some(view) = app.get_webview(v) { loaded(&view)?; } }
        std::thread::sleep(Duration::from_millis(700));
        Ok(vec![Part::Text("The tab, as the user sees it now (without the tab bar).".into()), Part::Picture(window_picture(app)?)])
      }
      "see_card" | "show_card" | "close_card" => {
        let at = ask_bar(app, session, json!({ "what": "view", "card": args["card"] }))?;
        if !session.allowed.contains(at["tab"].as_str().unwrap_or("")) { return Err(format!("there’s no card {} in a tab you’re allowed in", args["card"])); }
        working(app, session, at["tab"].as_str().unwrap_or(""));
        if name == "see_card" {
          let picture = snapshot(app, at["view"].as_str().unwrap_or(""))?;
          return Ok(vec![Part::Text(format!("The card {}, as it looks now.", at["title"])), Part::Picture(picture)]);
        }
        let said = ask_bar(app, session, json!({ "what": name, "card": args["card"] }))?;
        text(said["said"].as_str().unwrap_or("").into())
      }
      _ => {
        let mut what = args.clone();
        what["what"] = name.into();
        what["tab"] = tab_of(app, session, args)?.into();
        let said = ask_bar(app, session, what)?;
        text(said["said"].as_str().map(String::from).unwrap_or_else(|| said.to_string()))
      }
    };
  }
  if NOT_OURS.contains(&name) { return Err(format!("there’s no tool {name}")); }
  let tab = tab_of(app, session, args)?;
  if !session.desks.contains_key(&tab) { let (desk, _) = Desk::new(app, &tab, who(session), None); session.desks.insert(tab.clone(), desk); }
  let desk = &session.desks[&tab];
  let mut asked = args.clone();
  if let Some(o) = asked.as_object_mut() { o.remove("tab"); }
  let (mut parts, did) = desk.call(app, name, &asked)?;
  // What it made, opened in the tab (the app's own AI's go under its reply, as a button), unless it
  // went into an empty card (reading.rs's fill). A code card's opened as it's made.
  if let Some(did) = did.filter(|d| d["what"] == "make" && d["kind"] != "code") {
    let into = asked["into"].as_str().is_some_and(|i| !i.trim().is_empty());
    if !into { let _ = app.emit("card-made", json!({ "tab": tab, "kind": did["kind"].as_str().unwrap_or("note"), "doc": did["doc"], "name": did["title"] })); }
  }
  for p in &mut parts { if let Part::Text(t) = p { *t = t.replace(", with a button under your reply that opens it", ", and opened as a card in the tab").replace(" and with a button under your reply", ""); } }
  Ok(parts)
}

/// The tabs it's allowed in, marked as an agent's, and the one it's working in now, its mark
/// breathing (bar.html's `agent-tabs`; the user's ask, 2026-12-29).
fn working(app: &AppHandle, session: &mut Session, tab: &str) { session.working = Some(tab.to_string()); let _ = app.emit_to("main", "agent-tabs", json!({ "session": session.number, "client": session.client, "tabs": session.allowed, "working": tab })); }
/// Whose work it is, for what it writes: no thread's (a draft says which thread wrote it, and none did).
fn who(session: &Session) -> Who { Who { thread: String::new(), ai: "agent".into(), run: format!("agent-{}", session.number) } }
/// The tab a tool's for, once the user's allowed the session in it: the one it names, which must be
/// open, or the one in front. Never Home or Settings, which hold no cards.
fn tab_of(app: &AppHandle, session: &mut Session, args: &Value) -> Result<String, String> {
  let tabs = ask_bar(app, session, json!({ "what": "tabs" }))?;
  let all = tabs["tabs"].as_array().cloned().unwrap_or_default();
  let t = match args["tab"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
    Some(key) => all.into_iter().find(|t| t["tab"] == key).ok_or_else(|| format!("there’s no tab {key}: list_tabs gives their keys"))?,
    None => all.into_iter().find(|t| t["showing"] == true).ok_or("no tab is in front")?,
  };
  if t["home"] == true || t["settings"] == true || t["store"] == true { return Err("the tab in front is the app's own page (Home, Settings or the store), which holds no cards: ask the user to go to the tab to work in, or open one of your own with new_tab".into()); }
  let key = t["tab"].as_str().unwrap_or("").to_string();
  allowed_in(app, session, &key, t["name"].as_str().unwrap_or("New tab"))?;
  working(app, session, &key);
  Ok(key)
}

// --- The bar's page, which has the tabs and cards ----------------------------------------------------

static ASKED: Mutex<Option<HashMap<u64, Sender<Value>>>> = Mutex::new(None);
fn ask_bar(app: &AppHandle, session: &Session, mut what: Value) -> Result<Value, String> {
  static NEXT: AtomicU64 = AtomicU64::new(1);
  let (id, (say, heard)) = (NEXT.fetch_add(1, Ordering::Relaxed), channel());
  ASKED.lock().unwrap().get_or_insert_with(HashMap::new).insert(id, say);
  what["id"] = id.into();
  what["session"] = session.number.into();
  let _ = app.emit_to("main", "agent-ask", what);
  let said = heard.recv_timeout(Duration::from_secs(30));
  if let Some(all) = ASKED.lock().unwrap().as_mut() { all.remove(&id); }
  let said = said.map_err(|_| "the app didn’t answer")?;
  match said["problem"].as_str() { Some(p) => Err(p.into()), None => Ok(said) }
}
#[tauri::command]
pub fn agent_answer(webview: Webview, id: u64, said: Value) {
  if webview.label() != "main" { return; }
  if let Some(say) = ASKED.lock().unwrap().as_mut().and_then(|all| all.remove(&id)) { let _ = say.send(said); }
}

/// Once a view's page has loaded, for up to 15 seconds: one just opened would be blank.
fn loaded(view: &Webview) -> Result<(), String> {
  for _ in 0..60 {
    let (say, heard) = channel::<bool>();
    view.with_webview(move |web| unsafe { let _ = say.send(objc2::msg_send![web.inner() as *mut objc2::runtime::AnyObject, isLoading]); }).map_err(|e| e.to_string())?;
    if !heard.recv_timeout(Duration::from_secs(2)).unwrap_or(false) { break; }
    std::thread::sleep(Duration::from_millis(250));
  }
  Ok(())
}
/// A picture of a card's page, as JPEG in base64, drawn by its view.
fn snapshot(app: &AppHandle, label: &str) -> Result<String, String> {
  let view = app.get_webview(label).ok_or("that card has no page to see")?;
  loaded(&view)?;
  std::thread::sleep(Duration::from_millis(300));
  let (say, heard) = channel::<Option<Vec<u8>>>();
  view.with_webview(move |web| unsafe {
    use objc2::{msg_send, rc::Retained, runtime::{AnyClass, AnyObject}};
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_foundation::{NSDictionary, NSError, NSNumber, NSString};
    let web = web.inner() as *mut AnyObject;
    let Some(class) = AnyClass::get(c"WKSnapshotConfiguration") else { let _ = say.send(None); return };
    let config: Retained<AnyObject> = msg_send![class, new];
    // (No wider than an agent needs to read it: 800 points, twice that in pixels on a Retina screen.)
    let frame: objc2_foundation::NSRect = msg_send![web, frame];
    if frame.size.width > 800.0 { let width = NSNumber::new_f64(800.0); let _: () = msg_send![&*config, setSnapshotWidth: &*width]; }
    let done = block2::RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
      let jpeg = image.as_ref().and_then(|i| i.TIFFRepresentation()).and_then(|t| NSBitmapImageRep::imageRepWithData(&t)).and_then(|rep| {
        let quality = NSNumber::new_f64(0.75);
        let props = NSDictionary::<NSString, AnyObject>::from_slices(&[&*NSString::from_str("NSImageCompressionFactor")], &[&*quality as &AnyObject]);
        rep.representationUsingType_properties(NSBitmapImageFileType::JPEG, &props)
      });
      let _ = say.send(jpeg.map(|j| j.to_vec()));
    });
    let _: () = msg_send![web, takeSnapshotWithConfiguration: &*config, completionHandler: &*done];
  }).map_err(|e| e.to_string())?;
  use base64::Engine;
  let bytes = heard.recv_timeout(Duration::from_secs(15)).ok().flatten().ok_or("the card couldn’t be drawn")?;
  Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// The window as it is on the screen, the tabs' bar cut off (it names the user's other tabs), as JPEG
/// in base64. The app's own window, which macOS lets it see without asking.
fn window_picture(app: &AppHandle) -> Result<String, String> {
  /// The tab bar's height, bar.html's TOP.
  const TOP: f64 = 44.0;
  let ns = app.get_window("main").and_then(|w| w.ns_window().ok()).map(|n| n as usize).ok_or("no window")?;
  let (say, heard) = channel::<Option<Vec<u8>>>();
  let _ = app.run_on_main_thread(move || unsafe {
    use objc2::{msg_send, rc::Retained, runtime::AnyObject, AnyThread};
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWindow};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::CGImage;
    use objc2_foundation::{NSDictionary, NSNumber, NSString};
    extern "C" {
      fn CGWindowListCreateImage(area: CGRect, which: u32, window: u32, how: u32) -> *mut CGImage;
      fn CGImageCreateWithImageInRect(image: *mut CGImage, rect: CGRect) -> *mut CGImage;
      fn CGImageGetWidth(image: *mut CGImage) -> usize;
      fn CGImageGetHeight(image: *mut CGImage) -> usize;
      fn CGImageRelease(image: *mut CGImage);
    }
    let window = &*(ns as *const NSWindow);
    let nowhere = CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize { width: 0.0, height: 0.0 } };
    let whole = CGWindowListCreateImage(nowhere, 1 << 3, window.windowNumber() as u32, 1); // (that window alone, without its shadow)
    if whole.is_null() { let _ = say.send(None); return; }
    let (w, h) = (CGImageGetWidth(whole) as f64, CGImageGetHeight(whole) as f64);
    let cut = (TOP * window.backingScaleFactor()).min(h);
    let part = CGImageCreateWithImageInRect(whole, CGRect { origin: CGPoint { x: 0.0, y: cut }, size: CGSize { width: w, height: h - cut } });
    CGImageRelease(whole);
    if part.is_null() { let _ = say.send(None); return; }
    let rep: Retained<NSBitmapImageRep> = msg_send![NSBitmapImageRep::alloc(), initWithCGImage: part];
    CGImageRelease(part);
    let quality = NSNumber::new_f64(0.7);
    let props = NSDictionary::<NSString, AnyObject>::from_slices(&[&*NSString::from_str("NSImageCompressionFactor")], &[&*quality as &AnyObject]);
    let _ = say.send(rep.representationUsingType_properties(NSBitmapImageFileType::JPEG, &props).map(|j| j.to_vec()));
  });
  use base64::Engine;
  let bytes = heard.recv_timeout(Duration::from_secs(15)).ok().flatten().ok_or("the window couldn’t be pictured")?;
  Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}
