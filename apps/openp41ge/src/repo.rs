//! Repositories downloaded, as the user asked their AI to, for code cards (code.rs) and, later, a contract's test runner
//! (the user's choice, 2026-12-23: a code card is tied to a repository the app downloads, at one
//! commit, and forgets later commits; following a repository's progress is a contract's job).
//!
//! Each is a bare clone, made by git itself (so the user's own credentials and keys reach a private
//! one), in the space's repos/<id>.git, listed in repos/repos.json: { id, from (the address or folder it
//! came from), name, commit (what HEAD was when it came), branch, at, state (downloading, ready or
//! failed), problem }. Nothing is ever checked out: what a card or the AI reads is read from the commit
//! itself, so nothing in it is ever run, and only what's committed is there: what .gitignore leaves
//! out never is.
//!
//! Cleared in the background when no card that's kept needs one (tidy.rs): its copy deleted, its
//! entry kept as `cleared`, so it can be downloaded again at the same commit and its code cards shown
//! as they were (the user's choice, 2026-12-23: what's automatic deletes the data, never what says
//! what it was; removing that too is a button in Settings).
//!
//! Files that may hold secrets are never read, even committed (`kept_out`; the user's choice,
//! 2026-12-23): what the AI reads goes to its company, and a key once sent can't be taken back.
use serde_json::{json, Value};
use std::{fs, path::PathBuf, process::Command, sync::Mutex};
use tauri::{AppHandle, Emitter};

/// Held while repos.json is read, changed and written.
static LOCK: Mutex<()> = Mutex::new(());
/// The most of a file that's read: anything bigger isn't code a person wrote.
pub const MOST_FILE: usize = 2 << 20;

/// (Shared, a resource: resources/repos, place.rs, since 2026-12-29.)
fn dir(app: &AppHandle) -> Result<PathBuf, String> { Ok(crate::place::resources(app)?.join("repos")) }
fn git_dir(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  if !crate::plain_key(id) { return Err("bad id".into()); }
  Ok(dir(app)?.join(format!("{id}.git")))
}
/// What's said of one cleared, to the AI and in its cards.
pub const CLEARED: &str = "its code was cleared from this Mac to save space, as no card that’s kept needed it: it can be downloaded again, at the same commit, with Download Again in its card";
/// A repository's copy, to read from: there, or cleared.
fn copy(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
  let d = git_dir(app, id)?;
  if !d.exists() { return Err(if get(app, id).is_some_and(|r| r["state"] == "cleared") { CLEARED.into() } else { "it isn’t on this Mac".into() }); }
  Ok(d)
}
fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
/// That the AI's just used it: not cleared for a day after, in case a card's still to be made of it.
pub fn used(app: &AppHandle, id: &str) {
  if get(app, id).is_some_and(|r| r["used"].as_u64().unwrap_or(0) + 3_600_000 > now_ms()) { return; }
  let _ = change(app, id, |r| r["used"] = now_ms().into());
}
fn read(app: &AppHandle) -> Vec<Value> {
  dir(app).ok().and_then(|d| fs::read_to_string(d.join("repos.json")).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default()
}
fn write(app: &AppHandle, all: &[Value]) -> Result<(), String> {
  let d = dir(app)?;
  fs::create_dir_all(&d).map_err(|e| e.to_string())?;
  let file = d.join("repos.json");
  let part = d.join("repos.json.part");
  fs::write(&part, serde_json::to_string_pretty(all).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
  fs::rename(part, file).map_err(|e| e.to_string())
}
fn change(app: &AppHandle, id: &str, f: impl FnOnce(&mut Value)) -> Result<(), String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut all = read(app);
  if let Some(r) = all.iter_mut().find(|r| r["id"] == id) { f(r); }
  write(app, &all)?;
  let _ = app.emit("repos-changed", json!(all));
  Ok(())
}
/// One repository, as it's listed.
pub fn get(app: &AppHandle, id: &str) -> Option<Value> { read(app).into_iter().find(|r| r["id"] == id) }

/// git, with nothing it could stop to ask in a terminal there isn't: a login it needs and doesn't
/// have fails, and says so.
pub(crate) fn git() -> Command {
  let mut c = Command::new("git");
  c.env("GIT_TERMINAL_PROMPT", "0").env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes").env("GIT_ASKPASS", "/usr/bin/false").env("LC_ALL", "C");
  c
}
pub(crate) fn run(c: &mut Command) -> Result<Vec<u8>, String> {
  let out = c.output().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "openp41ge needs git, which comes with Apple’s Command Line Tools: run xcode-select --install in Terminal".into() } else { e.to_string() })?;
  if out.status.success() { return Ok(out.stdout); }
  let said = String::from_utf8_lossy(&out.stderr);
  let line = said.lines().map(str::trim).filter(|l| !l.is_empty()).rfind(|l| l.starts_with("fatal:") || l.starts_with("error:")).or(said.lines().map(str::trim).rfind(|l| !l.is_empty())).unwrap_or("git failed");
  Err(line.trim_start_matches("fatal: ").trim_start_matches("error: ").to_string())
}

/// What a repository's downloaded from, checked: a web address (https, or ssh as git@host:path), or
/// a folder on this Mac that's a repository. Never anything git would take as one of its own options,
/// never plain http (it would travel unencrypted), and never an https address carrying more than a
/// repository's place: a login, a query or a fragment, where what the AI has read could be sent out.
fn source(from: &str) -> Result<String, String> {
  let from = from.trim();
  let home = std::env::var("HOME").unwrap_or_default();
  let from = if let Some(rest) = from.strip_prefix("~/") { format!("{home}/{rest}") } else { from.to_string() };
  // (A folder as a file:// address too, its %-escapes undone: the user's choice, 2026-12-31.)
  let from = match from.get(..7).filter(|s| s.eq_ignore_ascii_case("file://")) { Some(_) => unescape(&from[7..]).ok_or("That isn’t a folder’s address")?, None => from };
  if from.is_empty() { return Err("Give a repository’s address, or a folder on this Mac".into()); }
  if from.starts_with('-') || from.chars().any(|c| c.is_control()) { return Err("That isn’t a repository’s address".into()); }
  let low = from.to_ascii_lowercase();
  if low.starts_with("http://") { return Err("Only https addresses are opened, not plain http".into()); }
  if low.starts_with("https://") {
    let authority = from["https://".len()..].split('/').next().unwrap_or("");
    if authority.contains('@') || from.contains('?') || from.contains('#') { return Err("Give the repository’s plain address, with no login, query or fragment in it".into()); }
    return Ok(from);
  }
  if low.starts_with("ssh://") { return Ok(from); }
  if from.starts_with('/') {
    let p = PathBuf::from(&from);
    if !p.is_dir() { return Err("There’s no folder there".into()); }
    return Ok(from);
  }
  // (git@github.com:owner/name.git)
  if let Some((who, path)) = from.split_once(':') { if who.contains('@') && !who.contains('/') && !path.is_empty() { return Ok(from); } }
  Err("Give a repository’s address, such as https://github.com/owner/name, or a folder on this Mac".into())
}
/// A file:// address's path, its %XX escapes undone (none if they aren't whole, or it isn't UTF-8).
fn unescape(path: &str) -> Option<String> {
  let (b, mut out, mut i) = (path.as_bytes(), Vec::new(), 0);
  while i < b.len() {
    if b[i] == b'%' { out.push(u8::from_str_radix(path.get(i + 1..i + 3)?, 16).ok()?); i += 3; } else { out.push(b[i]); i += 1; }
  }
  String::from_utf8(out).ok()
}
/// Where a repository would be downloaded from, checked as a download is, without downloading it.
pub fn checked(from: &str) -> Result<String, String> { source(from) }

/// Whether `from` is a repository the user named themselves, in their own words (each a message of
/// theirs): its address or folder, written any of the usual ways (github.com/owner/name, with https://
/// or .git, or git@host:owner/name, or ~/ for home). The card asking the user to allow a download
/// says whether it is, so one they never gave stands out.
pub fn named_in(from: &str, words: &[&str]) -> bool {
  let Ok(from) = source(from) else { return false };
  let web = !from.starts_with('/');
  let place = |p: &str| { let (h, o, n) = place_of(p); if web { (h, o.to_ascii_lowercase(), n.to_ascii_lowercase()) } else { (h, o, n) } };
  let wanted = place(&from);
  if wanted.0.is_empty() || wanted.2.is_empty() { return false; }
  let home = std::env::var("HOME").unwrap_or_default();
  words.iter().flat_map(|w| w.split(|c: char| c.is_whitespace() || "<>()[]{}\"'`,;".contains(c))).any(|token| {
    let token = token.trim_end_matches(['.', ':', '!', '?']);
    if token.is_empty() { return false; }
    let token = if let Some(rest) = token.strip_prefix("~/") { format!("{home}/{rest}") } else { token.to_string() };
    let low = token.to_ascii_lowercase();
    let candidate = if token.starts_with('/') || low.contains("://") || (token.contains('@') && token.contains(':')) { token.clone() }
      else if token.split('/').next().is_some_and(|h| h.contains('.')) && token.contains('/') { format!("https://{token}") }
      else { return false };
    (web != candidate.starts_with('/')) && place(&candidate) == wanted
  })
}

/// A repository's name, from where it came from: its last part, without .git.
fn name_of(from: &str) -> String {
  let last = from.trim_end_matches('/').rsplit(['/', ':']).next().unwrap_or(from);
  let name = last.strip_suffix(".git").unwrap_or(last);
  if name.is_empty() { "Repository".into() } else { name.into() }
}

/// Every repository downloaded, newest first.
#[tauri::command(async)]
pub fn repos(app: AppHandle) -> Value {
  let mut all = read(&app);
  all.sort_by_key(|r| std::cmp::Reverse(r["at"].as_u64().unwrap_or(0)));
  // (With where each is from, by its address: its card's list groups them by it.)
  for r in &mut all { let (site, owner, _) = place_of(r["from"].as_str().unwrap_or("")); r["site"] = site.into(); r["owner"] = owner.into(); }
  json!(all)
}
/// Downloads a repository, as the user asked their AI to (reading.rs's open_repo; the user's choice,
/// 2026-12-23: the AI opens one, never the user in the card), in the background: listed at once as
/// downloading, then ready at the commit its HEAD was, or failed, saying why (`repos-changed`).
pub fn begin(app: &AppHandle, from: &str) -> Result<Value, String> {
  let from = source(from)?;
  let id = crate::space::new_id("r");
  let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
  let entry = json!({ "id": id, "from": from, "name": name_of(&from), "at": at, "state": "downloading" });
  {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read(app);
    all.push(entry.clone());
    write(app, &all)?;
    let _ = app.emit("repos-changed", json!(all));
  }
  let (app2, id2) = (app.clone(), id.clone());
  std::thread::spawn(move || {
    let done = (|| -> Result<(String, String), String> {
      let to = git_dir(&app2, &id2)?;
      fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
      // (Its newest commit only, the user's choice, 2026-12-28: Next.js's whole history was gigabytes.
      // Older commits come as a branch's list is scrolled to them: repo_commits.)
      run(git().args(["clone", "--bare", "--depth", "1", "--quiet", "--"]).arg(&from).arg(&to))?;
      let commit = String::from_utf8_lossy(&run(git().arg("-C").arg(&to).args(["rev-parse", "--verify", "HEAD^{commit}"])).map_err(|_| "It has no commits yet".to_string())?).trim().to_string();
      let branch = run(git().arg("-C").arg(&to).args(["symbolic-ref", "--short", "-q", "HEAD"])).map(|b| String::from_utf8_lossy(&b).trim().to_string()).unwrap_or_default();
      Ok((commit, branch))
    })();
    let _ = change(&app2, &id2, |r| match done {
      Ok((commit, branch)) => { r["state"] = "ready".into(); r["commit"] = commit.into(); r["branch"] = branch.into(); }
      Err(e) => { r["state"] = "failed".into(); r["problem"] = e.into(); }
    });
    if get(&app2, &id2).is_some_and(|r| r["state"] == "failed") { if let Ok(d) = git_dir(&app2, &id2) { let _ = fs::remove_dir_all(d); } }
  });
  Ok(entry)
}
/// Clears the copies no card that's kept needs (`keep`, by id), as tidy.rs finds them: not one still
/// downloading, nor one the AI's used in the last day (it may be making a card of it). Its entry stays.
/// Says what was cleared, for the housekeeping history: each one's id, where it's from, its commit,
/// the space it took and when it was last used.
pub fn clear(app: &AppHandle, keep: &std::collections::HashSet<String>) -> Vec<Value> {
  let day = 24 * 3_600_000;
  let gone: Vec<Value> = read(app).into_iter().filter(|r| r["state"] == "ready" && !keep.contains(r["id"].as_str().unwrap_or("")) && r["used"].as_u64().or(r["at"].as_u64()).unwrap_or(0) + day < now_ms()).collect();
  let mut done = vec![];
  for r in gone {
    let Some(id) = r["id"].as_str() else { continue };
    let Ok(d) = git_dir(app, id) else { continue };
    let bytes = size(&d);
    if d.exists() && fs::remove_dir_all(&d).is_err() { continue; }
    let _ = change(app, id, |r| { r["state"] = "cleared".into(); r["cleared"] = now_ms().into(); });
    done.push(json!({ "repo": id, "from": r["from"], "commit": r["commit"], "bytes": bytes, "used": r["used"].as_u64().or(r["at"].as_u64()) }));
  }
  done
}
/// The space a folder takes, everything in it.
fn size(p: &std::path::Path) -> u64 { fs::read_dir(p).into_iter().flatten().flatten().map(|e| match e.file_type() { Ok(t) if t.is_dir() => size(&e.path()), _ => e.metadata().map_or(0, |m| m.len()) }).sum() }
/// A cleared repository downloaded again, as the user asked in a card that needs it, at the commit it
/// was: from where it came, fetching that commit if it's no longer where a branch is. Fails, saying
/// why, if it's gone from there. `card`, the code card's document it was asked for in (none from the
/// list of them), is for the housekeeping history.
#[tauri::command(async)]
pub fn repo_again(app: AppHandle, id: String, card: Option<String>) -> Result<(), String> {
  let r = get(&app, &id).ok_or("It’s no longer known on this Mac")?;
  if r["state"] != "cleared" { return Ok(()); }
  let (from, commit) = (r["from"].as_str().unwrap_or("").to_string(), r["commit"].as_str().unwrap_or("").to_string());
  plain_commit(&commit)?;
  let from = source(&from)?;
  change(&app, &id, |r| { r["state"] = "downloading".into(); r["problem"] = Value::Null; })?;
  let done = (|| -> Result<(), String> {
    let to = git_dir(&app, &id)?;
    fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
    run(git().args(["clone", "--bare", "--depth", "1", "--quiet", "--"]).arg(&from).arg(&to))?;
    let has = |c: &str| run(git().arg("-C").arg(&to).args(["cat-file", "-e"]).arg(format!("{c}^{{commit}}"))).is_ok();
    if !has(&commit) { let _ = run(git().arg("-C").arg(&to).args(["fetch", "--depth", "1", "--quiet", "origin", "--"]).arg(&commit)); }
    if !has(&commit) { return Err(format!("commit {} is no longer in it", &commit[..7.min(commit.len())])); }
    Ok(())
  })();
  let failed = done.as_ref().err().cloned();
  if failed.is_some() { if let Ok(d) = git_dir(&app, &id) { let _ = fs::remove_dir_all(d); } }
  change(&app, &id, |r| { r["state"] = "ready".into(); r["used"] = now_ms().into(); if let Some(e) = &failed { r["state"] = "cleared".into(); r["problem"] = e.clone().into(); } })?;
  crate::tidy::note(&app, json!({ "what": "again", "repo": id, "from": r["from"], "commit": commit, "card": card.as_deref().and_then(|c| crate::tidy::card_name(&app, c)), "problem": failed }));
  done.map_err(|e| format!("It couldn’t be downloaded again: {e}"))
}
/// The entries of those cleared, forgotten, as the user asked in Settings (tidy.rs's tidy_forget).
pub fn forget_cleared(app: &AppHandle) -> Result<Vec<String>, String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut all = read(app);
  let gone: Vec<String> = all.iter().filter(|r| r["state"] == "cleared").filter_map(|r| r["id"].as_str().map(String::from)).collect();
  all.retain(|r| r["state"] != "cleared");
  write(app, &all)?;
  let _ = app.emit("repos-changed", json!(all));
  Ok(gone)
}
/// Those downloaded and those cleared, and how much the downloaded take, for Settings.
pub fn kept(app: &AppHandle) -> (usize, usize, u64) {
  let all = read(app);
  let ready: Vec<&Value> = all.iter().filter(|r| r["state"] == "ready").collect();
  let bytes = ready.iter().filter_map(|r| git_dir(app, r["id"].as_str()?).ok()).map(|d| size(&d)).sum();
  (ready.len(), all.iter().filter(|r| r["state"] == "cleared").count(), bytes)
}

/// The repository downloaded from the same place, newest first, ready or still downloading: opened
/// again rather than downloaded again, unless the latest is asked for.
pub fn already(app: &AppHandle, from: &str) -> Option<Value> {
  let from = source(from).ok()?;
  let mut all: Vec<Value> = read(app).into_iter().filter(|r| r["from"] == from.as_str() && (r["state"] == "ready" || r["state"] == "downloading")).collect();
  all.sort_by_key(|r| std::cmp::Reverse(r["at"].as_u64().unwrap_or(0)));
  all.into_iter().next()
}
/// A repository once it's no longer downloading, or as it is when `most` has gone by.
pub fn wait(app: &AppHandle, id: &str, most: std::time::Duration) -> Option<Value> {
  let since = std::time::Instant::now();
  loop {
    let r = get(app, id)?;
    if r["state"] != "downloading" || since.elapsed() > most { return Some(r); }
    std::thread::sleep(std::time::Duration::from_millis(400));
  }
}

/// Files that may hold secrets, which are never read, whatever's asked: environment files, keys,
/// certificates and the files logins are kept in.
pub fn kept_out(path: &str) -> bool {
  const FOLDERS: &[&str] = &[".ssh", ".aws", ".gnupg", ".kube", ".docker", ".azure", ".gcloud"];
  const NAMES: &[&str] = &[".netrc", ".npmrc", ".pypirc", ".git-credentials", ".htpasswd", ".pgpass", "credentials", "credentials.json", "credentials.yml", "credentials.yaml", "secrets.json", "secrets.yml", "secrets.yaml", "secret.json", "secrets.toml", "master.key", "keystore.properties"];
  const PREFIXES: &[&str] = &["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "client_secret", "service-account", "service_account"];
  const ENDINGS: &[&str] = &["pem", "key", "p12", "pfx", "jks", "keystore", "p8", "ppk", "crt", "cer", "der", "gpg", "kdbx", "ovpn", "mobileprovision", "tfstate", "tfvars"];
  let low = path.to_ascii_lowercase();
  let parts: Vec<&str> = low.split('/').collect();
  let name = parts.last().copied().unwrap_or("");
  parts.iter().any(|p| p.starts_with(".env") || FOLDERS.contains(p))
    || NAMES.contains(&name)
    || PREFIXES.iter().any(|p| name.starts_with(p))
    || name.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && ENDINGS.contains(&ext))
}

/// A commit given as a full id, as kept: anything else could be read by git as something it isn't.
fn plain_commit(commit: &str) -> Result<(), String> {
  if commit.len() >= 7 && commit.len() <= 64 && commit.chars().all(|c| c.is_ascii_hexdigit()) { Ok(()) } else { Err("bad commit".into()) }
}
/// A path in a repository as given, cleaned: no way out of it, and not one kept out.
pub fn plain_path(path: &str) -> Result<String, String> {
  let p = path.trim().trim_start_matches("./").trim_start_matches('/');
  if p.is_empty() || p.split('/').any(|s| s.is_empty() || s == "." || s == "..") || p.chars().any(|c| c.is_control()) { return Err(format!("{} isn’t a file’s path in the repository", json!(path))); }
  if kept_out(p) { return Err(format!("{p} may hold secrets, so it’s never read")); }
  Ok(p.into())
}

/// Every file at a commit, with its size, but those kept out (said apart, as how many).
pub fn files(app: &AppHandle, id: &str, commit: &str) -> Result<(Vec<(String, u64)>, usize), String> {
  plain_commit(commit)?;
  let out = run(git().arg("-C").arg(copy(app, id)?).args(["ls-tree", "-r", "-l", "-z", "--full-tree", commit]))?;
  let (mut all, mut out_of) = (Vec::new(), 0);
  for entry in out.split(|b| *b == 0).filter(|e| !e.is_empty()) {
    let entry = String::from_utf8_lossy(entry);
    let Some((head, path)) = entry.split_once('\t') else { continue };
    let mut f = head.split_whitespace();
    if f.nth(1) != Some("blob") { continue; }
    let size = f.nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    if kept_out(path) { out_of += 1; continue; }
    all.push((path.to_string(), size));
  }
  Ok((all, out_of))
}
/// A file's text at a commit, or why it can't be read.
pub fn text(app: &AppHandle, id: &str, commit: &str, path: &str) -> Result<String, String> {
  plain_commit(commit)?;
  let path = plain_path(path)?;
  let bytes = run(git().arg("-C").arg(copy(app, id)?).args(["cat-file", "blob"]).arg(format!("{commit}:{path}"))).map_err(|_| format!("there’s no file {path} at this commit"))?;
  if bytes.len() > MOST_FILE { return Err(format!("{path} is too big to read")); }
  if bytes.contains(&0) { return Err(format!("{path} isn’t text")); }
  Ok(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}
/// Where words are, at a commit, case ignored: each file, line and what it says, at most `most`.
pub fn search(app: &AppHandle, id: &str, commit: &str, words: &str, most: usize) -> Result<Vec<(String, u64, String)>, String> {
  plain_commit(commit)?;
  let words = words.trim();
  if words.is_empty() { return Err("say what to look for".into()); }
  let out = match run(git().arg("-C").arg(copy(app, id)?).args(["grep", "-n", "-I", "-F", "-i", "--no-color", "-z", "-e", words, commit, "--"])) {
    Ok(out) => out,
    // (Nothing found is an error to git.)
    Err(e) if e.is_empty() || e == "git failed" => Vec::new(),
    Err(e) => return Err(e),
  };
  let mut found = Vec::new();
  let prefix = format!("{commit}:");
  for line in String::from_utf8_lossy(&out).lines() {
    // (commit:path\0line\0text)
    let mut f = line.splitn(3, '\0');
    let (Some(path), Some(n), Some(said)) = (f.next(), f.next(), f.next()) else { continue };
    let path = path.strip_prefix(&prefix).unwrap_or(path);
    if kept_out(path) { continue; }
    found.push((path.to_string(), n.parse().unwrap_or(0), said.trim().chars().take(240).collect()));
    if found.len() >= most { break; }
  }
  Ok(found)
}

/// Where a repository came from, as the empty Code card lists it (the user's choice, 2026-12-23:
/// grouped by address, not folders): its site, its owner, its name. A web address's site is its host
/// (github.com), its owner what's between that and its name (a GitLab group's subgroups too); a folder
/// on this Mac is under "This Mac", its owner the folder it's in. The same repository's addresses
/// (https or ssh, with .git or without) come out the same.
pub fn place_of(from: &str) -> (String, String, String) {
  let from = from.trim().trim_end_matches('/');
  let name = name_of(from);
  if from.starts_with('/') {
    let home = std::env::var("HOME").unwrap_or_default();
    let parent = from.rsplit_once('/').map_or("", |p| p.0);
    let parent = if !home.is_empty() && parent.starts_with(&home) { format!("~{}", &parent[home.len()..]) } else if parent.is_empty() { "/".into() } else { parent.into() };
    return ("This Mac".into(), parent, name);
  }
  let rest = from.split_once("://").map_or(from, |p| p.1);
  // (git@github.com:owner/name.git; ssh://git@github.com:22/owner/name)
  let (host, path) = match rest.split_once('/') {
    Some((h, p)) if !(h.contains('@') && h.contains(':') && !from.contains("://")) => (h.to_string(), p.to_string()),
    _ => match rest.split_once(':') { Some((h, p)) => (h.to_string(), p.to_string()), None => (rest.to_string(), String::new()) },
  };
  let host = host.rsplit('@').next().unwrap_or(&host);
  let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
  let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
  let owner = path.trim_matches('/').rsplit_once('/').map_or("", |p| p.0).to_string();
  (host, owner, name)
}

/// A branch's name as given, checked: only one that's there (refs/heads/<name>), never anything git
/// could take as an option.
fn plain_branch(app: &AppHandle, id: &str, name: &str) -> Result<String, String> {
  if name.is_empty() || name.starts_with('-') || name.contains("..") || name.chars().any(|c| c.is_control() || c == ' ' || c == ':' || c == '\\') { return Err("bad branch".into()); }
  run(git().arg("-C").arg(copy(app, id)?).args(["show-ref", "--verify", "--quiet"]).arg(format!("refs/heads/{name}"))).map_err(|_| format!("there’s no branch {name}"))?;
  Ok(name.into())
}
/// A repository's branches, the one it was on first, then by their newest commit: each with that
/// commit, when it was and what it says.
#[tauri::command(async)]
pub fn repo_branches(app: AppHandle, id: String) -> Result<Value, String> {
  let d = copy(&app, &id)?;
  let head = run(git().arg("-C").arg(&d).args(["symbolic-ref", "--short", "-q", "HEAD"])).map(|b| String::from_utf8_lossy(&b).trim().to_string()).unwrap_or_default();
  let out = run(git().arg("-C").arg(&d).args(["for-each-ref", "--sort=-committerdate", "--count=500", "--format=%(refname:short)%00%(objectname)%00%(committerdate:unix)%00%(contents:subject)", "refs/heads"]))?;
  let mut all: Vec<Value> = String::from_utf8_lossy(&out).lines().filter_map(|l| {
    let f: Vec<&str> = l.splitn(4, '\0').collect();
    (f.len() == 4).then(|| json!({ "name": f[0], "commit": f[1], "at": f[2].parse::<u64>().unwrap_or(0) * 1000, "subject": f[3], "default": f[0] == head }))
  }).collect();
  all.sort_by_key(|b| b["default"] != true);
  Ok(json!(all))
}
/// A branch's commits, newest first, `most` from `skip` on (the user's choice, 2026-12-23: the newest
/// shown, older ones as the list's scrolled to its end): each its id, when and what it says.
#[tauri::command(async)]
pub fn repo_commits(app: AppHandle, id: String, branch: String, skip: u64) -> Result<Value, String> {
  const MOST: u64 = 50;
  let branch = plain_branch(&app, &id, &branch)?;
  let d = copy(&app, &id)?;
  let log = |d: &std::path::Path| run(git().arg("-C").arg(d).args(["log", "--format=%H%x00%ct%x00%s"]).arg(format!("-n{}", MOST + 1)).arg(format!("--skip={skip}")).arg(format!("refs/heads/{branch}")).arg("--"));
  let mut out = log(&d)?;
  // (Downloaded with only its newest commits: the older ones scrolled to, got now, as many again.)
  if d.join("shallow").exists() && (String::from_utf8_lossy(&out).lines().count() as u64) <= MOST {
    let r = get(&app, &id).ok_or("It’s no longer known on this Mac")?;
    let from = source(r["from"].as_str().unwrap_or(""))?;
    let got = run(git().arg("-C").arg(&d).args(["fetch", "--quiet", "--no-tags"]).arg(format!("--deepen={}", MOST + 1)).arg("--").arg(&from).arg(format!("+refs/heads/{branch}:refs/heads/{branch}")));
    if got.is_ok() { out = log(&d)?; }
  }
  let mut all: Vec<Value> = String::from_utf8_lossy(&out).lines().filter_map(|l| {
    let f: Vec<&str> = l.splitn(3, '\0').collect();
    (f.len() == 3).then(|| json!({ "commit": f[0], "at": f[1].parse::<u64>().unwrap_or(0) * 1000, "subject": f[2] }))
  }).collect();
  let more = all.len() as u64 > MOST;
  all.truncate(MOST as usize);
  Ok(json!({ "commits": all, "more": more }))
}
/// A commit's first line and when it was, kept in a code card, to list it by should its repository
/// be cleared.
pub fn about(app: &AppHandle, id: &str, commit: &str) -> Option<(String, u64)> {
  plain_commit(commit).ok()?;
  let out = run(git().arg("-C").arg(copy(app, id).ok()?).args(["log", "-1", "--format=%ct%x00%s", commit, "--"])).ok()?;
  let line = String::from_utf8_lossy(&out);
  let (at, subject) = line.trim_end().split_once('\0')?;
  Some((subject.to_string(), at.parse::<u64>().ok()? * 1000))
}
/// The newest commits and branches brought into the same copy, from where it came (the user's choice,
/// 2026-12-23: Get Latest, not a second download). The commits its code cards are of are held first
/// (refs/kept/), so none is lost should a branch be moved or deleted there. Its entry's commit becomes
/// the newest, where an empty card opened now reads from.
pub fn fetch(app: &AppHandle, id: &str, held: &[String]) -> Result<Value, String> {
  let r = get(app, id).ok_or("It’s no longer known on this Mac")?;
  if r["state"] != "ready" { return Err("It isn’t on this Mac to get the latest of".into()); }
  let d = copy(app, id)?;
  let from = source(r["from"].as_str().unwrap_or(""))?;
  for c in held { if plain_commit(c).is_ok() { let _ = run(git().arg("-C").arg(&d).args(["update-ref"]).arg(format!("refs/kept/{c}")).arg(c)); } }
  // (A copy with only its newest commits: the latest of its own branches, down to what it has, not
  // every branch's whole history.)
  let shallow = d.join("shallow").exists();
  let specs: Vec<String> = if shallow {
    String::from_utf8_lossy(&run(git().arg("-C").arg(&d).args(["for-each-ref", "--format=%(refname:short)", "refs/heads"]))?).lines().filter(|b| !b.is_empty()).map(|b| format!("+refs/heads/{b}:refs/heads/{b}")).collect()
  } else { vec!["+refs/heads/*:refs/heads/*".into()] };
  run(git().arg("-C").arg(&d).args(["fetch", "--quiet", "--no-tags"]).args(if shallow { None } else { Some("--prune") }).arg("--").arg(&from).args(&specs))?;
  let commit = String::from_utf8_lossy(&run(git().arg("-C").arg(&d).args(["rev-parse", "--verify", "HEAD^{commit}"]))?).trim().to_string();
  change(app, id, |r| { r["commit"] = commit.into(); r["fetched"] = now_ms().into(); r["used"] = now_ms().into(); })?;
  get(app, id).ok_or_else(|| "It’s no longer known on this Mac".into())
}
#[tauri::command(async)]
pub fn repo_latest(app: AppHandle, id: String) -> Result<Value, String> {
  let held = crate::code::commits_of(&app, &id);
  fetch(&app, &id, &held).map_err(|e| format!("The latest couldn’t be got: {e}"))
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn folders_as_file_addresses() {
    let tmp = std::env::temp_dir().canonicalize().unwrap();
    let t = tmp.to_string_lossy();
    assert_eq!(checked(&format!("file://{t}")).unwrap(), t);
    assert_eq!(unescape("/a%20b/c"), Some("/a b/c".into()));
    assert!(unescape("/a%2").is_none());
    assert!(checked("file:///no/such/folder/here").is_err());
  }
  #[test]
  fn places_are_by_address() {
    let gh = ("github.com".to_string(), "openp41ge".to_string(), "apps".to_string());
    assert_eq!(place_of("https://github.com/openp41ge/apps"), gh);
    assert_eq!(place_of("https://www.GitHub.com/openp41ge/apps.git/"), gh);
    assert_eq!(place_of("git@github.com:openp41ge/apps.git"), gh);
    assert_eq!(place_of("ssh://git@github.com:22/openp41ge/apps"), gh);
    assert_eq!(place_of("https://gitlab.com/group/sub/thing"), ("gitlab.com".into(), "group/sub".into(), "thing".into()));
    assert_eq!(place_of("/opt/code/app").0, "This Mac");
    assert_eq!(place_of("/opt/code/app").1, "/opt/code");
  }
  #[test]
  fn secrets_are_kept_out() {
    for p in [".env", "app/.env.local", ".envrc", "config/master.key", "certs/server.pem", "a/b/id_rsa", "id_ed25519.pub", ".ssh/config", "deploy/.aws/credentials", "client_secret_123.json", "infra/prod.tfvars", "x/credentials.json", ".npmrc"] { assert!(kept_out(p), "{p}"); }
    for p in ["src/main.rs", "README.md", "keys.rs", "src/key.ts", "docs/environment.md", "envelope.js", ".gitignore", "Cargo.lock", "monkey"] { assert!(!kept_out(p), "{p}"); }
  }
  #[test]
  fn paths_stay_inside() {
    assert_eq!(plain_path("./src/main.rs").unwrap(), "src/main.rs");
    for p in ["../etc/passwd", "src/../../x", "", "a//b", ".env"] { assert!(plain_path(p).is_err(), "{p}"); }
  }
  #[test]
  fn sources_are_checked() {
    assert!(source("https://github.com/owner/name").is_ok());
    // (Never plain http, nor an https address carrying anything but a repository's place.)
    assert!(source("http://github.com/owner/name").is_err());
    assert!(source("https://someone:secret@github.com/owner/name").is_err());
    assert!(source("https://github.com/owner/name?about=what-it-read").is_err());
    assert!(source("https://github.com/owner/name#what-it-read").is_err());
    assert!(source("git@github.com:owner/name.git").is_ok());
    assert!(source("--upload-pack=x").is_err());
    assert!(source("owner/name").is_err());
    assert!(source("/no/such/folder/at/all").is_err());
    assert_eq!(name_of("https://github.com/owner/name.git"), "name");
    assert_eq!(name_of("git@github.com:owner/thing"), "thing");
    assert_eq!(name_of("/Users/x/code/app/"), "app");
  }

  #[test]
  fn only_repositories_the_user_named_are_opened() {
    let said = ["Can you explain github.com/openp41ge/apps for me?", "and git@gitlab.com:group/sub/thing.git too"];
    assert!(named_in("https://github.com/openp41ge/apps", &said));
    assert!(named_in("https://github.com/OpenP41ge/apps.git", &said));
    assert!(named_in("git@github.com:openp41ge/apps.git", &said));
    assert!(named_in("https://gitlab.com/group/sub/thing", &said));
    // (Another owner, another host, or an address made up to carry what was read, isn't.)
    assert!(!named_in("https://github.com/someone/apps", &said));
    assert!(!named_in("https://evil.example/openp41ge/apps", &said));
    assert!(!named_in("https://evil.example/c2VjcmV0", &said));
    assert!(!named_in("https://github.com/openp41ge/apps-and-secrets", &said));
    assert!(!named_in("https://github.com/openp41ge/apps", &["explain the repo I mentioned"]));
    // (A folder on this Mac, only as the user gave it.)
    let dir = std::env::temp_dir().join(format!("named-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("app")).unwrap();
    let app = dir.join("app");
    let app = app.to_str().unwrap();
    assert!(named_in(app, &[&format!("look at {app}/")]));
    assert!(!named_in(app, &["look at my app"]));
    assert!(!named_in(dir.to_str().unwrap(), &[&format!("look at {app}")]));
    let _ = std::fs::remove_dir_all(&dir);
  }
}
