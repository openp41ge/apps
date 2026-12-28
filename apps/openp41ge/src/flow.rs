//! What runs, checked against the code (the user's ask, 2026-12-28: "we are missing information
//! because we are not validating the data coming in"). A code card of kind order says, for each part
//! after the first, how it's reached from the part before (`via`), and that's checked here with the
//! syntax crate when the AI writes the card, a mistake sent back saying what's there instead, so the
//! AI puts it right before the user sees it:
//!
//! - `{ "line": n, "calls": "name" }`: line n of the part before calls `name`, whose declaration, in
//!   the next part's file, holds the next part (or calls one that does: loadConfig() calling
//!   loadConfigImpl()). The part before ends with that call's statement: what runs after it returns
//!   is a part of its own, later, as running there was handed over.
//! - `"returns"`: back where a call still running was made, after it, once what it ran is done.
//! - `"next"`: on down the same file, from where the part before ended.
//! - `{ "callback": "name" }`: run later by something the part before set up (a handler, a timer, a
//!   promise), `name` being in the parts before.
//!
//! Also what the card shows: the declaration holding each part (its signature, shown above it), and,
//! for cards from before parts said how they're reached, the calls between them as best they can be
//! worked out (`infer`).
use openp41ge_syntax::{Analysis, Kind};
use serde_json::{json, Value};
use std::collections::HashMap;

/// A file read: its text, tokens (none for a language not read) and lines.
pub struct File<'a> {
  text: &'a str,
  an: Option<Analysis>,
  lines: Vec<&'a str>,
  starts: Vec<usize>,
}

impl<'a> File<'a> {
  pub fn new(path: &str, text: &'a str) -> Self {
    let mut starts = vec![0];
    for (i, b) in text.bytes().enumerate() { if b == b'\n' { starts.push(i + 1); } }
    File { text, an: openp41ge_syntax::language_of(path).map(|l| openp41ge_syntax::analyse(l, text)), lines: text.lines().collect(), starts }
  }
  fn line_of(&self, byte: usize) -> usize { self.starts.partition_point(|&s| s <= byte) }
  fn line(&self, n: usize) -> &'a str { self.lines.get(n.wrapping_sub(1)).copied().unwrap_or("") }
  fn tokens_from(&self, line: usize) -> &[openp41ge_syntax::Token] {
    let Some(an) = &self.an else { return &[] };
    let start = self.starts.get(line - 1).copied().unwrap_or(self.text.len());
    &an.tokens[an.tokens.partition_point(|t| t.end <= start)..]
  }
  fn word(&self, t: &openp41ge_syntax::Token) -> &'a str { &self.text[t.start..t.end] }

  /// The names called on lines from..=to, each with its line: a name, then "(" (or "<", or "!").
  pub fn calls_in(&self, from: usize, to: usize) -> Vec<(usize, &'a str)> {
    let mut out = Vec::new();
    let ts = self.tokens_from(from);
    for (i, t) in ts.iter().enumerate() {
      let line = self.line_of(t.start);
      if line > to { break; }
      if !matches!(t.kind, Kind::Function | Kind::Property | Kind::Variable | Kind::Type | Kind::Macro) { continue; }
      let next = ts.get(i + 1).map(|n| self.word(n));
      let name = self.word(t);
      if matches!(next, Some("(") | Some("!") | Some("<")) && !declares(self.line(line), name) { out.push((line, name)); }
    }
    out
  }

  /// The last line of what's declared on a line: its block's closing brace (by tokens, so none in a
  /// string or comment counts), or, with none, while the lines after are indented further.
  pub fn body_end(&self, line: usize) -> usize {
    let (mut depth, mut paren, mut opened, mut inside) = (0, 0i32, false, 0);
    for t in self.tokens_from(line) {
      if !opened && self.line_of(t.start) > line + 80 { break; }
      if !matches!(t.kind, Kind::Punctuation | Kind::Operator) { continue; }
      // (A string's `${…}`: its } closes that, not a block. It ended a function early, the user's
      // find, 2026-12-28, so an else in it wasn't seen.)
      match self.word(t) { "${" | "#{" => { inside += 1; continue } "}" if inside > 0 => { inside -= 1; continue } _ => {} }
      match self.word(t) {
        "(" | "[" if !opened => paren += 1,
        ")" | "]" if !opened => paren -= 1,
        ";" if !opened && paren <= 0 => return line, // (a declaration with no body: an overload)
        "{" if paren <= 0 || opened => { depth += 1; opened = true; }
        "}" if opened => { depth -= 1; if depth == 0 { return self.line_of(t.start); } }
        _ => {}
      }
    }
    if opened { return self.lines.len(); }
    let indent = |l: &str| l.len() - l.trim_start().len();
    let own = indent(self.line(line));
    let mut end = line;
    for n in line + 1..=self.lines.len() { let l = self.line(n); if l.trim().is_empty() { continue; } if indent(l) > own { end = n; } else { break; } }
    end
  }

  /// The line a declaration's signature ends on: where its body opens.
  pub fn signature_end(&self, line: usize) -> usize {
    let mut paren = 0i32;
    for t in self.tokens_from(line) {
      let l = self.line_of(t.start);
      if l > line + 30 { break; }
      match self.word(t) {
        "(" | "[" => paren += 1,
        ")" | "]" => paren -= 1,
        "{" if paren <= 0 => return l,
        ":" if paren <= 0 && self.line(l).trim_end().ends_with(':') && l >= line => return l,
        _ => {}
      }
    }
    line
  }

  /// Where the if (or try) an else (or catch) on line `n` belongs to starts: back through the arms
  /// before it, each a block ending on the line the next one starts.
  pub fn chain_start(&self, n: usize) -> Option<usize> {
    let mut at = n;
    loop {
      let s = (at.saturating_sub(600).max(1)..at).rev().find(|&k| self.line(k).contains('{') && self.body_end(k) == at)?;
      let t = self.line(s).trim_start().trim_start_matches('}').trim_start();
      if t.starts_with("else") || t.starts_with("catch") { at = s; } else { return Some(s); }
    }
  }
  /// The nearest line above `n` starting with `word` whose block holds it (a case's switch).
  pub fn holder(&self, n: usize, word: &str) -> Option<usize> {
    (n.saturating_sub(600).max(1)..n).rev().find(|&k| self.line(k).trim_start().starts_with(word) && self.body_end(k) >= n)
  }

  /// The last line of the statement a line starts: on until a line ends with every bracket closed
  /// and nothing to go on with (a trailing operator, or a next line that starts with one).
  pub fn statement_end(&self, line: usize) -> usize { self.statement_end_within(line, 300) }
  /// The same, however far on it goes (a class's).
  fn statement_end_within(&self, line: usize, most: usize) -> usize {
    let mut depth = 0i32;
    let mut last = line;
    let mut tail = "";
    for t in self.tokens_from(line) {
      let l = self.line_of(t.start);
      let w = self.word(t);
      if l > last {
        // (A type's arguments over lines, `extends Base<` to `> {`, go on too: a class's header
        // ended there, so its body wasn't one statement, the user's find, 2026-12-28.)
        let goes_on = matches!(tail, "," | "." | "=" | "+" | "-" | "*" | "/" | "&&" | "||" | "??" | "?" | ":" | "=>" | "|" | "&" | "(" | "[" | "{" | "<")
          || matches!(w, "." | "?." | "?" | ":" | "&&" | "||" | "??" | "+" | "|" | ")" | "]" | "}" | ">");
        if depth <= 0 && !goes_on { return last; }
        if l > line.saturating_add(most) { return last; }
        last = l;
      }
      if t.kind != Kind::Comment { tail = w; }
      match w { "(" | "[" | "{" | "${" | "#{" => depth += 1, ")" | "]" | "}" => depth -= 1, _ => {} }
    }
    last
  }

  /// The file's statements, level by level, for a thread about some of its code (the user's choice,
  /// 2026-12-28: picked as whole statements at one level, stepping into a block or back out of it,
  /// rather than a passage's pins): each row { f, t (its first and last lines), in: the blocks in it,
  /// each { f, t (the lines inside its brackets, or a line ending ":"'s indented ones), rows } }.
  pub fn levels(&self) -> Value { self.level(1, self.lines.len(), 0) }
  fn level(&self, from: usize, to: usize, depth: usize) -> Value {
    let mut rows = Vec::new();
    let mut n = from;
    while n <= to {
      let t = self.line(n).trim();
      if t.is_empty() || is_closing(t) { n += 1; continue; }
      // (Comments run on into the statement they're over.)
      let start = n;
      while n < to && is_comment(self.line(n).trim()) { n += 1; }
      let lead = self.line(n).trim();
      let end = if lead.ends_with(':') && !lead.contains('{') { self.indented_end(n) } else { self.statement_end_within(n, usize::MAX) }.clamp(n, to);
      let kids: Vec<Value> = if depth >= 16 { vec![] } else { self.blocks(n, end).into_iter().map(|(f, t)| json!({ "f": f, "t": t, "rows": self.level(f, t, depth + 1) })).collect() };
      rows.push(json!({ "f": start, "t": end, "in": kids }));
      n = end + 1;
    }
    Value::Array(rows)
  }
  /// The last line indented further than a line, after it.
  fn indented_end(&self, line: usize) -> usize {
    let indent = |l: &str| l.len() - l.trim_start().len();
    let own = indent(self.line(line));
    let mut end = line;
    for n in line + 1..=self.lines.len() { let l = self.line(n); if l.trim().is_empty() { continue; } if indent(l) > own { end = n; } else { break; } }
    end
  }
  /// The blocks a statement on lines from..=to holds, outermost: the lines inside each pair of braces
  /// with lines between them (by tokens: none in a string or comment counts), or with none, a line
  /// ending ":"'s indented lines.
  fn blocks(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut depth, mut inside, mut opened) = (0, 0, 0);
    for t in self.tokens_from(from) {
      let l = self.line_of(t.start);
      if l > to { break; }
      if !matches!(t.kind, Kind::Punctuation | Kind::Operator) { continue; }
      match self.word(t) {
        "${" | "#{" => inside += 1,
        "}" if inside > 0 => inside -= 1,
        "{" => { if depth == 0 { opened = l; } depth += 1; }
        "}" if depth > 0 => { depth -= 1; if depth == 0 && l > opened + 1 { out.push((opened + 1, l - 1)); } }
        _ => {}
      }
    }
    if out.is_empty() && self.line(from).trim_end().ends_with(':') && to > from { out.push((from + 1, to)); }
    out
  }

  /// The nearest declaration holding a line (not one on it): its line and name.
  pub fn enclosing(&self, line: usize) -> Option<(usize, &'a str)> {
    (line.saturating_sub(4000).max(1)..line).rev().find_map(|n| decl_name(self.line(n)).filter(|_| self.body_end(n) >= line).map(|name| (n, name)))
  }

  /// The declaration of `name` nearest above lines from..=to (or on its first lines) holding them.
  fn holding(&self, name: &str, from: usize, to: usize) -> Option<usize> {
    (1..=(from + 2).min(to).min(self.lines.len())).rev().find(|&n| declares(self.line(n), name) && self.body_end(n) >= from)
  }
}

/// Words that start a line like a method's but aren't one.
const NOT_NAMES: &[&str] = &["if", "for", "while", "switch", "catch", "with", "return", "else", "do", "try", "elif", "match", "loop", "unless", "until", "foreach", "synchronized", "using", "lock", "await", "yield", "new", "typeof", "sizeof", "super", "this", "throw", "case", "when", "select", "go", "defer"];

/// What a line declares, a function, method or class, in the languages read: function n, fn n, def
/// n, func n / func (r T) n, class n, a method (n(...) { at a line's start, or n(...): T {), or
/// n = (...) =>, n = function, n: function.
/// A line that only closes what's open (`}`, `})`, `end`): part of the statement before.
fn is_closing(t: &str) -> bool { t == "end" || t.chars().all(|c| matches!(c, '}' | ')' | ']' | ';' | ',')) }
fn is_comment(t: &str) -> bool { ["//", "/*", "*", "#", "--", "<!--"].iter().any(|c| t.starts_with(c)) && !t.starts_with("#[") && !t.starts_with("#!") && !t.starts_with("#include") }
pub fn decl_name(line: &str) -> Option<&str> {
  const MODS: &[&str] = &["export", "default", "async", "static", "public", "private", "protected", "pub", "pub(crate)", "override", "get", "set", "abstract", "readonly", "unsafe", "const", "let", "var", "final", "virtual", "inline", "extern", "declare"];
  let word_end = |s: &str| s.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(s.len());
  let mut t = line.trim_start();
  let mut marked = false;
  loop {
    let w = &t[..word_end(t)];
    if !w.is_empty() && MODS.contains(&w) && t[w.len()..].starts_with([' ', '\t']) { marked |= !matches!(w, "const" | "let" | "var" | "export" | "default"); t = t[w.len()..].trim_start(); } else { break; }
  }
  fn after<'s>(t: &'s str, kw: &str) -> Option<&'s str> { t.strip_prefix(kw).map(|r| r.trim_start_matches('*').trim_start()) }
  let named = |r: &'_ str| -> Option<usize> { let e = word_end(r); (e > 0).then_some(e) };
  for kw in ["function ", "function* ", "fn ", "def ", "class ", "struct ", "interface ", "trait ", "impl "] {
    if let Some(r) = after(t, kw) { return named(r).map(|e| &r[..e]); }
  }
  if let Some(mut r) = after(t, "func ") {
    if r.starts_with('(') { if let Some(c) = r.find(')') { r = r[c + 1..].trim_start(); } }
    return named(r).map(|e| &r[..e]);
  }
  let e = named(t)?;
  let (w, r) = (&t[..e], t[e..].trim_start());
  if NOT_NAMES.contains(&w) || w.chars().next().is_some_and(|c| c.is_ascii_digit()) { return None; }
  if let Some(v) = r.strip_prefix('=').filter(|v| !v.starts_with('=') && !v.starts_with('>')) {
    let v = v.trim_start();
    return (v.starts_with("function") || v.starts_with("async function") || is_arrow(v)).then_some(w);
  }
  // (After a colon, a function only with a body: `name: () => void` is a type, as in a signature's
  // options, which was taken for what a part's inside of: the user's find, 2026-12-28.)
  if let Some(v) = r.strip_prefix(':') {
    let (v, end) = (v.trim_start(), v.trim_end());
    return (v.starts_with("function") || v.starts_with("async function") || is_arrow(v) && (end.ends_with('{') || end.ends_with("=>") || end.ends_with('('))).then_some(w);
  }
  let end = line.trim_end();
  // (A method marked as one, its parameters over the lines after: `private async createServer(`.)
  if marked && (r.starts_with('(') || r.starts_with('<')) && !line.contains("=>") && !end.ends_with(';') { return Some(w); }
  let method = (r.starts_with('(') || r.starts_with('<')) && end.ends_with('{') && !line.contains("=>")
    && end.rfind(')').is_some_and(|c| { let rest = end[c + 1..end.len() - 1].trim(); rest.is_empty() || rest.starts_with(':') || rest.starts_with("->") || rest.starts_with("throws") });
  method.then_some(w)
}
/// Whether a value is itself an arrow function, `(a) => …`, `async x => …`, `<T>(a: T) => …`, its
/// parameters perhaps going on to the lines after: not one with an arrow function somewhere in it,
/// as `items.map((item) =>`, which was taken for a function declared, so the lines it went on over
/// were taken for its signature, the user's find, 2026-12-28.
fn is_arrow(v: &str) -> bool {
  let v = v.strip_prefix("async").filter(|r| r.starts_with([' ', '(', '<'])).map(str::trim_start).unwrap_or(v);
  if v.starts_with('<') { return v.contains("=>") || !v.contains('>'); }
  if v.starts_with('(') {
    let mut depth = 0;
    for (i, c) in v.char_indices() {
      match c { '(' => depth += 1, ')' => { depth -= 1; if depth == 0 { let rest = v[i + 1..].trim_start(); return rest.starts_with("=>") || rest.starts_with(':') && rest.contains("=>"); } } _ => {} }
    }
    // (Its parameters over the lines after.)
    return true;
  }
  let e = v.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(v.len());
  e > 0 && v[e..].trim_start().starts_with("=>")
}
pub fn declares(line: &str, name: &str) -> bool { decl_name(line) == Some(name) }

fn range(p: &Value) -> (usize, usize) { (p["from"].as_u64().unwrap_or(1) as usize, p["to"].as_u64().unwrap_or(1) as usize) }
fn file(p: &Value) -> &str { p["file"].as_str().unwrap_or("") }
fn short(f: &str) -> &str { f.rsplit('/').next().unwrap_or(f) }

/// What a call on `line` of the part before leads to in the next: the declaration holding the next
/// part, called there or one call further. Its name, as said ("loadConfig() → loadConfigImpl").
fn leads_to(b: &File, name: &str, from: usize, to: usize) -> Option<String> {
  if b.holding(name, from, to).is_some() { return Some(name.to_string()); }
  for n in (1..=b.lines.len()).filter(|&n| declares(b.line(n), name)) {
    let end = b.body_end(n);
    if end <= n { continue; }
    for (_, inner) in b.calls_in(n, end) {
      if inner != name && b.holding(inner, from, to).is_some() { return Some(format!("{name}() → {inner}")); }
    }
  }
  None
}

/// Whether what runs in lines from..=to of a file is done with its function there: it ends at a
/// return or throw, or nothing's left of that function after it but closing brackets and comments.
/// If not, the function's line and name, and the first line of what's left.
fn leaves<'a>(f: &File<'a>, from: usize, to: usize) -> Result<(), (usize, &'a str, usize)> {
  let Some((decl, name)) = f.enclosing(to) else { return Ok(()) };
  let end = f.body_end(decl);
  let idle = |t: &str| t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.chars().all(|c| matches!(c, '}' | ')' | ']' | ';' | ',' | ' '));
  let Some(rest) = (to + 1..end.max(to + 1)).find(|&n| !idle(f.line(n).trim())) else { return Ok(()) };
  let ends = (from..=to).any(|n| { let t = f.line(n).trim_start(); (t.starts_with("return") || t.starts_with("throw ")) && f.statement_end(n) >= to });
  if ends { Ok(()) } else { Err((decl, name, rest)) }
}

/// The parts of what runs checked, each after the first saying how it's reached; what each says, as
/// kept (`via`), or what's wrong, for the AI to put right.
pub fn check(parts: &[Value], files: &HashMap<String, File>) -> Result<Vec<Value>, String> {
  let mut out = vec![Value::Null];
  // The calls still running, innermost last: (file, line, name).
  let mut running: Vec<(String, usize, String)> = Vec::new();
  for i in 1..parts.len() {
    let (a, b) = (&parts[i - 1], &parts[i]);
    let ((fa, fb), (from_a, to_a), (from_b, to_b)) = ((file(a), file(b)), range(a), range(b));
    let (Some(ca), Some(cb)) = (files.get(fa), files.get(fb)) else { return Err(format!("part {}: its file couldn’t be read", i + 1)) };
    let say = |e: String| format!("part {} ({} lines {from_b}–{to_b}): {e}", i + 1, short(fb));
    let calls = || { let c = ca.calls_in(from_a, to_a); if c.is_empty() { "there are none".to_string() } else { c.iter().map(|(l, n)| format!("{n} (line {l})")).collect::<Vec<_>>().join(", ") } };
    let inside = || match cb.enclosing(from_b) { Some((l, n)) => format!("its lines are inside {n}, declared on line {l} of {}", short(fb)), None => format!("its lines aren’t inside a function of {}", short(fb)) };
    let via = &b["via"];
    if via.is_null() {
      return Err(say(format!("via is needed: how it’s reached from part {i}: {{\"line\", \"calls\"}} for a call there (calls in part {i}: {}), \"returns\" for back after a call returns, \"next\" for on down the same file, or {{\"callback\"}}", calls())));
    }
    match via.as_str() {
      Some("next") => {
        if fa != fb || from_b <= to_a { return Err(say(format!("\"next\" is on down the same file from where part {i} ends (line {to_a} of {}): a call is {{\"line\", \"calls\"}}, and coming back is \"returns\"", short(fa)))); }
        out.push(json!("next"));
      }
      Some("returns") => {
        let Some(k) = running.iter().rposition(|(f, l, _)| f == fb && from_b > *l) else {
          let open = if running.is_empty() { "none is".to_string() } else { running.iter().map(|(f, l, n)| format!("{n} ({} line {l})", short(f))).collect::<Vec<_>>().join(", ") + " are" };
          return Err(say(format!("\"returns\" is back in a file after a call made there earlier returns, but no call in {} before line {from_b} is still running: {open}", short(fb))));
        };
        let name = running[k].2.clone();
        // (Back only once what ran has finished: the part before ends at a return or throw, or with
        // nothing left of its function after it. One ending part way, its function going on, was
        // taken back, the rest of it never shown: the user's find, 2026-12-28.)
        if let Err((decl, f_name, rest)) = leaves(ca, from_a, to_a) {
          return Err(format!("part {i} ({} lines {from_a}–{to_a}) is followed by \"returns\", but {f_name} (declared on line {decl}) goes on after line {to_a}, at line {rest}, and returns later: add parts for what runs from line {rest} on to where it returns or throws (with via \"next\", or a call's), or end part {i} at a return or throw", short(fa)));
        }
        running.truncate(k);
        out.push(json!({ "returns": name }));
      }
      Some(other) => return Err(say(format!("via {} isn’t one: {{\"line\", \"calls\"}}, \"returns\", \"next\" or {{\"callback\"}}", json!(other)))),
      None if via["branch"].is_string() => {
        // (One way of a fork: on in the same function, after where it branches, from a part ending
        // there: the user's ask, 2026-12-28.)
        let line = via["line"].as_u64().unwrap_or(0) as usize;
        let when = via["branch"].as_str().unwrap_or("");
        if fa != fb { return Err(say(format!("a branch goes on in the same file as where it branches ({} line {line})", short(fa)))); }
        let text = ca.line(line);
        if !BRANCHING.iter().any(|w| text.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|x| x == *w)) {
          return Err(say(format!("line {line} of {} doesn’t branch (`{}`): a fork's line is its if, switch, match or try", short(fa), text.trim())));
        }
        let head = ca.signature_end(line).max(line);
        if to_a > head { return Err(format!("part {i} ({} lines {from_a}–{to_a}) goes on past where it branches on line {line}: end it at line {head}, and start each way's parts after it", short(fa))); }
        if from_b <= line || ca.enclosing(from_b).map(|e| e.0) != ca.enclosing(line).map(|e| e.0) { return Err(say(format!("the way {} goes on after line {line}, inside the same function", json!(when)))); }
        out.push(json!({ "branch": when, "line": line }));
      }
      None if via["callback"].is_string() => {
        let name = via["callback"].as_str().unwrap_or("").trim();
        let seen = parts[..i].iter().any(|p| { let (f, t) = range(p); files.get(file(p)).is_some_and(|c| (f..=t).any(|n| c.line(n).contains(name))) });
        if name.is_empty() || !seen { return Err(say(format!("callback {} isn’t in the parts before: it’s what they set up to run later, such as a handler or a timer, as it’s written there", json!(name)))); }
        out.push(json!({ "callback": name }));
      }
      None => {
        let line = via["line"].as_u64().unwrap_or(0) as usize;
        let name = via["calls"].as_str().unwrap_or("").trim().trim_end_matches("()");
        if line < from_a || line > to_a { return Err(say(format!("via line {line} isn’t in part {i} (lines {from_a}–{to_a} of {}): the calls in it are {}", short(fa), calls()))); }
        let on: Vec<&str> = ca.calls_in(line, line).into_iter().map(|c| c.1).collect();
        if !on.contains(&name) {
          return Err(say(format!("line {line} of {} doesn’t call {}{}; the calls in part {i} are {}", short(fa), json!(name), if on.is_empty() { String::new() } else { format!(" (it calls {})", on.join(", ")) }, calls())));
        }
        let Some(label) = leads_to(cb, name, from_b, to_b) else {
          return Err(say(format!("{name} doesn’t lead to it: {name} isn’t declared in {} holding those lines, nor calls something that is; {}", short(fb), inside())));
        };
        // (Running's handed over at the call: what follows it is a part of its own, after.)
        let end = ca.statement_end(line);
        if to_a > end {
          return Err(format!("part {i} ({} lines {from_a}–{to_a}) goes on past its call to {name} on line {line}, but running’s handed over there: end part {i} at line {end}, where that call’s statement ends, and put lines {}–{to_a} in a part of their own after what {name} runs, with via \"returns\"", short(fa), end + 1));
        }
        running.push((fa.to_string(), line, name.to_string()));
        out.push(json!({ "line": line, "calls": name, "into": label }));
      }
    }
  }
  Ok(out)
}

/// The words a line branches with.
const BRANCHING: &[&str] = &["if", "else", "elif", "switch", "case", "match", "try", "catch", "except", "when", "select", "guard", "unless"];

/// The other ways what runs could go, in the functions the parts run through, that no part follows:
/// an else, a case, a catch, whose lines no part has and which call something or end differently
/// (return, throw), each with its file, line, last line, its text and what it does.
pub fn unfollowed(parts: &[&Value], files: &HashMap<String, File>) -> Vec<(String, usize, usize, String, String)> {
  let mut out: Vec<(String, usize, usize, String, String)> = Vec::new();
  let mut seen: Vec<(String, usize)> = Vec::new();
  for p in parts {
    let (f, (from, _)) = (file(p), range(p));
    let Some(c) = files.get(f) else { continue };
    let Some((decl, _)) = c.enclosing(from).or_else(|| decl_name(c.line(from)).map(|n| (from, n))) else { continue };
    if seen.contains(&(f.to_string(), decl)) { continue; }
    seen.push((f.to_string(), decl));
    let end = c.body_end(decl);
    let covered = |a: usize, b: usize| parts.iter().any(|q| file(q) == f && { let (x, y) = range(q); x <= b && y >= a });
    let mut n = decl + 1;
    while n < end {
      let t = c.line(n).trim_start().trim_start_matches('}').trim_start();
      let alt = ["else", "elif", "case ", "default:", "catch", "except"].iter().any(|w| t.starts_with(w));
      if !alt { n += 1; continue; }
      let to = c.body_end(n).max(n);
      // (Only at a fork the parts go through: an else or catch whose if or try, the arms before it
      // in its chain, a part has; a case of a switch a part's in.)
      let fork = if t.starts_with("case ") || t.starts_with("default:") { c.holder(n, "switch") } else { c.chain_start(n) };
      if !fork.is_some_and(|s| covered(s, n.saturating_sub(1).max(s))) { n += 1; continue; }
      if out.iter().any(|o| o.0 == f && o.1 == n) { n = to + 1; continue; }
      let calls: Vec<&str> = c.calls_in(n + 1, to).into_iter().map(|x| x.1).collect();
      let ends = (n + 1..=to).any(|k| { let l = c.line(k).trim_start(); l.starts_with("return") || l.starts_with("throw") || l.starts_with("raise") });
      if !covered(n, to) && (!calls.is_empty() || ends) {
        let mut what = String::new();
        if !calls.is_empty() { let mut u: Vec<&str> = Vec::new(); for x in calls { if !u.contains(&x) { u.push(x); } } what += &format!(", calling {}", u.iter().take(4).copied().collect::<Vec<_>>().join(", ")); }
        if ends { what += ", returning or throwing there"; }
        out.push((f.to_string(), n, to, c.line(n).trim().chars().take(60).collect(), what));
        n = to + 1;
        continue;
      }
      n += 1;
    }
  }
  out
}

/// For a card from before parts said how they're reached: the call leading to each from the part
/// before, as best it can be worked out; null where none's found.
pub fn infer(parts: &[Value], files: &HashMap<String, File>) -> Vec<Value> {
  let mut out = vec![Value::Null];
  for w in parts.windows(2) {
    let ((fa, fb), (from_a, to_a), (from_b, to_b)) = ((file(&w[0]), file(&w[1])), range(&w[0]), range(&w[1]));
    let (Some(ca), Some(cb)) = (files.get(fa), files.get(fb)) else { out.push(Value::Null); continue };
    let found = ca.calls_in(from_a, to_a).into_iter().filter(|(l, _)| !(fa == fb && (from_b..=to_b).contains(l))).find_map(|(l, n)| leads_to(cb, n, from_b, to_b).map(|label| (l, n, label)));
    out.push(found.map_or(Value::Null, |(line, name, label)| json!({ "line": line, "calls": name, "into": label })));
  }
  out
}

/// The first line of lines from..=to that runs: past a declaration's signature they start with, and
/// any blank lines and comments after it (a signature isn't run then: the user's view, 2026-12-28).
pub fn first_run(f: &File, from: usize, to: usize) -> usize {
  if from > f.lines.len() || decl_name(f.line(from)).is_none() { return from; }
  let mut n = f.signature_end(from) + 1;
  while n <= to && { let t = f.line(n).trim_start(); t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') || t.starts_with('#') } { n += 1; }
  if n > to { from } else { n }
}

/// The declaration each part's inside of, when it starts below its signature: the lines of that
/// signature, to show above it.
pub fn signature(f: &File, from: usize) -> Option<(usize, usize)> {
  let (decl, _) = f.enclosing(from)?;
  let end = f.signature_end(decl).min(decl + 20);
  (end + 2 < from).then_some((decl, end))
}

#[cfg(test)]
mod tests {
  use super::*;
  fn part(file: &str, from: u64, to: u64, via: Value) -> Value { json!({ "file": file, "from": from, "to": to, "via": via }) }
  const A: &str = "function begin() {\n  const c = loadConfig(\n    dir,\n  )\n  other(c)\n  more()\n}\n";
  const B: &str = "function helper() {\n  return 1\n}\nexport async function loadConfig(dir) {\n  return loadImpl(dir)\n}\nasync function loadImpl(dir) {\n  const env = 1\n  read(env)\n  return env\n}\n";
  fn files() -> HashMap<String, File<'static>> { HashMap::from([("a.ts".into(), File::new("a.ts", A)), ("b.ts".into(), File::new("b.ts", B))]) }

  #[test]
  fn declarations_are_told_from_calls() {
    assert_eq!(decl_name("export default async function loadConfig("), Some("loadConfig"));
    assert_eq!(decl_name("  async prepare(): Promise<void> {"), Some("prepare"));
    assert_eq!(decl_name("func (s *Server) Serve(l net.Listener) error {"), Some("Serve"));
    assert_eq!(decl_name("    def handle(self, req):"), Some("handle"));
    assert_eq!(decl_name("  const start = async (opts) => {"), Some("start"));
    assert_eq!(decl_name("  logStartInfo({"), None);
    assert_eq!(decl_name("  const headers = customRoutes.headers.map((item) =>"), None);
    assert_eq!(decl_name("  const run = async () => {"), Some("run"));
    assert_eq!(decl_name("  const each = item => item.x"), Some("each"));
    assert_eq!(decl_name("  const make = ("), Some("make"));
    assert_eq!(decl_name("  const ok = (a: string): boolean => {"), Some("ok"));
    assert_eq!(decl_name("  const n = (a + b) * 2"), None);
    assert_eq!(decl_name("  const load = async function (dir) {"), Some("load"));
    assert_eq!(decl_name("  run(() => {"), None);
    assert_eq!(decl_name("  if (ready) {"), None);
    assert_eq!(decl_name("  onDevServerCleanup: ((listener: () => Promise<void>) => void) | undefined"), None);
    assert_eq!(decl_name("  onReady: () => void"), None);
    assert_eq!(decl_name("  private async createServer("), Some("createServer"));
    assert_eq!(decl_name("  async run("), Some("run"));
    assert_eq!(decl_name("  return run("), None);
    assert_eq!(decl_name("  handle: async (req) => {"), Some("handle"));
    assert_eq!(decl_name("  close: () => {"), Some("close"));
    assert_eq!(decl_name("  } catch (e) {"), None);
  }

  #[test]
  fn statements_come_in_levels_to_step_into() {
    let text = "// top\nconst a = 1\nfor (const x of y) {\n  // why\n  if (x) {\n    go(x)\n  }\n  stop()\n}\nconst s = `${a}`\n";
    let f = File::new("a.ts", text);
    let top = f.levels();
    let spans: Vec<(u64, u64)> = top.as_array().unwrap().iter().map(|r| (r["f"].as_u64().unwrap(), r["t"].as_u64().unwrap())).collect();
    assert_eq!(spans, vec![(1, 2), (3, 9), (10, 10)]);
    let inner = &top[1]["in"][0];
    assert_eq!((inner["f"].as_u64(), inner["t"].as_u64()), (Some(4), Some(8)));
    let rows: Vec<(u64, u64)> = inner["rows"].as_array().unwrap().iter().map(|r| (r["f"].as_u64().unwrap(), r["t"].as_u64().unwrap())).collect();
    assert_eq!(rows, vec![(4, 7), (8, 8)]);
    assert_eq!(inner["rows"][0]["in"][0]["f"].as_u64(), Some(6));
    let class = File::new("a.ts", "export class A extends B<\n  C,\n> {\n  go() {\n    x()\n  }\n}\n");
    assert_eq!((class.levels()[0]["t"].as_u64(), class.levels()[0]["in"][0]["f"].as_u64()), (Some(7), Some(4)));
    let py = File::new("a.py", "def f():\n    if x:\n        go()\n    stop()\n");
    assert_eq!(py.levels()[0]["in"][0]["rows"][0]["in"][0]["f"].as_u64(), Some(3));
  }
  #[test]
  fn statements_and_bodies_end_where_they_do() {
    let a = File::new("a.ts", A);
    assert_eq!(a.statement_end(2), 4);
    assert_eq!(a.body_end(1), 7);
    let b = File::new("b.ts", B);
    assert_eq!(b.enclosing(8), Some((7, "loadImpl")));
    assert_eq!(signature(&b, 10), Some((7, 7)));
    assert_eq!(first_run(&b, 7, 11), 8);
    assert_eq!(first_run(&b, 8, 11), 8);
    let c = File::new("c.ts", "export function go({\n  dir,\n}: {\n  dir: string\n}) {\n  // first\n\n  run(dir)\n}\n");
    assert_eq!(first_run(&c, 1, 9), 8);
    let d = File::new("d.ts", "function f() {\n  if (a) {\n    log(`x ${a} y`)\n  } else {\n    log(`${b}`)\n    more()\n  }\n}\n");
    assert_eq!(d.body_end(1), 8);
    assert_eq!(d.body_end(4), 7);
  }

  #[test]
  fn a_call_must_lead_to_the_next_part_and_end_its_part() {
    let f = files();
    // Right: the call ends part 1, through one call more, then back after it.
    let ok = check(&[part("a.ts", 1, 4, Value::Null), part("b.ts", 8, 10, json!({ "line": 2, "calls": "loadConfig" })), part("a.ts", 5, 6, json!("returns"))], &f).unwrap();
    assert_eq!(ok[1]["into"], "loadConfig() → loadImpl");
    assert_eq!(ok[2], json!({ "returns": "loadConfig" }));
    // Its part going on past the call.
    let e = check(&[part("a.ts", 1, 6, Value::Null), part("b.ts", 8, 10, json!({ "line": 2, "calls": "loadConfig" }))], &f).unwrap_err();
    assert!(e.contains("end part 1 at line 4") && e.contains("lines 5–6"), "{e}");
    // The wrong line, a name not called, a call that doesn't lead there, no via, nothing to return from.
    assert!(check(&[part("a.ts", 1, 4, Value::Null), part("b.ts", 8, 10, json!({ "line": 3, "calls": "loadConfig" }))], &f).unwrap_err().contains("loadConfig (line 2)"));
    assert!(check(&[part("a.ts", 1, 4, Value::Null), part("b.ts", 8, 10, json!({ "line": 2, "calls": "load" }))], &f).unwrap_err().contains("doesn’t call"));
    assert!(check(&[part("a.ts", 5, 5, Value::Null), part("b.ts", 8, 10, json!({ "line": 5, "calls": "other" }))], &f).unwrap_err().contains("inside loadImpl, declared on line 7"));
    assert!(check(&[part("a.ts", 1, 4, Value::Null), part("b.ts", 8, 10, Value::Null)], &f).unwrap_err().contains("via is needed"));
    assert!(check(&[part("a.ts", 1, 4, Value::Null), part("a.ts", 5, 6, json!("returns"))], &f).unwrap_err().contains("still running"));
    // (Back from loadImpl while it's still going: line 8 isn't its end.)
    assert!(check(&[part("a.ts", 1, 4, Value::Null), part("b.ts", 8, 8, json!({ "line": 2, "calls": "loadConfig" })), part("a.ts", 5, 6, json!("returns"))], &f).unwrap_err().contains("goes on after line 8"));
    assert!(check(&[part("a.ts", 1, 2, Value::Null), part("a.ts", 5, 6, json!("next"))], &f).is_ok());
  }

  #[test]
  fn old_cards_have_their_calls_worked_out() {
    let f = files();
    let v = infer(&[part("a.ts", 1, 6, Value::Null), part("b.ts", 8, 10, Value::Null)], &f);
    assert_eq!(v[1], json!({ "line": 2, "calls": "loadConfig", "into": "loadConfig() → loadImpl" }));
  }
}
