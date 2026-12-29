// The agents on this Mac that openp41ge's MCP server (agent.rs) can be connected to, from Settings
// (the user's choice, 2026-12-29: the app connects them itself, nothing for the user to type): Claude
// Code and Codex through their own `mcp add` and `mcp remove`, and Claude Desktop, Cursor and VS Code
// in their config files. Each only when the user presses Connect or Disconnect; and at launch, those
// connected follow the app if it's moved. Connecting allows nothing by itself: the user allows each
// session in the app, a tab at a time.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// What it's called in each agent's config: a development build's apart, so it never takes the
/// installed copy's place.
const NAME: &str = if cfg!(debug_assertions) { "openp41ge-dev" } else { "openp41ge" };

struct Agent { id: &'static str, name: &'static str }
const AGENTS: [Agent; 5] = [
  Agent { id: "claude", name: "Claude Code" },
  Agent { id: "codex", name: "Codex" },
  Agent { id: "claude-desktop", name: "Claude Desktop" },
  Agent { id: "cursor", name: "Cursor" },
  Agent { id: "vscode", name: "VS Code" },
];

fn home() -> PathBuf { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()) }
/// The config file of an agent that keeps its servers in one, and the key they're under.
fn file_of(id: &str) -> Option<(PathBuf, &'static str)> {
  let h = home();
  match id {
    "claude-desktop" => Some((h.join("Library/Application Support/Claude/claude_desktop_config.json"), "mcpServers")),
    "cursor" => Some((h.join(".cursor/mcp.json"), "mcpServers")),
    "vscode" => Some((h.join("Library/Application Support/Code/User/mcp.json"), "servers")),
    _ => None,
  }
}
/// Whether it's on this Mac.
fn found(id: &str) -> bool {
  let app = |name: &str| Path::new("/Applications").join(name).exists() || home().join("Applications").join(name).exists();
  match id {
    "claude" | "codex" => crate::threads::command_of(if id == "claude" { "claude" } else { "chatgpt" }).is_some(),
    "claude-desktop" => app("Claude.app"),
    "cursor" => app("Cursor.app") || home().join(".cursor").is_dir(),
    "vscode" => app("Visual Studio Code.app"),
    _ => false,
  }
}

/// The program an agent starts for us: this one, if it's somewhere it'll stay.
fn me() -> Result<String, String> {
  let exe = std::env::current_exe().map_err(|e| e.to_string())?;
  let text = exe.to_string_lossy().into_owned();
  if text.contains("/AppTranslocation/") || text.starts_with("/Volumes/") { return Err("Move openp41ge to your Applications folder first, then connect from there.".into()); }
  Ok(text)
}

/// The command our entry in an agent's config starts, if it has one.
fn entry(id: &str) -> Option<String> {
  match id {
    "claude" => {
      let config: Value = serde_json::from_str(&std::fs::read_to_string(home().join(".claude.json")).ok()?).ok()?;
      config["mcpServers"][NAME]["command"].as_str().map(String::from)
    }
    "codex" => {
      let out = crate::threads::command_of("chatgpt")?.args(["mcp", "get", NAME, "--json"]).output().ok()?;
      if !out.status.success() { return None; }
      let said: Value = serde_json::from_slice(&out.stdout).ok()?;
      said["transport"]["command"].as_str().or(said["command"].as_str()).map(String::from)
    }
    _ => {
      let (file, key) = file_of(id)?;
      let config: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
      config[key][NAME]["command"].as_str().map(String::from)
    }
  }
}

/// Each agent, whether it's on this Mac, and whether it's connected (and to this copy of the app).
#[tauri::command(async)]
pub fn agents_list() -> Value {
  let here = me().ok();
  let all: Vec<Value> = std::thread::scope(|s| {
    let looks: Vec<_> = AGENTS.iter().map(|a| s.spawn(|| {
      let on = found(a.id);
      let command = if on { entry(a.id) } else { None };
      json!({ "id": a.id, "name": a.name, "found": on, "connected": command.is_some(), "elsewhere": command.is_some() && command != here })
    })).collect();
    looks.into_iter().map(|l| l.join().unwrap_or(Value::Null)).collect()
  });
  json!({ "agents": all, "name": NAME })
}

/// Connects an agent (`on`), or disconnects it.
#[tauri::command(async)]
pub fn agent_connect(id: String, on: bool) -> Result<(), String> {
  if !AGENTS.iter().any(|a| a.id == id) { return Err("there's no such agent".into()); }
  if !found(&id) { return Err("It isn't on this Mac.".into()); }
  let exe = if on { Some(me()?) } else { None };
  match id.as_str() {
    "claude" | "codex" => {
      let run = |args: &[&str]| -> Result<std::process::Output, String> { crate::threads::command_of(if id == "claude" { "claude" } else { "chatgpt" }).ok_or("It isn't on this Mac.")?.args(args).output().map_err(|e| e.to_string()) };
      let scope: &[&str] = if id == "claude" { &["--scope", "user"] } else { &[] };
      // (Taken out first, so connecting again puts in this copy's place.)
      if entry(&id).is_some() { let _ = run(&[&["mcp", "remove"][..], scope, &[NAME]].concat()); }
      if let Some(exe) = &exe {
        let out = run(&[&["mcp", "add"][..], scope, &[NAME, "--", exe, "mcp"]].concat())?;
        if !out.status.success() { return Err(format!("It didn't take it: {}", String::from_utf8_lossy(&out.stderr).trim())); }
      }
      Ok(())
    }
    _ => {
      let (file, key) = file_of(&id).ok_or("no config file")?;
      let text = std::fs::read_to_string(&file).unwrap_or_default();
      // (One it can't read is left as it is, not written over.)
      let mut config: Value = if text.trim().is_empty() { json!({}) } else { serde_json::from_str(&text).map_err(|_| format!("Its settings file ({}) couldn't be read, so it wasn't changed.", file.display()))? };
      if !config.is_object() { return Err(format!("Its settings file ({}) isn't as expected, so it wasn't changed.", file.display())); }
      if !config[key].is_object() { config[key] = json!({}); }
      let servers = config[key].as_object_mut().unwrap();
      match &exe {
        Some(exe) => { servers.insert(NAME.into(), if id == "vscode" { json!({ "type": "stdio", "command": exe, "args": ["mcp"] }) } else { json!({ "command": exe, "args": ["mcp"] }) }); }
        None => { servers.remove(NAME); }
      }
      if let Some(dir) = file.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
      // (Written whole and swapped in, so a quit mid-write never leaves half a file.)
      let fresh = file.with_extension("json.openp41ge");
      std::fs::write(&fresh, serde_json::to_string_pretty(&config).map_err(|e| e.to_string())? + "\n").map_err(|e| e.to_string())?;
      std::fs::rename(&fresh, &file).map_err(|e| e.to_string())
    }
  }
}

/// At launch: the agents connected to a copy of the app that's since moved (to another folder, or
/// updated in its place under another name), connected to this one again.
pub fn follow(app: &tauri::AppHandle) {
  let _ = app;
  std::thread::spawn(|| {
    let Ok(here) = me() else { return };
    for a in AGENTS.iter().filter(|a| found(a.id)) {
      if entry(a.id).is_some_and(|c| c != here && !Path::new(&c).exists()) { let _ = agent_connect(a.id.into(), true); }
    }
  });
}
