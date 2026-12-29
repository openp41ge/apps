// Threads: what's said in each, kept as threads/<id>.json in the app's data, and the AIs' own
// programs, Claude Code and Codex, already set up on this Mac (plans/2026-12-18-threads.md). Who
// answers what, and when, is the tab's manager's to say (manager.rs): here a program is run once for
// each thing asked of it, told all it needs, and keeps nothing itself, so a conversation is in no
// history but ours.
//
// The programs are made for working on code: each is run with its own tools off, and (as an update
// could add one) inside a macOS sandbox that can't read the user's files, run anything else or
// reach this Mac's own servers. One that offers or uses a tool anyway is stopped. The tools of ours
// it's given (reading.rs) are asked for and answered on the same pipe as everything else it says.
use crate::{plain_key, space_dir};
use serde_json::{json, Value};
use std::{
  collections::HashMap,
  fs,
  io::{BufRead, BufReader, Write},
  path::{Path, PathBuf},
  process::{Child, Command, Stdio},
  sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex},
  time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::AppHandle;

/// A program at work: what it's said so far, and whether it's been stopped. By its task's id.
struct Live { pid: u32, text: String, stopped: Arc<AtomicBool> }
static LIVE: Mutex<Option<HashMap<String, Live>>> = Mutex::new(None);
/// Held while a thread's file is read and written back. (Taken before manager.rs's own, never after.)
pub static KEEPING: Mutex<()> = Mutex::new(());

pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
fn live<T>(f: impl FnOnce(&mut HashMap<String, Live>) -> T) -> T { f(LIVE.lock().unwrap().get_or_insert_with(HashMap::new)) }
/// What a task has written so far.
pub fn so_far(task: &str) -> Option<String> { live(|l| l.get(task).map(|l| l.text.clone())) }

/// Each kept in its tab's folder (tabs/<key>/threads, place.rs, since 2026-12-29), moved with it.
fn tab_dir(app: &AppHandle, thread: &Value) -> Result<PathBuf, String> {
  crate::place::threads_in(app, thread["tab"].as_str().filter(|t| plain_key(t)).unwrap_or(crate::place::LOOSE))
}
pub fn file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  if !plain_key(id) { return Err("bad id".into()); }
  Ok(crate::place::threads_in(app, &crate::place::thread_tab(app, id).unwrap_or_else(|| crate::place::LOOSE.into()))?.join(format!("{id}.json")))
}
/// Every thread's file, in every tab.
pub fn every(app: &AppHandle) -> Vec<PathBuf> { crate::place::every_thread(app) }
/// A thread's file deleted.
pub fn remove(app: &AppHandle, id: &str) -> Result<(), String> {
  fs::remove_file(file(app, id)?).map_err(|e| e.to_string())?;
  crate::place::own_thread(app, id, None);
  Ok(())
}
pub fn read(app: &AppHandle, id: &str) -> Result<Value, String> {
  let mut thread: Value = serde_json::from_str(&fs::read_to_string(file(app, id)?).map_err(|_| "This thread is no longer kept on this Mac.")?).map_err(|_| "This thread’s file is damaged.")?;
  // (Those from before the manager, 2026-12-19, had no ids, and one reply after each message.)
  let mut asked = Value::Null;
  for (i, m) in thread["messages"].as_array_mut().into_iter().flatten().enumerate() {
    if m["id"].is_null() { m["id"] = format!("m{}", i + 1).into(); }
    if m["by"] == "user" { asked = m["id"].clone(); } else if m["to"].is_null() { m["to"] = json!([asked]); }
  }
  Ok(thread)
}
/// Written whole and swapped in, so a quit mid-write never leaves half a file. The user's alone.
pub fn write(app: &AppHandle, thread: &Value) -> Result<(), String> {
  let id = thread["id"].as_str().unwrap_or("");
  let was = file(app, id)?;
  let dir = tab_dir(app, thread)?;
  let path = dir.join(format!("{id}.json"));
  fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
  only_mine(&dir, 0o700);
  let part = path.with_extension("part");
  fs::write(&part, thread.to_string()).map_err(|e| e.to_string())?;
  only_mine(&part, 0o600);
  fs::rename(&part, &path).map_err(|e| e.to_string())?;
  // (Moved to another tab: out of the one it was in.)
  crate::place::own_thread(app, id, dir.parent().and_then(|t| t.file_name()).map(|t| t.to_string_lossy()).as_deref());
  if was != path && was.exists() { let _ = fs::remove_file(&was); }
  Ok(())
}
pub fn only_mine(path: &Path, mode: u32) {
  #[cfg(unix)]
  { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode)); }
  #[cfg(not(unix))]
  let _ = (path, mode);
}
/// Changes a thread, keeps it, and tells the cards showing it.
pub fn change(app: &AppHandle, id: &str, f: impl FnOnce(&mut Value)) -> Result<Value, String> {
  let thread = {
    let _keeping = KEEPING.lock().unwrap();
    let mut thread = read(app, id)?;
    f(&mut thread);
    write(app, &thread)?;
    thread
  };
  crate::manager::tell(app, &thread);
  Ok(thread)
}

/// Every thread, the one used last first: its name, its AI, when, and the last thing said.
#[tauri::command(async)]
/// (In a tab, its own, the user's choice, 2026-12-29: a tab's threads are its own.)
pub fn threads_list(app: AppHandle, webview: tauri::Webview) -> Vec<Value> {
  let files = match crate::manager::tab_with(webview.label()) {
    Ok(tab) => crate::place::threads_in(&app, &tab).ok().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json")).collect(),
    Err(_) => every(&app),
  };
  let mut all: Vec<Value> = files.into_iter()
    .filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f).ok()?).ok())
    .filter(|t| !t["suggestion"].is_object()) // (in the list of the thread it was asked for in)
    .map(|t| {
      let last = t["messages"].as_array().and_then(|m| m.iter().rev().find(|m| m["text"].as_str().is_some_and(|t| !t.is_empty()))).cloned().unwrap_or_default();
      let text: String = last["text"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
      json!({ "id": t["id"], "title": t["title"], "ai": t["ai"], "used": t["used"], "last": text, "mine": last["by"] == "user", "busy": t["messages"].as_array().is_some_and(|m| m.iter().any(crate::manager::pending)) && t["id"].as_str().is_some_and(crate::manager::under_way) })
    }).collect();
  all.sort_by_key(|t| std::cmp::Reverse(t["used"].as_u64().unwrap_or(0)));
  all
}

/// A thread's name, if it's still kept: what a link to it opens.
#[tauri::command(async)]
pub fn thread_title(app: AppHandle, id: String) -> Result<String, String> { read(&app, &id).map(|t| t["title"].as_str().filter(|t| !t.is_empty()).unwrap_or("Thread").to_string()) }

/// A thread's name until something better: the start of what was asked, at a word's end.
pub fn title(text: &str) -> String {
  let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Thread");
  if line.chars().count() <= 60 { return line.into(); }
  let cut: String = line.chars().take(60).collect();
  format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |(start, _)| start).trim_end_matches([',', '.', ';', ':']))
}

/// A task stopped, what it has written kept.
pub fn stop(task: &str) { live(|l| if let Some(one) = l.get(task) { one.stopped.store(true, Ordering::SeqCst); end(one.pid); }); }
/// As the app closes: every AI still running ended.
pub fn end_all() { live(|l| for one in l.values() { one.stopped.store(true, Ordering::SeqCst); end(one.pid); }); }
/// Which programs are at work, kept on disk, so that if the app's ended before it can end them (a
/// crash, or a force quit) the next one does: they'd go on using the user's plan for nobody.
fn note_running(app: &AppHandle) {
  let Some(file) = space_dir(app).map(|d| d.join("ai/running")) else { return };
  let pids: Vec<String> = live(|l| l.values().filter(|o| o.pid > 1).map(|o| o.pid.to_string()).collect());
  let _ = fs::write(file, pids.join("\n"));
}
pub fn end_left_behind(app: &AppHandle) { if let Some(dir) = space_dir(app) { end_left_in(&dir.join("ai")); } }
/// Those its AIs' folder (`dir`) says.
pub fn end_left_in(dir: &Path) {
  for pid in fs::read_to_string(dir.join("running")).unwrap_or_default().lines().filter_map(|l| l.parse::<u32>().ok()) {
    // (Still ours, and not some other program given its number since: it works in our folder.)
    let at = Command::new("/usr/sbin/lsof").args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    if at.contains(&*dir.to_string_lossy()) { eprintln!("threads: ended {pid}, left behind"); end(pid); }
  }
  let _ = fs::remove_file(dir.join("running"));
}
/// Ends a program and what it started (it leads a group of its own).
fn end(pid: u32) {
  #[cfg(unix)]
  if pid > 1 { unsafe { libc::kill(-(pid as i32), libc::SIGKILL); } }
  #[cfg(not(unix))]
  let _ = pid;
}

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

/// An AI's program, ready to be given arguments, if it's on this Mac: for connecting it to the app's
/// MCP server (connect.rs).
pub fn command_of(ai: &str) -> Option<Command> {
  let program = program(ai)?;
  let mut c = bare(&program.run[0]);
  c.args(&program.run[1..]).stdin(Stdio::null());
  Some(c)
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

/// What's asked of an AI's program: by which task, of which AI, told what of itself, then what's
/// asked; the form its answer must take, if it must; how long it may say nothing; and who hears each
/// piece as it's written.
pub struct Ask<'a> { pub task: &'a str, pub ai: &'a str, pub about: &'a str, pub prompt: &'a str, pub form: Option<&'a Value>, pub quiet: Duration, pub piece: &'a dyn Fn(&str), pub hands: Option<&'a Hands<'a>>, pub doing: &'a dyn Fn(Doing) }
/// What it's doing as it goes, said as it happens (the user's ask, 2026-12-28: not only "thinking"
/// for minutes): a tool of ours begun, what's come of what it's given so far (its input, a piece at
/// a time: a card's parts, as they're written), and that tool done.
pub enum Doing<'a> { Using(&'a str, &'a str), Used }
/// Tools of ours it may use (each a name, a description and its inputSchema), and what does them.
pub struct Hands<'a> { pub tools: Vec<Value>, pub call: &'a dyn Fn(&str, &Value) -> Result<Vec<Part>, String> }
/// What a tool gives back: words, or a picture (a JPEG, as base64).
pub enum Part { Text(String), Picture(String) }
/// What Claude Code knows our tools by.
const OURS: &str = "mcp__openp41ge__";
/// What came of it: all it wrote, whether it was stopped, and what went wrong if anything did.
pub struct Said { pub text: String, pub stopped: bool, pub problem: Option<String> }

/// A task about to be asked: it can be stopped from now on.
pub fn ready(task: &str) { live(|l| { l.entry(task.into()).or_insert_with(|| Live { pid: 0, text: String::new(), stopped: Arc::default() }); }); }
/// One that isn't to be asked after all.
pub fn drop(task: &str) { live(|l| l.remove(task)); }
pub fn is_stopped(task: &str) -> bool { live(|l| l.get(task).is_none_or(|l| l.stopped.load(Ordering::SeqCst))) }
/// Asks an AI, and waits for all of its answer.
pub fn ask(app: &AppHandle, what: &Ask) -> Said {
  ready(what.task);
  let done = run(app, what);
  let one = live(|l| l.remove(what.task));
  note_running(app);
  let (text, stopped) = one.map(|l| (l.text.trim().to_string(), l.stopped.load(Ordering::SeqCst))).unwrap_or_default();
  let problem = match done { Err(e) if !stopped => Some(e), Ok(()) if text.is_empty() && !stopped => Some("It answered with nothing.".into()), _ => None };
  Said { text, stopped, problem }
}
fn run(app: &AppHandle, what: &Ask) -> Result<(), String> {
  let Ask { task: id, ai, form, .. } = *what;
  let (_, name) = named(ai);
  let program = program(ai).ok_or_else(|| format!("{name} isn’t on this Mac."))?;
  let home = PathBuf::from(std::env::var_os("HOME").ok_or("no home folder")?);
  let place = space_dir(app).ok_or("no data folder")?.join("ai");
  // (Its folder to work in, always the same one, as Claude Code notes each it's been used in.)
  let work = place.join(format!("{ai}-work"));
  fs::create_dir_all(&work).map_err(|e| e.to_string())?;
  only_mine(&place, 0o700);
  let (rules, args, extra): (String, Vec<String>, Vec<(&str, PathBuf)>) = if ai == "claude" {
    let reads = [home.join("Library/Keychains"), home.join(".claude/.credentials.json")];
    let args = ["-p", "--tools", "", "--strict-mcp-config", "--setting-sources", "", "--disable-slash-commands", "--no-session-persistence", "--system-prompt", what.about, "--output-format", "stream-json", "--include-partial-messages", "--verbose"];
    let mut args = args.map(String::from).to_vec();
    // (The manager's: deciding is light work, so on the quicker model, which uses less of the user's plan.)
    if let Some(form) = form { args.extend(["--model".into(), "sonnet".into(), "--json-schema".into(), form.to_string()]); }
    if let Some(hands) = what.hands {
      let names: Vec<String> = hands.tools.iter().map(|t| format!("{OURS}{}", t["name"].as_str().unwrap_or(""))).collect();
      args.extend(["--input-format".into(), "stream-json".into(), "--mcp-config".into(), json!({ "mcpServers": { "openp41ge": { "type": "sdk", "name": "openp41ge" } } }).to_string(), "--allowedTools".into(), names.join(",")]);
    }
    (rules(&program, &reads, &[work.clone()], &[home.join(".claude.json")], &["/usr/bin/security"])?, args, vec![("CLAUDE_CODE_TMPDIR", work.clone()), ("MAX_MCP_OUTPUT_TOKENS", "100000".into())])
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
  note_running(app);
  // What it says went wrong, kept for saying why if nothing better does.
  let errors = child.stderr.take().map(|e| std::thread::spawn(move || BufReader::new(e).lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).fold(Vec::new(), |mut all: Vec<String>, l| { if all.len() > 20 { all.remove(0); } all.push(l); all })));
  // Nothing heard from it for a long while: ended, rather than left at it for good.
  let heard = Arc::new(Mutex::new(Instant::now()));
  let (watch, done, silent) = (heard.clone(), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
  let quiet = what.quiet;
  { let (done, silent) = (done.clone(), silent.clone());
    std::thread::spawn(move || while !done.load(Ordering::SeqCst) {
      std::thread::sleep(Duration::from_secs(1));
      if watch.lock().unwrap().elapsed() > quiet && !done.load(Ordering::SeqCst) { silent.store(true, Ordering::SeqCst); end(pid); break; }
    }); }
  let piece = |text: &str| {
    live(|l| if let Some(one) = l.get_mut(id) { one.text.push_str(text); });
    (what.piece)(text);
  };
  let said = if ai == "claude" { claude(&mut child, what, &heard, &piece) } else { codex(&mut child, what, &work, &heard, &piece) };
  done.store(true, Ordering::SeqCst);
  end(pid);
  let _ = child.wait();
  let errors = errors.and_then(|e| e.join().ok()).unwrap_or_default();
  if silent.load(Ordering::SeqCst) { return Err({ let s = quiet.as_secs(); format!("Nothing was heard from {name} for {}. This Mac may be offline, or the service busy.", if s < 120 { format!("{s} seconds") } else { format!("{} minutes", s / 60) }) }); }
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
  Ok(BufReader::new(out).lines().map_while(Result::ok).filter_map(move |l| {
    let said: Value = serde_json::from_str(&l).ok()?;
    // (Trying again to reach its maker isn't being heard from: Claude Code says so for minutes on end.)
    if said["type"] != "system" && said["method"] != "error" { *heard.lock().unwrap() = Instant::now(); }
    Some(said)
  }))
}
fn claude(child: &mut Child, what: &Ask, heard: &Heard, piece: &dyn Fn(&str)) -> Result<(), String> {
  let formed = what.form.is_some();
  // (Given on its input, not as it's started, which other programs on the Mac could read.)
  let mut to = child.stdin.take().ok_or("no input")?;
  let mut open = None; // (its input, kept open while it may ask for our tools)
  if what.hands.is_some() {
    for m in [json!({ "type": "control_request", "request_id": "start", "request": { "subtype": "initialize", "sdkMcpServers": ["openp41ge"] } }), json!({ "type": "user", "message": { "role": "user", "content": what.prompt }, "parent_tool_use_id": null, "session_id": "" })] { writeln!(to, "{m}").map_err(|_| String::new())?; }
    to.flush().map_err(|_| String::new())?;
    open = Some(to);
  } else { to.write_all(what.prompt.as_bytes()).map_err(|_| String::new())?; std::mem::drop(to); }
  let given = |t: &Value| what.hands.is_some_and(|h| t.as_str().and_then(|t| t.strip_prefix(OURS)).is_some_and(|t| h.tools.iter().any(|o| o["name"] == t)));
  let mut wrote = false;
  // (Our tools' calls being written, by their place in the message: name and input so far.)
  let mut using: std::collections::HashMap<u64, (String, String)> = std::collections::HashMap::new();
  for m in said(child, heard)? {
    match m["type"].as_str() {
      Some("system") if m["subtype"] == "init" => {
        // (Its way of answering in a form is a tool of its own, which does nothing else.)
        let other = |k: &str, known: &dyn Fn(&Value) -> bool| m[k].as_array().is_none_or(|a| a.iter().any(|t| !known(t)));
        if other("tools", &|t| (formed && t == "StructuredOutput") || given(t)) || other("mcp_servers", &|s| what.hands.is_some() && s["name"] == "openp41ge") { return Err("This version of Claude Code came with tools openp41ge hasn’t checked, so it wasn’t used.".into()); }
      }
      Some("stream_event") if !formed => {
        // (What it writes between using tools: paragraphs.)
        if wrote && m["event"]["type"] == "content_block_start" && m["event"]["content_block"]["type"] == "text" { piece("\n\n"); }
        if let Some(text) = m["event"]["delta"]["text"].as_str() { wrote = true; piece(text) }
        let (e, at) = (&m["event"], m["event"]["index"].as_u64().unwrap_or(0));
        if e["type"] == "content_block_start" && e["content_block"]["type"] == "tool_use" {
          if let Some(name) = e["content_block"]["name"].as_str().and_then(|n| n.strip_prefix(OURS)) { using.insert(at, (name.to_string(), String::new())); (what.doing)(Doing::Using(name, "")); }
        }
        if let (Some(more), Some((name, so_far))) = (e["delta"]["partial_json"].as_str(), using.get_mut(&at)) { so_far.push_str(more); (what.doing)(Doing::Using(name, so_far)); }
        if e["type"] == "content_block_stop" { using.remove(&at); }
      }
      Some("control_request") => {
        let (Some(to), Some(hands)) = (open.as_mut(), what.hands) else { return Err(String::new()) };
        let (asked, id) = (&m["request"], &m["request_id"]);
        let reply = if asked["subtype"] == "mcp_message" && asked["server_name"] == "openp41ge" { json!({ "subtype": "success", "request_id": id, "response": { "mcp_response": tool_server(hands, &asked["message"]) } }) }
          else { json!({ "subtype": "error", "request_id": id, "error": "not allowed" }) };
        writeln!(to, "{}", json!({ "type": "control_response", "response": reply })).and_then(|_| to.flush()).map_err(|_| String::new())?;
        if asked["message"]["method"] == "tools/call" { (what.doing)(Doing::Used); }
        *heard.lock().unwrap() = Instant::now();
      }
      Some("result") => {
        if m["is_error"] == true { return Err(plainly(m["result"].as_str().unwrap_or(""), "Claude")); }
        if formed { piece(&m["structured_output"].to_string()); }
        return Ok(());
      }
      _ => {}
    }
  }
  Err(String::new())
}
/// Our tools as Claude Code asks for them: a server of the Model Context Protocol, over its pipe.
fn tool_server(hands: &Hands, asked: &Value) -> Value {
  let done = match asked["method"].as_str() {
    Some("initialize") => json!({ "protocolVersion": asked["params"]["protocolVersion"], "capabilities": { "tools": {} }, "serverInfo": { "name": "openp41ge", "version": env!("CARGO_PKG_VERSION") } }),
    Some("tools/list") => json!({ "tools": hands.tools }),
    Some("tools/call") => match (hands.call)(asked["params"]["name"].as_str().unwrap_or(""), &asked["params"]["arguments"]) {
      Ok(parts) => json!({ "content": parts.iter().map(|p| match p { Part::Text(t) => json!({ "type": "text", "text": t }), Part::Picture(data) => json!({ "type": "image", "data": data, "mimeType": "image/jpeg" }) }).collect::<Vec<_>>() }),
      Err(why) => json!({ "isError": true, "content": [{ "type": "text", "text": why }] }),
    },
    Some("ping") | Some("notifications/initialized") | Some("notifications/cancelled") => json!({}),
    _ => return json!({ "jsonrpc": "2.0", "id": asked["id"], "error": { "code": -32601, "message": "no such method" } }),
  };
  json!({ "jsonrpc": "2.0", "id": asked["id"], "result": done })
}
fn codex(child: &mut Child, what: &Ask, work: &Path, heard: &Heard, piece: &dyn Fn(&str)) -> Result<(), String> {
  let mut to = child.stdin.take().ok_or("no input")?;
  let mut send = |m: Value| writeln!(to, "{m}").and_then(|_| to.flush()).map_err(|_| String::new());
  send(json!({ "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "openp41ge", "title": "openp41ge", "version": env!("CARGO_PKG_VERSION") }, "capabilities": { "experimentalApi": what.hands.is_some() } } }))?;
  let (mut item, mut aside, mut problem, mut pictures) = (None::<String>, None::<String>, String::new(), 100);
  for m in said(child, heard)? {
    if let Some(n) = m["id"].as_u64().filter(|_| m.get("method").is_none()) {
      if let Some(e) = m["error"]["message"].as_str() { return Err(plainly(e, "ChatGPT")); }
      match n {
        1 => { send(json!({ "method": "initialized" }))?; send(json!({ "id": 2, "method": "model/list", "params": {} }))?; }
        2 => {
          let model = m["result"]["data"].as_array().and_then(|all| all.iter().find(|o| o["isDefault"] == true).or(all.first())).map(|o| o["id"].clone());
          let mut params = json!({ "ephemeral": true, "cwd": work, "approvalPolicy": "never", "sandbox": "read-only", "developerInstructions": what.about });
          if let Some(model) = model { params["model"] = model; }
          if let Some(hands) = what.hands { params["dynamicTools"] = hands.tools.iter().map(|t| { let mut t = t.clone(); t["type"] = "function".into(); t }).collect::<Vec<_>>().into(); }
          send(json!({ "id": 3, "method": "thread/start", "params": params }))?;
        }
        3 => {
          let mut params = json!({ "threadId": m["result"]["thread"]["id"], "input": [{ "type": "text", "text": what.prompt }] });
          if let Some(form) = what.form { params["outputSchema"] = form.clone(); params["effort"] = "low".into(); }
          send(json!({ "id": 4, "method": "turn/start", "params": params }))?
        }
        _ => {}
      }
      continue;
    }
    let p = &m["params"];
    match m["method"].as_str() {
      Some("item/agentMessage/delta") => {
        // (More than one message in a reply: a paragraph apart. Not those saying what it's about to do.)
        let of = p["itemId"].as_str().map(String::from);
        if of.is_some() && of == aside { continue; }
        if item.is_some() && item != of { piece("\n\n"); }
        item = of;
        piece(p["delta"].as_str().unwrap_or(""));
      }
      Some("item/started") => {
        let kind = p["item"]["type"].as_str().unwrap_or("");
        if kind == "agentMessage" && p["item"]["phase"] == "commentary" { aside = p["item"]["id"].as_str().map(String::from); }
        // (Codex's own way to ask what its servers offer. It has none, so it's told nothing.)
        if kind == "mcpToolCall" && p["item"]["server"] == "codex" && p["item"]["tool"].as_str().is_some_and(|t| t.starts_with("list_mcp_resource")) { continue; }
        if !(kind == "dynamicToolCall" && what.hands.is_some()) && !["userMessage", "agentMessage", "reasoning", "plan", "contextCompaction"].contains(&kind) { return Err(format!("ChatGPT tried to use a tool ({kind}), which threads don’t have, so it was stopped.")); }
      }
      Some("error") if p["willRetry"] != true => problem = p["error"]["message"].as_str().unwrap_or("").into(),
      Some("turn/completed") => {
        if p["turn"]["status"] == "completed" { return Ok(()); }
        let said = p["turn"]["error"]["message"].as_str().unwrap_or(&problem);
        return Err(plainly(said, "ChatGPT"));
      }
      // One of our tools: done, and answered.
      Some("item/tool/call") if what.hands.is_some() => {
        let done = what.hands.map(|h| (h.call)(p["tool"].as_str().unwrap_or(""), &p["arguments"])).unwrap_or(Err(String::new()));
        // A picture goes in as a message, ahead of the tool's answer: its models call tools from a
        // program of their own, which drops pictures, and they'd then make up what's in them.
        let picture = done.as_ref().is_ok_and(|parts| parts.iter().any(|o| matches!(o, Part::Picture(_))));
        if let (true, Ok(parts)) = (picture, &done) {
          let input: Vec<Value> = parts.iter().map(|o| match o { Part::Text(t) => json!({ "type": "text", "text": t }), Part::Picture(data) => json!({ "type": "image", "url": format!("data:image/jpeg;base64,{data}") }) }).collect();
          pictures += 1;
          send(json!({ "id": pictures, "method": "turn/steer", "params": { "threadId": p["threadId"], "expectedTurnId": p["turnId"], "input": input } }))?;
        }
        let words = |t: &str| json!({ "type": "inputText", "text": t });
        let parts: Vec<Value> = match &done {
          Ok(_) if picture => vec![words("The picture is in the message that follows this.")],
          Ok(parts) => parts.iter().filter_map(|o| match o { Part::Text(t) => Some(words(t)), Part::Picture(_) => None }).collect(),
          Err(why) => vec![words(why)],
        };
        send(json!({ "id": m["id"], "result": { "success": done.is_ok(), "contentItems": parts } }))?;
        *heard.lock().unwrap() = Instant::now();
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
