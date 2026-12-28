//! A code card (the user's design, 2026-12-23, from the wireframes they approved that day): a
//! description of code in a repository the user downloaded (repo.rs), at one commit, written by the
//! AI and kept as one of the library's documents, of kind "code", docs/<id>.code, JSON:
//!
//!   { repo, commit, kind, start, flows, parts: [{ file, from, to, title, explain, flows }] }
//!
//! Its kind is the AI's choice, not a switch (the user's, 2026-12-23): a **map** of one file, every
//! part of it in the file's order, each in the flows through the file it's part of (`flows`, their
//! names, and each part's, by number); or **order**, what runs from a starting point (`start`, in
//! words), part by part in the order it runs, in one file or across several. A part is a range of a
//! file's lines, with a title and what it does in a sentence. The card's columns, one a file, and how
//! a part says where it came from, are worked out by the card (code.js).
//!
//! It's read, not changed by hand: the AI makes one, which says what the code was at its commit, and
//! later commits are forgotten (the user's choice, 2026-12-23).
use serde_json::{json, Value};

pub const EXT: &str = "code";
pub const MOST: usize = 1 << 20;
/// The most parts and flows a card holds.
const MOST_PARTS: usize = 120;
const MOST_FLOWS: usize = 8;
pub const KINDS: [&str; 2] = ["map", "order"];

fn words(v: &Value, key: &str, need: bool, most: usize) -> Result<Option<String>, String> {
  let s: String = v[key].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
  if s.is_empty() { return if need { Err(format!("{key} is needed")) } else { Ok(None) }; }
  if s.chars().count() > most { return Err(format!("{key} is {most} characters at most")); }
  Ok(Some(s))
}

/// A code card from what the AI gave, checked against the repository at the commit (`lines`: how
/// many lines a file has there, or why it can't be read).
pub fn make(given: &Value, repo: &str, commit: &str, lines: &dyn Fn(&str) -> Result<u64, String>) -> Result<Value, String> {
  let kind = given["kind"].as_str().unwrap_or("");
  if !KINDS.contains(&kind) { return Err("kind is map (what each part of one file is for) or order (what runs, in order, from a starting point)".into()); }
  let flows: Vec<String> = match given["flows"].as_array() {
    None => vec![],
    Some(all) => all.iter().map(|f| f.as_str().or(f["name"].as_str()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")).collect(),
  };
  if flows.iter().any(|f| f.is_empty() || f.chars().count() > 60) { return Err("each flow is named, in a few words".into()); }
  if flows.len() > MOST_FLOWS { return Err(format!("{MOST_FLOWS} flows at most: name the main ones")); }
  if kind == "order" && !flows.is_empty() { return Err("flows are for a map: what runs, in order, is one flow already".into()); }
  let given_parts = given["parts"].as_array().filter(|p| !p.is_empty()).ok_or("parts is needed: a part at least")?;
  if given_parts.len() > MOST_PARTS { return Err(format!("{MOST_PARTS} parts at most")); }
  let mut counted: Vec<(String, u64)> = Vec::new();
  let mut parts = Vec::new();
  for (n, p) in given_parts.iter().enumerate() {
    let say = |e: String| format!("part {}: {e}", n + 1);
    let file = crate::repo::plain_path(p["file"].as_str().unwrap_or("")).map_err(say)?;
    let total = match counted.iter().find(|c| c.0 == file) { Some(c) => c.1, None => { let t = lines(&file).map_err(say)?; counted.push((file.clone(), t)); t } };
    let (from, to) = (p["from"].as_u64().unwrap_or(0), p["to"].as_u64().unwrap_or(0));
    if from < 1 || to < from { return Err(say("from and to are its first and last lines, from 1".into())); }
    if to > total { return Err(say(format!("{file} has {total} lines"))); }
    let title = words(p, "title", true, 80).map_err(say)?.unwrap();
    let explain = words(p, "explain", true, 240).map_err(say)?.unwrap();
    let mut its = Vec::new();
    for f in p["flows"].as_array().into_iter().flatten() {
      let name = f.as_str().unwrap_or("").trim();
      let i = flows.iter().position(|x| x.eq_ignore_ascii_case(name)).ok_or_else(|| say(format!("{} isn’t one of the flows", json!(name))))?;
      if !its.contains(&i) { its.push(i); }
    }
    its.sort();
    parts.push(json!({ "file": file, "from": from, "to": to, "title": title, "explain": explain, "flows": its }));
  }
  let start = words(given, "start", kind == "order", 160)?;
  if kind == "map" {
    let file = &parts[0]["file"];
    if parts.iter().any(|p| p["file"] != *file) { return Err("a map is of one file: make a card for each".into()); }
    parts.sort_by_key(|p| p["from"].as_u64());
    for w in parts.windows(2) { if w[1]["from"].as_u64() <= w[0]["to"].as_u64() { return Err(format!("parts of a map don’t overlap: lines {} and {} are in two", w[0]["to"], w[1]["from"])); } }
  }
  // (With each file's length, for its map, should its repository be cleared: repo.rs.)
  let totals: serde_json::Map<String, Value> = counted.iter().map(|(f, n)| (f.clone(), json!(n))).collect();
  Ok(json!({ "repo": repo, "commit": commit, "kind": kind, "start": start, "flows": flows, "parts": parts, "totals": totals }))
}
pub fn parse(text: &str) -> Result<Value, String> {
  let d: Value = serde_json::from_str(text).map_err(|_| "it isn’t a code card")?;
  if !KINDS.contains(&d["kind"].as_str().unwrap_or("")) || !d["parts"].is_array() { return Err("it isn’t a code card".into()); }
  Ok(d)
}
pub fn to_text(d: &Value) -> Result<String, String> {
  let text = serde_json::to_string_pretty(d).map_err(|e| e.to_string())?;
  if text.len() > MOST { return Err("that’s too big to keep".into()); }
  Ok(text + "\n")
}
fn files_of(d: &Value) -> Vec<String> {
  let mut all: Vec<String> = Vec::new();
  for p in d["parts"].as_array().into_iter().flatten() { let f = p["file"].as_str().unwrap_or("").to_string(); if !all.contains(&f) { all.push(f); } }
  all
}
/// What it is, in a few words.
pub fn size(d: &Value) -> String {
  let n = d["parts"].as_array().map_or(0, Vec::len);
  let files = files_of(d);
  if d["kind"] == "map" { format!("a map of {}, {n} parts{}", files.first().map_or("", String::as_str), match d["flows"].as_array().map_or(0, Vec::len) { 0 => String::new(), f => format!(" in {f} flows") }) }
  else { format!("what runs from {}, {n} parts across {} file{}", d["start"].as_str().unwrap_or("its start"), files.len(), if files.len() == 1 { "" } else { "s" }) }
}
/// It, for the AI to read.
pub fn describe(d: &Value) -> String {
  let flows: Vec<&str> = d["flows"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
  let mut out = format!("{} (at commit {}).\n", size(d), d["commit"].as_str().unwrap_or("").chars().take(12).collect::<String>());
  if !flows.is_empty() { out += &format!("Flows: {}.\n", flows.join(", ")); }
  for (n, p) in d["parts"].as_array().into_iter().flatten().enumerate() {
    let its: Vec<&str> = p["flows"].as_array().into_iter().flatten().filter_map(|i| flows.get(i.as_u64()? as usize).copied()).collect();
    out += &format!("{}. {} lines {}–{}: {} — {}{}\n", n + 1, p["file"].as_str().unwrap_or(""), p["from"], p["to"], p["title"].as_str().unwrap_or(""), p["explain"].as_str().unwrap_or(""), if its.is_empty() { String::new() } else { format!(" [{}]", its.join(", ")) });
  }
  out
}
/// What the AI's told a code card is, as its tool asks for it.
pub fn told() -> &'static str {
  "kind: map, what each part of one file is for, every part of the file in its order, the parts not overlapping and, together, covering it, but for what doesn't matter (such as imports); with flows, the main ways the file is run through (such as taking a message, or starting up), each named in a few words, and each part in those it's run in, as many as it is, none if it's only declarations. Or order: what runs, in the order it runs, from a starting point (start, in words, such as a message sent from a thread), part by part, across files as it goes; a part again if it runs again later. Each part is a file's lines from and to, a title of a few words, and explain: what it does, in one plain sentence for a person, not a list of what's in it. Read the code before writing one, and never guess at line numbers: read them."
}

/// A code card, with the lines of code each part shows (with two either side, faded, as the user
/// asked, 2026-12-23), the files' lengths, and the repository it's of, for its card (code.js).
#[tauri::command(async)]
pub fn code_read(app: tauri::AppHandle, id: String) -> Result<Value, String> {
  let d = parse(&std::fs::read_to_string(crate::doc_file(&app, &id, EXT)?).map_err(|_| "it’s no longer kept on this Mac")?)?;
  let (repo, commit) = (d["repo"].as_str().unwrap_or(""), d["commit"].as_str().unwrap_or(""));
  let about = crate::repo::get(&app, repo);
  let mut files = serde_json::Map::new();
  let mut texts: std::collections::HashMap<String, String> = std::collections::HashMap::new();
  for f in files_of(&d) {
    // (Cleared, or gone: what it says of its code still shown, its lines not.)
    let text = match crate::repo::text(&app, repo, commit, &f) { Ok(t) => t, Err(e) => { files.insert(f.clone(), json!({ "total": d["totals"][&f], "problem": e })); continue } };
    let all: Vec<&str> = text.lines().collect();
    let mut lines = serde_json::Map::new();
    let mut wanted = Vec::new();
    for p in d["parts"].as_array().into_iter().flatten().filter(|p| p["file"] == f.as_str()) {
      let (from, to) = (p["from"].as_u64().unwrap_or(1) as usize, p["to"].as_u64().unwrap_or(1) as usize);
      // (A long part's first and last lines: code mode shows a gap between.)
      let shown: Vec<usize> = if to - from < 240 { (from.saturating_sub(2).max(1)..=to + 2).collect() } else { (from.saturating_sub(2).max(1)..from + 120).chain(to - 119..=to + 2).collect() };
      for n in shown { if let Some(l) = all.get(n - 1) { lines.insert(n.to_string(), json!(l.chars().take(SHOWN).collect::<String>())); wanted.push(n); } }
    }
    wanted.sort_unstable();
    wanted.dedup();
    let mut file = json!({ "total": all.len(), "lines": lines });
    if let Some((tokens, refs)) = syntax_of(&f, &text, &wanted) { file["tokens"] = tokens; file["refs"] = refs; }
    texts.insert(f.clone(), text);
    files.insert(f, file);
  }
  let vias = if d["kind"] == "order" { vias_of(&d, &texts) } else { vec![] };
  Ok(json!({ "code": d, "files": files, "repo": about, "vias": vias }))
}

/// For each part of what runs, the call that leads to it from the part before: the line there, and
/// the name called, whose declaration in its file is the nearest above where the part starts (the
/// user's find, 2026-12-28: "from line 249", the part before's last line, wasn't the call, and the
/// jump made no sense). Null where none's found (the first, and those not reached by a call seen).
fn vias_of(d: &Value, texts: &std::collections::HashMap<String, String>) -> Vec<Value> {
  let parts: Vec<&Value> = d["parts"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
  let range = |p: &Value| (p["from"].as_u64().unwrap_or(1) as usize, p["to"].as_u64().unwrap_or(1) as usize);
  let mut read: std::collections::HashMap<&str, Option<openp41ge_syntax::Analysis>> = std::collections::HashMap::new();
  let mut out = vec![Value::Null];
  for w in parts.windows(2) {
    let (a, b) = (w[0], w[1]);
    let (fa, fb) = (a["file"].as_str().unwrap_or(""), b["file"].as_str().unwrap_or(""));
    let (Some(ta), Some(tb)) = (texts.get(fa), texts.get(fb)) else { out.push(Value::Null); continue };
    for f in [fa, fb] { read.entry(f).or_insert_with(|| openp41ge_syntax::language_of(f).map(|l| openp41ge_syntax::analyse(l, &texts[f]))); }
    let (Some(Some(an)), (from_a, to_a), (from_b, to_b)) = (read.get(fa), range(a), range(b)) else { out.push(Value::Null); continue };
    // The calls in the part before: a name, then "(".
    let lines_a: Vec<&str> = ta.lines().collect();
    // (Not a name declared on its line: a method's own name isn't a call.)
    let calls: Vec<(usize, &str)> = calls_in(ta, an, from_a, to_a).into_iter().filter(|(l, n)| !lines_a.get(l - 1).is_some_and(|t| declares(t, n))).collect();
    let lines_b: Vec<&str> = tb.lines().collect();
    let Some(Some(bn)) = read.get(fb) else { out.push(Value::Null); continue };
    // Each name's declaration in the next part's file nearest above its start (or on its first lines).
    let holds = |name: &str| (1..=(from_b + 2).min(to_b).min(lines_b.len())).rev().find(|&n| declares(lines_b[n - 1], name) && body_end(tb, bn, &lines_b, n) >= from_b);
    let mut best: Option<(usize, usize, String)> = None;
    for (line, name) in &calls {
      if fa == fb && (from_b..=to_b).contains(line) { continue; }
      // (And its body holds where the part starts.)
      if let Some(dl) = holds(name) { if best.as_ref().is_none_or(|(_, bd, _)| dl > *bd) { best = Some((*line, dl, name.to_string())); } }
    }
    // None: one call further, in the next part's file (loadConfig() calling loadConfigImpl(), which
    // holds it).
    if best.is_none() {
      'calls: for (line, name) in &calls {
        if fa == fb && (from_b..=to_b).contains(line) { continue; }
        for n in (1..=lines_b.len()).filter(|&n| declares(lines_b[n - 1], name)) {
          let end = body_end(tb, bn, &lines_b, n);
          if end <= n { continue; }
          for (_, inner) in calls_in(tb, bn, n, end) {
            if inner == *name { continue; }
            if let Some(dl) = holds(inner) { best = Some((*line, dl, format!("{name}() → {inner}"))); break 'calls; }
          }
        }
      }
    }
    out.push(best.map_or(Value::Null, |(line, _, name)| json!({ "line": line, "name": name })));
  }
  out
}

/// The last line of what's declared on a line: to its block's closing brace (by the file's tokens, so
/// none in strings or comments), or, with none, while the lines after are indented further (Python,
/// Ruby's ends aside). A line with neither: that line.
fn body_end(text: &str, an: &openp41ge_syntax::Analysis, lines: &[&str], line: usize) -> usize {
  use openp41ge_syntax::Kind;
  let start: usize = lines[..line - 1].iter().map(|l| l.len() + 1).sum();
  let first = an.tokens.partition_point(|t| t.end <= start);
  let mut depth = 0;
  let mut opened = false;
  let mut paren = 0i32;
  for t in &an.tokens[first..] {
    let s = &text[t.start..t.end];
    if !matches!(t.kind, Kind::Punctuation | Kind::Operator) { continue; }
    match s {
      "(" | "[" if !opened => paren += 1,
      ")" | "]" if !opened => paren -= 1,
      "{" if paren <= 0 || opened => { depth += 1; opened = true; }
      "}" if opened => { depth -= 1; if depth == 0 { return text[..t.start].matches('\n').count() + 1; } }
      _ => {}
    }
    // (A signature can run over many lines: up to 80.)
    if !opened && text[start..t.start].matches('\n').count() > 80 { break; }
  }
  if opened { return lines.len(); }
  // By indentation.
  let indent = |l: &str| l.len() - l.trim_start().len();
  let own = indent(lines[line - 1]);
  let mut end = line;
  for (i, l) in lines.iter().enumerate().skip(line) { if l.trim().is_empty() { continue; } if indent(l) > own { end = i + 1; } else { break; } }
  end
}

/// The names called on a part's lines, each with its line: a name followed by "(" (or "<...>(").
fn calls_in<'a>(text: &'a str, an: &openp41ge_syntax::Analysis, from: usize, to: usize) -> Vec<(usize, &'a str)> {
  use openp41ge_syntax::Kind;
  let mut line = 1;
  let mut at = 0;
  let b = text.as_bytes();
  let mut out = Vec::new();
  for (i, t) in an.tokens.iter().enumerate() {
    while at < t.start { if b[at] == b'\n' { line += 1; } at += 1; }
    if line < from { continue; }
    if line > to { break; }
    if !matches!(t.kind, Kind::Function | Kind::Property | Kind::Variable | Kind::Type | Kind::Macro) { continue; }
    let next = an.tokens.get(i + 1).map(|n| &text[n.start..n.end]);
    if matches!(next, Some("(") | Some("!") | Some("<")) { out.push((line, &text[t.start..t.end])); }
  }
  out
}

/// Whether a line declares a function, method or class of this name, in the languages read: function
/// n, fn n, def n, func n / func (r T) n, class n, a method (n(...) { at a line's start), or
/// n = (...) =>, n = function.
fn declares(line: &str, name: &str) -> bool {
  const MODS: &[&str] = &["export", "default", "async", "static", "public", "private", "protected", "pub", "pub(crate)", "override", "get", "set", "abstract", "readonly", "unsafe", "const", "let", "var", "final", "virtual", "inline", "extern"];
  let word_end = |s: &str| s.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(s.len());
  let mut t = line.trim_start();
  loop {
    let w = &t[..word_end(t)];
    if !w.is_empty() && MODS.contains(&w) && t[w.len()..].starts_with([' ', '\t']) { t = t[w.len()..].trim_start(); } else { break; }
  }
  fn after<'s>(t: &'s str, kw: &str) -> Option<&'s str> { t.strip_prefix(kw).map(|r| r.trim_start_matches('*').trim_start()) }
  for kw in ["function ", "function* ", "fn ", "def ", "class ", "struct ", "interface ", "trait "] {
    if let Some(r) = after(t, kw) { return r[..word_end(r)] == *name; }
  }
  if let Some(mut r) = after(t, "func ") {
    if r.starts_with('(') { if let Some(c) = r.find(')') { r = r[c + 1..].trim_start(); } }
    return r[..word_end(r)] == *name;
  }
  let Some(r) = t.strip_prefix(name) else { return false };
  if r.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$') { return false; }
  let r = r.trim_start();
  // n = (...) => / n = async / n = function, or n: function.
  if let Some(v) = r.strip_prefix('=').filter(|v| !v.starts_with('=')).or_else(|| r.strip_prefix(':')) {
    let v = v.trim_start();
    return v.starts_with("async") || v.starts_with("function") || v.contains("=>");
  }
  // A method: n(...) { or n<T>(...): R {, not a call (n({ ... or n(() => {).
  let end = line.trim_end();
  (r.starts_with('(') || r.starts_with('<')) && end.ends_with('{') && !line.contains("=>") && end.rfind(')').is_some_and(|c| { let rest = end[c + 1..end.len() - 1].trim(); rest.is_empty() || rest.starts_with(':') || rest.starts_with("->") || rest.starts_with("throws") })
}

/// How many characters of a line are shown.
const SHOWN: usize = 400;

/// A file's lines shown, coloured, and what each name in them means (the syntax crate, the user's
/// choice, 2026-12-28): `tokens`, by line, each [start, end, kind, binding] (UTF-16, as the page
/// counts); `refs`, for each binding on those lines, every line of the file it's on, for the card's
/// map. None for a file of a language not read.
fn syntax_of(file: &str, text: &str, wanted: &[usize]) -> Option<(Value, Value)> {
  let lang = openp41ge_syntax::language_of(file)?;
  let analysis = openp41ge_syntax::analyse(lang, text);
  let mut tokens = serde_json::Map::new();
  let mut seen = std::collections::HashSet::new();
  for (n, these) in openp41ge_syntax::lines_of(text, &analysis, wanted, SHOWN) {
    for t in &these { if let Some(b) = t.3 { seen.insert(b); } }
    tokens.insert(n.to_string(), json!(these.iter().map(|t| json!([t.0, t.1, t.2, t.3])).collect::<Vec<_>>()));
  }
  // Every line each of those is on.
  let mut refs: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
  let mut line = 1;
  let mut at = 0;
  let bytes = text.as_bytes();
  for t in &analysis.tokens {
    while at < t.start { if bytes[at] == b'\n' { line += 1; } at += 1; }
    if let Some(b) = t.binding.filter(|b| seen.contains(b)) { let l = refs.entry(b).or_default(); if l.last() != Some(&line) { l.push(line); } }
  }
  let refs: serde_json::Map<String, Value> = refs.into_iter().map(|(b, l)| (b.to_string(), json!(l))).collect();
  Some((Value::Object(tokens), Value::Object(refs)))
}

/// Every code card kept outside a topic, for the empty Code card's list (code.js): each its document,
/// newest draft, name, when it was made, and the repository and commit it's of, with what that commit
/// says and when it was (kept in it, so a cleared repository's still listed by them).
fn cards(app: &tauri::AppHandle) -> Vec<Value> {
  let Ok(library) = crate::library::library(app.clone()) else { return vec![] };
  library["documents"].as_array().into_iter().flatten().filter(|d| d["kind"] == "code" && d["topic"].is_null()).filter_map(|d| {
    let draft = d["variations"][0]["drafts"].as_array()?.last()?["id"].as_str()?.to_string();
    let c = parse(&std::fs::read_to_string(crate::doc_file(app, &draft, EXT).ok()?).ok()?).ok()?;
    Some(json!({ "id": d["id"], "draft": draft, "name": d["name"], "added": d["added"], "repo": c["repo"], "commit": c["commit"], "subject": c["subject"], "when": c["when"], "about": size(&c) }))
  }).collect()
}
#[tauri::command(async)]
pub fn code_cards(app: tauri::AppHandle) -> Value { json!(cards(&app)) }
/// The commits a repository's code cards are of, held when its latest is got (repo.rs).
pub fn commits_of(app: &tauri::AppHandle, repo: &str) -> Vec<String> {
  cards(app).iter().filter(|c| c["repo"] == repo).filter_map(|c| c["commit"].as_str().map(String::from)).collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  fn lines(f: &str) -> Result<u64, String> { match f { "a.rs" => Ok(100), "b.js" => Ok(40), _ => Err(format!("there’s no file {f} at this commit")) } }
  fn part(file: &str, from: u64, to: u64) -> Value { json!({ "file": file, "from": from, "to": to, "title": "A part", "explain": "It does a thing." }) }
  #[test]
  fn calls_are_found_to_what_holds_the_next_part() {
    assert!(declares("export default async function loadConfig(", "loadConfig"));
    assert!(declares("  async prepare(): Promise<void> {", "prepare"));
    assert!(declares("func (s *Server) Serve(l net.Listener) error {", "Serve"));
    assert!(declares("    def handle(self, req):", "handle"));
    assert!(declares("  const start = async (opts) => {", "start"));
    assert!(!declares("  logStartInfo({", "logStartInfo"));
    assert!(!declares("  run(() => {", "run"));
    assert!(!declares("  if (ready) {", "ready"));
    let a = "function begin() {\n  const c = loadConfig(dir)\n  other()\n}\n";
    let b = "function helper() {\n  return 1\n}\nexport async function loadConfig(dir) {\n  const env = 1\n  read(env)\n  return env\n}\n";
    let d = json!({ "kind": "order", "parts": [part("a.ts", 1, 4), part("b.ts", 6, 7)] });
    let texts = std::collections::HashMap::from([("a.ts".to_string(), a.to_string()), ("b.ts".to_string(), b.to_string())]);
    assert_eq!(vias_of(&d, &texts), vec![Value::Null, json!({ "line": 2, "name": "loadConfig" })]);
    // (helper() is declared above it too, but doesn't hold it.)
    let a = "function begin() {\n  helper()\n}\n";
    let texts = std::collections::HashMap::from([("a.ts".to_string(), a.to_string()), ("b.ts".to_string(), b.to_string())]);
    assert_eq!(vias_of(&json!({ "kind": "order", "parts": [part("a.ts", 1, 3), part("b.ts", 6, 7)] }), &texts), vec![Value::Null, Value::Null]);
    // (Through one call more: load() calls loadImpl(), which holds it.)
    let a = "function begin() {\n  load()\n}\n";
    let b = "export function load() {\n  return loadImpl()\n}\nfunction loadImpl() {\n  const env = 1\n  return env\n}\n";
    let texts = std::collections::HashMap::from([("a.ts".to_string(), a.to_string()), ("b.ts".to_string(), b.to_string())]);
    assert_eq!(vias_of(&json!({ "kind": "order", "parts": [part("a.ts", 1, 3), part("b.ts", 5, 6)] }), &texts), vec![Value::Null, json!({ "line": 2, "name": "load() → loadImpl" })]);
  }
  fn in_flows(mut p: Value, flows: Value) -> Value { p["flows"] = flows; p }
  #[test]
  fn a_map_is_one_file_in_order() {
    let m = make(&json!({ "kind": "map", "flows": ["Taking", "Deciding"], "parts": [part("a.rs", 20, 40), in_flows(part("a.rs", 1, 10), json!(["deciding", "Taking"]))] }), "r", "abc1234", &lines).unwrap();
    assert_eq!(m["parts"][0]["from"], 1);
    assert_eq!(m["parts"][0]["flows"], json!([0, 1]));
    assert!(make(&json!({ "kind": "map", "parts": [part("a.rs", 1, 10), part("b.js", 1, 5)] }), "r", "c", &lines).unwrap_err().contains("one file"));
    assert!(make(&json!({ "kind": "map", "parts": [part("a.rs", 1, 10), part("a.rs", 10, 20)] }), "r", "c", &lines).unwrap_err().contains("overlap"));
    assert!(make(&json!({ "kind": "map", "flows": ["X"], "parts": [in_flows(part("a.rs", 1, 2), json!(["Y"]))] }), "r", "c", &lines).unwrap_err().contains("isn’t one of the flows"));
  }
  #[test]
  fn an_order_goes_across_files() {
    let o = make(&json!({ "kind": "order", "start": "a message sent", "parts": [part("b.js", 3, 5), part("a.rs", 50, 60), part("b.js", 30, 40)] }), "r", "c", &lines).unwrap();
    assert_eq!(o["parts"][1]["file"], "a.rs");
    assert!(size(&o).contains("across 2 files"));
    assert!(make(&json!({ "kind": "order", "parts": [part("b.js", 1, 2)] }), "r", "c", &lines).unwrap_err().contains("start"));
  }
  #[test]
  fn lines_are_checked() {
    assert!(make(&json!({ "kind": "order", "start": "x", "parts": [part("b.js", 30, 41)] }), "r", "c", &lines).unwrap_err().contains("40 lines"));
    assert!(make(&json!({ "kind": "order", "start": "x", "parts": [part("c.py", 1, 2)] }), "r", "c", &lines).unwrap_err().contains("no file"));
    assert!(make(&json!({ "kind": "order", "start": "x", "parts": [part(".env", 1, 2)] }), "r", "c", &lines).unwrap_err().contains("secrets"));
  }
}
