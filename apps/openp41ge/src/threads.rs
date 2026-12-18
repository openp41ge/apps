// Threads: conversations with the user's own AI (plans/2026-12-18-threads.md). Each is kept as
// threads/<id>.json in the app's data, and a reply is made by running the AI's own program, Claude
// Code or Codex, already set up on this Mac, once for each message, given the conversation so far.
// Neither keeps the conversation itself, so it's in no history but ours.
//
// The programs are made for working on code: each is run with its own tools off, and (as an update
// could add one) inside a macOS sandbox that can't read the user's files, run anything else or
// reach this Mac's own servers. One that offers or uses a tool anyway is stopped.
use crate::{plain_key, store_dir};
use serde_json::{json, Value};
use std::{
  collections::HashMap,
  fs,
  io::{BufRead, BufReader, Write},
  path::{Path, PathBuf},
  process::{Child, Command, Stdio},
  sync::{atomic::{AtomicBool, AtomicU64, Ordering}, Arc, Mutex},
  time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter};

/// A thread being answered: the reply so far, and whether the user has stopped it.
struct Live { pid: u32, text: String, stopped: Arc<AtomicBool> }
static LIVE: Mutex<Option<HashMap<String, Live>>> = Mutex::new(None);
/// Held while a thread's file is read and written back, and while what's live is decided.
static KEEPING: Mutex<()> = Mutex::new(());

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
fn live<T>(f: impl FnOnce(&mut HashMap<String, Live>) -> T) -> T { f(LIVE.lock().unwrap().get_or_insert_with(HashMap::new)) }
fn is_live(id: &str) -> bool { live(|l| l.contains_key(id)) }

fn dir(app: &AppHandle) -> Result<PathBuf, String> { Ok(store_dir(app).ok_or("no data folder")?.join("threads")) }
fn file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  if !plain_key(id) { return Err("bad id".into()); }
  Ok(dir(app)?.join(format!("{id}.json")))
}
fn read(app: &AppHandle, id: &str) -> Result<Value, String> {
  serde_json::from_str(&fs::read_to_string(file(app, id)?).map_err(|_| "This thread is no longer kept on this Mac.")?).map_err(|_| "This thread’s file is damaged.".into())
}
/// Written whole and swapped in, so a quit mid-write never leaves half a file. The user's alone.
fn write(app: &AppHandle, thread: &Value) -> Result<(), String> {
  let path = file(app, thread["id"].as_str().unwrap_or(""))?;
  fs::create_dir_all(dir(app)?).map_err(|e| e.to_string())?;
  only_mine(&dir(app)?, 0o700);
  let part = path.with_extension("part");
  fs::write(&part, thread.to_string()).map_err(|e| e.to_string())?;
  only_mine(&part, 0o600);
  fs::rename(&part, &path).map_err(|e| e.to_string())
}
fn only_mine(path: &Path, mode: u32) {
  #[cfg(unix)]
  { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode)); }
  #[cfg(not(unix))]
  let _ = (path, mode);
}
/// Changes a thread, keeps it, and tells the cards showing it.
fn change(app: &AppHandle, id: &str, f: impl FnOnce(&mut Value)) -> Result<Value, String> {
  let thread = {
    let _keeping = KEEPING.lock().unwrap();
    let mut thread = read(app, id)?;
    f(&mut thread);
    write(app, &thread)?;
    thread
  };
  tell(app, &thread);
  Ok(thread)
}
/// A thread as a card shows it: with whether it's being answered, and the reply so far.
fn shown(thread: &Value) -> Value {
  let mut out = thread.clone();
  let id = thread["id"].as_str().unwrap_or("");
  let so_far = live(|l| l.get(id).map(|l| l.text.clone()));
  out["busy"] = so_far.is_some().into();
  out["soFar"] = so_far.into();
  out
}
fn tell(app: &AppHandle, thread: &Value) { let _ = app.emit("thread", shown(thread)); }

#[tauri::command]
pub fn thread_get(app: AppHandle, id: String) -> Result<Value, String> {
  // What was waiting as the app closed isn't any more: said so, for the user to ask again.
  if !is_live(&id) && read(&app, &id)?["messages"].as_array().is_some_and(|m| m.iter().any(|m| m["state"] == "waiting")) {
    let _keeping = KEEPING.lock().unwrap();
    let mut thread = read(&app, &id)?;
    if !is_live(&id) {
      for m in thread["messages"].as_array_mut().into_iter().flatten().filter(|m| m["state"] == "waiting") {
        m["state"] = "failed".into();
        m["problem"] = "openp41ge closed before this was answered.".into();
      }
      write(&app, &thread)?;
    }
  }
  Ok(shown(&read(&app, &id)?))
}

/// Every thread, the one used last first: its name, its AI, when, and the last thing said.
#[tauri::command(async)]
pub fn threads_list(app: AppHandle) -> Vec<Value> {
  let Some(list) = dir(&app).ok().and_then(|d| fs::read_dir(d).ok()) else { return Vec::new() };
  let mut all: Vec<Value> = list.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json"))
    .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f.path()).ok()?).ok())
    .map(|t| {
      let last = t["messages"].as_array().and_then(|m| m.last()).cloned().unwrap_or_default();
      let text: String = last["text"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
      json!({ "id": t["id"], "title": t["title"], "ai": t["ai"], "used": t["used"], "last": text, "mine": last["by"] == "user", "busy": t["id"].as_str().is_some_and(is_live) })
    }).collect();
  all.sort_by_key(|t| std::cmp::Reverse(t["used"].as_u64().unwrap_or(0)));
  all
}

/// What the user wrote, in a thread or starting one (`id` None, its `ai` chosen). It never waits on
/// a reply being written: it joins the line, and each is answered in the order written.
#[tauri::command(async)]
pub fn thread_send(app: AppHandle, id: Option<String>, ai: Option<String>, text: String) -> Result<Value, String> {
  static NEXT: AtomicU64 = AtomicU64::new(0);
  let text = text.trim().to_string();
  if text.is_empty() { return Err("nothing to send".into()); }
  let message = json!({ "by": "user", "text": text, "at": now(), "state": "waiting" });
  let thread = match id {
    Some(id) => change(&app, &id, |t| { t["used"] = now().into(); if let Some(m) = t["messages"].as_array_mut() { m.push(message); } })?,
    None => {
      let ai = ai.filter(|a| a == "claude" || a == "chatgpt").ok_or("no AI chosen")?;
      let thread = json!({ "version": 1, "id": format!("t{}-{}", now(), NEXT.fetch_add(1, Ordering::Relaxed)), "title": title(&text), "ai": ai, "started": now(), "used": now(), "messages": [message] });
      write(&app, &thread)?;
      thread
    }
  };
  let id = thread["id"].as_str().unwrap_or("").to_string();
  answer(&app, &id);
  Ok(shown(&read(&app, &id)?))
}
/// A thread's name until something better: the start of what was asked, at a word's end.
fn title(text: &str) -> String {
  let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Thread");
  if line.chars().count() <= 60 { return line.into(); }
  let cut: String = line.chars().take(60).collect();
  format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(start, _)| start).trim_end_matches([',', '.', ';', ':']))
}

/// What wasn't answered, asked again.
#[tauri::command(async)]
pub fn thread_retry(app: AppHandle, id: String) -> Result<(), String> {
  change(&app, &id, |t| {
    for m in t["messages"].as_array_mut().into_iter().flatten().filter(|m| m["state"] == "failed") {
      m["state"] = "waiting".into();
      m["problem"] = Value::Null;
    }
  })?;
  answer(&app, &id);
  Ok(())
}
/// The reply being written stopped, what there is of it kept. What's waiting is answered next.
#[tauri::command]
pub fn thread_stop(id: String) {
  live(|l| if let Some(one) = l.get(&id) { one.stopped.store(true, Ordering::SeqCst); end(one.pid); });
}
#[tauri::command(async)]
pub fn thread_delete(app: AppHandle, id: String) -> Result<(), String> {
  {
    let _keeping = KEEPING.lock().unwrap();
    fs::remove_file(file(&app, &id)?).map_err(|e| e.to_string())?;
  }
  thread_stop(id.clone());
  let _ = app.emit("thread-gone", id);
  Ok(())
}
/// As the app closes: every AI still running ended.
pub fn end_all() { live(|l| for one in l.values() { one.stopped.store(true, Ordering::SeqCst); end(one.pid); }); }
/// Ends a program and what it started (it leads a group of its own).
fn end(pid: u32) {
  #[cfg(unix)]
  if pid > 1 { unsafe { libc::kill(-(pid as i32), libc::SIGKILL); } }
  #[cfg(not(unix))]
  let _ = pid;
}

/// Answers what's waiting in a thread, one at a time, unless that's being done already.
fn answer(app: &AppHandle, id: &str) {
  {
    let _keeping = KEEPING.lock().unwrap();
    if is_live(id) { return; }
    live(|l| l.insert(id.to_string(), Live { pid: 0, text: String::new(), stopped: Arc::default() }));
  }
  let (app, id) = (app.clone(), id.to_string());
  std::thread::spawn(move || {
    loop {
      let next = {
        let _keeping = KEEPING.lock().unwrap();
        let thread = read(&app, &id).ok();
        let at = thread.as_ref().and_then(|t| t["messages"].as_array()?.iter().position(|m| m["state"] == "waiting"));
        match (thread, at) {
          (Some(t), Some(at)) => { live(|l| l.insert(id.clone(), Live { pid: 0, text: String::new(), stopped: Arc::default() })); Some((t, at)) }
          // (Decided with the file held, so a message sent now starts this again.)
          _ => { live(|l| l.remove(&id)); None }
        }
      };
      let Some((thread, at)) = next else { break };
      tell(&app, &thread);
      let ai = thread["ai"].as_str().unwrap_or("claude").to_string();
      let reply = ask(&app, &id, &ai, &prompt(&thread, at));
      let (text, stopped) = live(|l| l.get(&id).map(|l| (l.text.trim().to_string(), l.stopped.load(Ordering::SeqCst)))).unwrap_or_default();
      live(|l| if let Some(one) = l.get_mut(&id) { one.text.clear(); });
      let problem = match reply { Err(e) if !stopped => Some(e), Ok(()) if text.is_empty() && !stopped => Some("It answered with nothing.".into()), _ => None };
      let kept = change(&app, &id, |t| {
        t["used"] = now().into();
        let Some(messages) = t["messages"].as_array_mut() else { return };
        messages[at]["state"] = if problem.is_some() { "failed" } else { "answered" }.into();
        if let Some(problem) = &problem { messages[at]["problem"] = problem.as_str().into(); }
        // Under what it answers, over what's waiting.
        if !text.is_empty() || stopped { messages.insert(at + 1, json!({ "by": ai, "text": text, "at": now(), "stopped": stopped || problem.is_some() })); }
        // One it couldn't answer holds up those after it, which follow on from it.
        if let Some(problem) = &problem {
          for m in messages.iter_mut().filter(|m| m["state"] == "waiting") { m["state"] = "failed".into(); m["problem"] = problem.as_str().into(); }
        }
      });
      if kept.is_err() { live(|l| l.remove(&id)); break; }
    }
    if let Ok(thread) = read(&app, &id) { tell(&app, &thread); }
  });
}

/// The conversation up to a message, then the message: all the AI is told. (The latest, if it's
/// grown very long.)
fn prompt(thread: &Value, at: usize) -> String {
  const MOST: usize = 200_000;
  let messages = thread["messages"].as_array().cloned().unwrap_or_default();
  let ask = messages[at]["text"].as_str().unwrap_or("").to_string();
  let (mut before, mut room) = (Vec::new(), MOST.saturating_sub(ask.len()));
  for m in messages[..at].iter().rev() {
    let text = m["text"].as_str().unwrap_or("");
    if text.is_empty() { continue; }
    if text.len() > room { break; }
    room -= text.len();
    before.push(format!("{}:\n{}{}", if m["by"] == "user" { "User" } else { "You" }, text, if m["stopped"] == true { "\n(Cut short there.)" } else { "" }));
  }
  if before.is_empty() { return ask; }
  before.reverse();
  format!("The conversation so far:\n\n{}\n\nThe user’s next message, to answer now:\n{ask}", before.join("\n\n"))
}
const ABOUT: &str = "You are the AI in a thread: a conversation in a card of openp41ge, a Mac app that is a browser whose tabs hold cards (web pages, PDFs and threads). You have no tools. You can't see the user's cards, files or screen yet, nor the web: if you're asked about them, say so plainly and ask the user to paste what matters. Answer in clear, plain words, as short as the question allows. Markdown is shown: headings, lists, tables, code. Pictures aren't.";

// --- The AIs ---------------------------------------------------------------------------------

struct Program { run: Vec<PathBuf>, roots: Vec<PathBuf> }
const NAMES: [(&str, &str, &str); 2] = [("claude", "claude", "Claude Code"), ("chatgpt", "codex", "Codex")];
fn named(ai: &str) -> (&'static str, &'static str) { NAMES.iter().find(|n| n.0 == ai).map_or(("", ""), |n| (n.1, n.2)) }

/// Where a program is: the usual places, then as the user's own shell finds it (an app opened from
/// the Finder is told nothing of where they keep things).
fn find(name: &str) -> Option<PathBuf> {
  let home = PathBuf::from(std::env::var_os("HOME")?);
  let usual = [home.join(".local/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()];
  if let Some(path) = usual.iter().map(|d| d.join(name)).find_map(|p| p.canonicalize().ok()) { return Some(path); }
  let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
  let mut child = Command::new(shell).args(["-l", "-i", "-c", &format!("printf 'openp41ge:%s\\n' \"$(command -v {name})\"")])
    .env("TERM", "dumb").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
  let out = child.stdout.take()?;
  let (say, heard) = std::sync::mpsc::channel();
  std::thread::spawn(move || { let _ = say.send(BufReader::new(out).lines().map_while(Result::ok).find_map(|l| l.split_once("openp41ge:").map(|(_, p)| p.trim().to_string()))); });
  let path = heard.recv_timeout(Duration::from_secs(10)).ok().flatten();
  let _ = child.kill();
  let _ = child.wait();
  PathBuf::from(path?).canonicalize().ok()
}
/// What a program needs to be able to read and run of its own.
fn root(path: &Path) -> PathBuf {
  let text = path.to_string_lossy();
  for mark in ["/node_modules/", ".app/"] {
    if let Some(i) = text.find(mark) { return if mark == ".app/" { Path::new(&text[..i]).parent().unwrap_or(path).into() } else { PathBuf::from(&text[..i + mark.len() - 1]) }; }
  }
  path.parent().unwrap_or(path).into()
}
fn program(ai: &str) -> Option<Program> {
  static FOUND: Mutex<Option<HashMap<String, (PathBuf, Option<PathBuf>)>>> = Mutex::new(None);
  let known = FOUND.lock().unwrap().as_ref().and_then(|f| f.get(ai).cloned()).filter(|(p, _)| p.exists());
  let (path, node) = match known {
    Some(found) => found,
    None => {
      let path = find(named(ai).0)?;
      let node = if path.extension().is_some_and(|e| e == "js") { Some(find("node")?) } else { None };
      FOUND.lock().unwrap().get_or_insert_with(HashMap::new).insert(ai.into(), (path.clone(), node.clone()));
      (path, node)
    }
  };
  let mut roots = vec![root(&path)];
  if let Some(node) = &node { roots.push(node.clone()); }
  Some(Program { run: node.into_iter().chain([path]).collect(), roots })
}

/// Whether each AI can be used: "ready", "missing" or "signed-out".
#[tauri::command(async)]
pub fn ais() -> Value {
  let state = |ai: &str| {
    let Some(program) = program(ai) else { return "missing" };
    let mut ask = bare(&program.run[0]);
    ask.args(&program.run[1..]).args(if ai == "claude" { ["auth", "status"] } else { ["login", "status"] }).stdin(Stdio::null());
    let Ok(out) = ask.output() else { return "missing" };
    let signed_in = if ai == "claude" { serde_json::from_slice::<Value>(&out.stdout).is_ok_and(|v| v["loggedIn"] == true) } else { out.status.success() && codex_sign_in().is_some_and(|f| f.exists()) };
    if signed_in { "ready" } else { "signed-out" }
  };
  let chatgpt = std::thread::spawn(move || state("chatgpt"));
  json!({ "claude": state("claude"), "chatgpt": chatgpt.join().unwrap_or("missing") })
}

/// A program started knowing only who the user is: none of the keys, tokens or settings that
/// happen to be in the app's own environment.
fn bare(path: &Path) -> Command {
  let mut c = Command::new(path);
  c.env_clear().env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin").env("LANG", "en_GB.UTF-8");
  for name in ["HOME", "USER", "LOGNAME", "HTTPS_PROXY", "https_proxy", "NO_PROXY", "no_proxy"] { if let Some(v) = std::env::var_os(name) { c.env(name, v); } }
  c
}
fn codex_sign_in() -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("HOME")?).join(".codex/auth.json")) }

/// The sandbox's rules: nothing of the user's read or written but what's listed, nothing run but
/// the program, and none of this Mac's own servers reached.
fn rules(program: &Program, reads: &[PathBuf], both: &[PathBuf], prefixes: &[PathBuf], runs: &[&str]) -> Result<String, String> {
  let quoted = |p: &Path| {
    let text = p.to_string_lossy().into_owned();
    if text.contains(['"', '\\', '\n']) { Err(format!("a folder’s name can’t be used: {text}")) } else { Ok(format!("\"{text}\"")) }
  };
  let mut all = String::from("(version 1)\n(allow default)\n(deny file-read-data file-write* (subpath \"/Users\") (subpath \"/private/tmp\") (subpath \"/private/var/folders\") (subpath \"/Volumes\"))\n");
  for p in program.roots.iter().chain(reads) { all += &format!("(allow file-read-data (subpath {}))\n", quoted(p)?); }
  for p in both { all += &format!("(allow file-read-data file-write* (subpath {}))\n", quoted(p)?); }
  for p in prefixes { all += &format!("(allow file-read-data file-write* (prefix {}))\n", quoted(p)?); }
  all += "(deny process-exec*)\n";
  for p in &program.roots { all += &format!("(allow process-exec* (subpath {}))\n", quoted(p)?); }
  for p in runs { all += &format!("(allow process-exec* (literal \"{p}\"))\n"); }
  all += "(deny network-outbound (remote ip \"localhost:*\"))\n";
  Ok(all)
}

/// Codex's own tools, switched off one by one, as it has no one switch for them all. (What's left
/// with these off was listed 2026-12-18, Codex 0.167: nothing that reads files, runs commands or
/// reaches the web.)
const CODEX_OFF: &[&str] = &["shell_tool", "unified_exec", "unified_exec_tty", "shell_snapshot", "browser_use", "browser_use_external", "browser_use_full_cdp_access", "in_app_browser", "computer_use", "apps", "plugins", "remote_plugin", "plugin_sharing", "hooks", "image_generation", "multi_agent", "goals", "skill_search", "tool_suggest", "view_image", "sleep_tool", "worktrees"];

/// Asks an AI, its reply added to what's live as it's written.
fn ask(app: &AppHandle, id: &str, ai: &str, prompt: &str) -> Result<(), String> {
  let (_, name) = named(ai);
  let program = program(ai).ok_or_else(|| format!("{name} isn’t on this Mac."))?;
  let home = PathBuf::from(std::env::var_os("HOME").ok_or("no home folder")?);
  let place = store_dir(app).ok_or("no data folder")?.join("ai");
  // (Its folder to work in, always the same one, as Claude Code notes each it's been used in.)
  let work = place.join(format!("{ai}-work"));
  fs::create_dir_all(&work).map_err(|e| e.to_string())?;
  only_mine(&place, 0o700);
  let (rules, args, extra): (String, Vec<String>, Vec<(&str, PathBuf)>) = if ai == "claude" {
    let reads = [home.join("Library/Keychains"), home.join(".claude/.credentials.json")];
    let args = ["-p", "--tools", "", "--strict-mcp-config", "--setting-sources", "", "--disable-slash-commands", "--no-session-persistence", "--system-prompt", ABOUT, "--output-format", "stream-json", "--include-partial-messages", "--verbose"];
    (rules(&program, &reads, &[work.clone()], &[home.join(".claude.json")], &["/usr/bin/security"])?, args.map(String::from).to_vec(), vec![("CLAUDE_CODE_TMPDIR", work.clone())])
  } else {
    // A home of our own, with none of the user's settings, sharing only their sign-in.
    let own = place.join("codex-home");
    fs::create_dir_all(&own).map_err(|e| e.to_string())?;
    let sign_in = codex_sign_in().filter(|f| f.exists()).ok_or("Codex isn’t signed in. Run “codex login” in Terminal, then ask again.")?;
    share(&sign_in, &own.join("auth.json"))?;
    let mut args = vec!["app-server".to_string()];
    for off in CODEX_OFF { args.extend(["--disable".into(), off.to_string()]); }
    args.extend(["-c".into(), "web_search=\"disabled\"".into()]);
    (rules(&program, &[], &[work.clone(), own.clone(), sign_in], &[], &[])?, args, vec![("CODEX_HOME", own)])
  };
  let mut run = bare(Path::new("/usr/bin/sandbox-exec"));
  run.arg("-p").arg(rules).args(&program.run).args(args).env("TMPDIR", &work).envs(extra).current_dir(&work).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
  #[cfg(unix)]
  { use std::os::unix::process::CommandExt; run.process_group(0); }
  let mut child = run.spawn().map_err(|e| format!("{name} couldn’t be started: {e}"))?;
  let pid = child.id();
  let stopped = live(|l| l.get_mut(id).map(|one| { one.pid = pid; one.stopped.clone() })).unwrap_or_default();
  if stopped.load(Ordering::SeqCst) { end(pid); }
  // What it says went wrong, kept for saying why if nothing better does.
  let errors = child.stderr.take().map(|e| std::thread::spawn(move || BufReader::new(e).lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).fold(Vec::new(), |mut all: Vec<String>, l| { if all.len() > 20 { all.remove(0); } all.push(l); all })));
  // Nothing heard from it for a long while: ended, rather than left at it for good.
  let heard = Arc::new(Mutex::new(Instant::now()));
  let (watch, done, silent) = (heard.clone(), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
  { let (done, silent) = (done.clone(), silent.clone());
    std::thread::spawn(move || while !done.load(Ordering::SeqCst) {
      std::thread::sleep(Duration::from_secs(1));
      if watch.lock().unwrap().elapsed() > Duration::from_secs(180) && !done.load(Ordering::SeqCst) { silent.store(true, Ordering::SeqCst); end(pid); break; }
    }); }
  let piece = |text: &str| {
    live(|l| if let Some(one) = l.get_mut(id) { one.text.push_str(text); });
    let _ = app.emit("thread-piece", json!({ "id": id, "text": text }));
  };
  let said = if ai == "claude" { claude(&mut child, prompt, &heard, &piece) } else { codex(&mut child, prompt, &work, &heard, &piece) };
  done.store(true, Ordering::SeqCst);
  end(pid);
  let _ = child.wait();
  let errors = errors.and_then(|e| e.join().ok()).unwrap_or_default();
  if silent.load(Ordering::SeqCst) { return Err(format!("Nothing was heard from {name} for three minutes.")); }
  said.map_err(|e| {
    if !e.is_empty() { return e; }
    if !stopped.load(Ordering::SeqCst) { eprintln!("threads: {name} ended early: {}", errors.join(" / ")); }
    format!("{name} stopped before it had finished.")
  })
}
/// The user's sign-in in our Codex home: the same file, so one renewed in either place is in both.
fn share(real: &Path, ours: &Path) -> Result<(), String> {
  // Renewed by being replaced rather than written over, it's ours alone: given back.
  if ours.symlink_metadata().is_ok_and(|m| m.is_file()) {
    let newer = |a: &Path, b: &Path| Some(a.metadata().ok()?.modified().ok()? > b.metadata().ok()?.modified().ok()?);
    if newer(ours, real) == Some(true) { fs::copy(ours, real).map_err(|e| e.to_string())?; only_mine(real, 0o600); }
  }
  if fs::read_link(ours).is_ok_and(|to| to == real) { return Ok(()); }
  let _ = fs::remove_file(ours);
  #[cfg(unix)]
  std::os::unix::fs::symlink(real, ours).map_err(|e| e.to_string())?;
  Ok(())
}

type Heard = Arc<Mutex<Instant>>;
/// What a program says, a JSON value a line.
fn said(child: &mut Child, heard: &Heard) -> Result<impl Iterator<Item = Value>, String> {
  let (out, heard) = (child.stdout.take().ok_or("no output")?, heard.clone());
  Ok(BufReader::new(out).lines().map_while(Result::ok).filter_map(move |l| { *heard.lock().unwrap() = Instant::now(); serde_json::from_str(&l).ok() }))
}
fn claude(child: &mut Child, prompt: &str, heard: &Heard, piece: &dyn Fn(&str)) -> Result<(), String> {
  // (Given on its input, not as it's started, which other programs on the Mac could read.)
  child.stdin.take().ok_or("no input")?.write_all(prompt.as_bytes()).map_err(|_| String::new())?;
  for m in said(child, heard)? {
    match m["type"].as_str() {
      Some("system") if m["subtype"] == "init" => {
        let has = |k: &str| m[k].as_array().is_none_or(|a| !a.is_empty());
        if has("tools") || has("mcp_servers") { return Err("This version of Claude Code came with tools openp41ge hasn’t checked, so it wasn’t used.".into()); }
      }
      Some("stream_event") => if let Some(text) = m["event"]["delta"]["text"].as_str() { piece(text) },
      Some("result") => return if m["is_error"] == true { Err(plainly(m["result"].as_str().unwrap_or(""), "Claude")) } else { Ok(()) },
      _ => {}
    }
  }
  Err(String::new())
}
fn codex(child: &mut Child, prompt: &str, work: &Path, heard: &Heard, piece: &dyn Fn(&str)) -> Result<(), String> {
  let mut to = child.stdin.take().ok_or("no input")?;
  let mut send = |m: Value| writeln!(to, "{m}").and_then(|_| to.flush()).map_err(|_| String::new());
  send(json!({ "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "openp41ge", "title": "openp41ge", "version": env!("CARGO_PKG_VERSION") } } }))?;
  let (mut item, mut problem) = (None::<String>, String::new());
  for m in said(child, heard)? {
    if let Some(n) = m["id"].as_u64().filter(|_| m.get("method").is_none()) {
      if let Some(e) = m["error"]["message"].as_str() { return Err(plainly(e, "ChatGPT")); }
      match n {
        1 => { send(json!({ "method": "initialized" }))?; send(json!({ "id": 2, "method": "model/list", "params": {} }))?; }
        2 => {
          let model = m["result"]["data"].as_array().and_then(|all| all.iter().find(|o| o["isDefault"] == true).or(all.first())).map(|o| o["id"].clone());
          let mut params = json!({ "ephemeral": true, "cwd": work, "approvalPolicy": "never", "sandbox": "read-only", "developerInstructions": ABOUT });
          if let Some(model) = model { params["model"] = model; }
          send(json!({ "id": 3, "method": "thread/start", "params": params }))?;
        }
        3 => send(json!({ "id": 4, "method": "turn/start", "params": { "threadId": m["result"]["thread"]["id"], "input": [{ "type": "text", "text": prompt }] } }))?,
        _ => {}
      }
      continue;
    }
    let p = &m["params"];
    match m["method"].as_str() {
      Some("item/agentMessage/delta") => {
        // (More than one message in a reply: a paragraph apart.)
        let of = p["itemId"].as_str().map(String::from);
        if item.is_some() && item != of { piece("\n\n"); }
        item = of;
        piece(p["delta"].as_str().unwrap_or(""));
      }
      Some("item/started") => {
        let kind = p["item"]["type"].as_str().unwrap_or("");
        if !["userMessage", "agentMessage", "reasoning", "plan", "contextCompaction"].contains(&kind) { return Err(format!("ChatGPT tried to use a tool ({kind}), which threads don’t have, so it was stopped.")); }
      }
      Some("error") if p["willRetry"] != true => problem = p["error"]["message"].as_str().unwrap_or("").into(),
      Some("turn/completed") => {
        if p["turn"]["status"] == "completed" { return Ok(()); }
        let said = p["turn"]["error"]["message"].as_str().unwrap_or(&problem);
        return Err(plainly(said, "ChatGPT"));
      }
      // Asked to allow something: it can't be, as nothing is.
      Some(_) if m.get("id").is_some() => return Err("ChatGPT asked to do something threads don’t allow, so it was stopped.".into()),
      _ => {}
    }
  }
  Err(String::new())
}
/// What an AI's program said went wrong, as it said it, or what to do about the usual ones.
fn plainly(said: &str, who: &str) -> String {
  let low = said.to_lowercase();
  if ["log in", "/login", "not logged in", "401", "unauthorized", "oauth"].iter().any(|s| low.contains(s)) {
    return format!("{who} isn’t signed in any more. Run “{}” in Terminal, then ask again.", if who == "Claude" { "claude auth login" } else { "codex login" });
  }
  if said.trim().is_empty() { format!("{who} couldn’t answer.") } else { format!("{who} couldn’t answer: {}", said.trim().chars().take(400).collect::<String>()) }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_conversation_is_told_in_order() {
    let m = |by: &str, text: &str| json!({ "by": by, "text": text });
    let thread = json!({ "messages": [m("user", "One?"), m("claude", "Yes, one."), m("user", "Two?"), m("user", "Three?")] });
    assert_eq!(prompt(&thread, 0), "One?");
    let told = prompt(&thread, 2);
    assert!(told.find("One?") < told.find("Yes, one.") && told.ends_with("to answer now:\nTwo?") && !told.contains("Three?"));
  }
  #[test]
  fn names_end_at_a_word() {
    assert_eq!(title("\n  What is a kumquat? \nmore"), "What is a kumquat?");
    assert_eq!(title(&"word ".repeat(30)), format!("{}…", ["word"; 12].join(" ")));
  }
  #[test]
  fn the_sandbox_takes_no_odd_names() {
    let p = Program { run: vec![], roots: vec!["/Users/a/x\" (allow default)".into()] };
    assert!(rules(&p, &[], &[], &[], &[]).is_err());
  }
}
