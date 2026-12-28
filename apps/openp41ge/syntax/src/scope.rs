//! What each name means: the declaration it refers to in its scope, worked out from the tokens
//! (lex.rs), so that a caret on a variable finds that variable and not another spelled the same.
//!
//! One way for the languages with braces (Rust, JavaScript and TypeScript, Java, C and C++, Go,
//! PHP): scopes are blocks, functions' parameters, closures', for loops' and match arms'; each
//! language says what declares a name (let, const, a typed declaration, :=, a parameter...) and
//! whether a declaration is seen before it (hoisted) or only after it (Rust's let, shadowing
//! another). Python's scopes are its functions, classes (not seen from their methods), lambdas and
//! comprehensions, by indentation; Ruby's def, class and module bodies see nothing outside them,
//! its blocks see out. A name no declaration in the file claims is one with every other such name
//! spelled the same (a global, an import's, a builtin), and so is a property, after its dot.
//! Where a language doesn't scope its names (the shell, SQL, HCL and the markup languages), names
//! spelled the same are one.

use std::collections::HashMap;

use crate::lang::Lang;
use crate::{Kind, Token};

pub fn resolve(lang: Lang, text: &str, toks: &mut [Token]) -> u32 {
  match lang {
    Lang::Rust | Lang::JavaScript | Lang::TypeScript | Lang::Java | Lang::C | Lang::Cpp | Lang::Go | Lang::Php => Scoper::new(lang, text, toks).braces(),
    Lang::Python => Scoper::new(lang, text, toks).python(),
    Lang::Ruby => Scoper::new(lang, text, toks).ruby(),
    _ => by_name(lang, text, toks),
  }
}

/// Names spelled the same, one binding, apart by what they are (a key isn't a tag).
fn by_name(lang: Lang, text: &str, toks: &mut [Token]) -> u32 {
  let mut ids: HashMap<(u8, String), u32> = HashMap::new();
  for t in toks.iter_mut().filter(|t| t.kind.named()) {
    let mut name = text[t.start..t.end].trim_matches(['"', '\'']).to_string();
    let class = match t.kind {
      Kind::Variable | Kind::Parameter => { name = name.trim_start_matches(['$', '&', '*']).to_string(); 0 }
      Kind::Label => { name = name.trim_start_matches(['&', '*', '\'']).to_string(); 1 }
      Kind::Tag => { name = name.to_ascii_lowercase(); 2 }
      Kind::Property => 3,
      Kind::Attribute => 4,
      Kind::Type => 5,
      Kind::Function => 6,
      _ => 7,
    };
    if matches!(lang, Lang::Sql) { name = name.to_ascii_lowercase(); }
    let n = ids.len() as u32;
    t.binding = Some(*ids.entry((class, name)).or_insert(n));
  }
  ids.len() as u32
}

struct Scope { parent: Option<usize>, start: usize, end: usize, func: bool, gate: bool, class: bool }
struct Decl { name: String, scope: usize, at: usize, active: usize, hoisted: bool, param: bool }

struct Scoper<'a> {
  lang: Lang,
  text: &'a str,
  toks: &'a mut [Token],
  /// The tokens that aren't comments, by their place among those.
  sig: Vec<usize>,
  /// A bracket's mate, by place in `sig`.
  mate: Vec<usize>,
  scopes: Vec<Scope>,
  decls: Vec<Decl>,
  /// Which declaration a token is, by its place in `sig`.
  declares: HashMap<usize, usize>,
  /// Tokens that aren't variables: a key, a field, a path's item.
  keys: Vec<bool>,
}

const NONE: usize = usize::MAX;

impl<'a> Scoper<'a> {
  fn new(lang: Lang, text: &'a str, toks: &'a mut [Token]) -> Self {
    let sig: Vec<usize> = (0..toks.len()).filter(|&i| toks[i].kind != Kind::Comment).collect();
    let mut mate = vec![NONE; sig.len()];
    let mut stack: Vec<usize> = Vec::new();
    for (p, &i) in sig.iter().enumerate() {
      let t = &text[toks[i].start..toks[i].end];
      if toks[i].kind != Kind::Punctuation && toks[i].kind != Kind::Operator { continue; }
      match t {
        "(" | "[" | "{" | "${" | "#{" => stack.push(p),
        ")" | "]" | "}" => { if let Some(o) = stack.pop() { mate[o] = p; mate[p] = o; } }
        _ => {}
      }
    }
    let n = sig.len();
    let mut s = Scoper { lang, text, toks, sig, mate, scopes: Vec::new(), decls: Vec::new(), declares: HashMap::new(), keys: vec![false; n] };
    s.scopes.push(Scope { parent: None, start: 0, end: n.saturating_sub(1), func: true, gate: false, class: false });
    s
  }
  fn n(&self) -> usize { self.sig.len() }
  fn t(&self, p: usize) -> &'a str { if p >= self.sig.len() { return ""; } let t = &self.toks[self.sig[p]]; &self.text[t.start..t.end] }
  fn kind(&self, p: usize) -> Kind { if p >= self.sig.len() { return Kind::Punctuation; } self.toks[self.sig[p]].kind }
  fn is(&self, p: usize, w: &str) -> bool { self.t(p) == w }
  /// A name a declaration could be.
  fn name_like(&self, p: usize) -> bool { matches!(self.kind(p), Kind::Variable | Kind::Parameter | Kind::Function) }
  fn prev(&self, p: usize) -> usize { if p == 0 { NONE } else { p - 1 } }
  /// Whether a token begins a new line.
  fn new_line(&self, p: usize) -> bool { p == 0 || p >= self.n() || self.text[self.toks[self.sig[p - 1]].end..self.toks[self.sig[p]].start].contains('\n') }
  fn scope(&mut self, start: usize, end: usize, func: bool) -> usize { self.scopes.push(Scope { parent: None, start, end, func, gate: false, class: false }); self.scopes.len() - 1 }
  fn declare(&mut self, p: usize, scope: usize, active: usize, hoisted: bool, param: bool) {
    if p >= self.n() || self.declares.contains_key(&p) { return; }
    let name = self.t(p).to_string();
    self.decls.push(Decl { name, scope, at: p, active, hoisted, param });
    self.declares.insert(p, self.decls.len() - 1);
  }
  /// The innermost scope a token's in, of those made so far (while declaring).
  fn innermost(&self, p: usize) -> usize {
    let mut best = 0;
    for (i, s) in self.scopes.iter().enumerate() { if s.start <= p && p <= s.end && s.end - s.start <= self.scopes[best].end - self.scopes[best].start { best = i; } }
    best
  }
  fn func_of(&self, p: usize) -> usize {
    let mut best = 0;
    for (i, s) in self.scopes.iter().enumerate() { if s.func && s.start <= p && p <= s.end && s.end - s.start <= self.scopes[best].end - self.scopes[best].start { best = i; } }
    best
  }
  /// From `p`, the first of these tokens at the same depth (not inside brackets opened after `p`),
  /// or the close of the group `p` is in; or the end.
  fn ahead(&self, mut p: usize, stops: &[&str]) -> usize {
    while p < self.n() {
      let t = self.t(p);
      if stops.contains(&t) && matches!(self.kind(p), Kind::Punctuation | Kind::Operator | Kind::Keyword) { return p; }
      if matches!(t, ")" | "]" | "}") && matches!(self.kind(p), Kind::Punctuation) { return p; }
      if self.mate[p] != NONE && self.mate[p] > p { p = self.mate[p] + 1; continue; }
      p += 1;
    }
    self.n()
  }
  /// Where an expression from `p` ends: a , ; or the close of the group it's in, at its depth (or,
  /// with `lines`, the end of its line, for a language whose statements end with them).
  fn expression_end(&self, mut p: usize, lines: bool) -> usize {
    let start = p;
    while p < self.n() {
      let t = self.t(p);
      if p > start && lines && self.new_line(p) && !matches!(self.t(p - 1), "," | "(" | "[" | "{" | "=>" | "=" | "+" | "-" | "*" | "/" | "&&" | "||" | "?" | ":" | ".") && !matches!(t, "." | "?." | ")" | "]" | "}" | "&&" | "||" | "?" | ":") { return p - 1; }
      if matches!(t, "," | ";") && self.kind(p) == Kind::Punctuation { return p.saturating_sub(1); }
      if matches!(t, ")" | "]" | "}") && self.kind(p) == Kind::Punctuation && (self.mate[p] == NONE || self.mate[p] < start) { return p.saturating_sub(1); }
      if self.mate[p] != NONE && self.mate[p] > p { p = self.mate[p] + 1; continue; }
      p += 1;
    }
    self.n().saturating_sub(1)
  }
  /// Names declared by a pattern between `from` and `to` (not including it): let's, a parameter's,
  /// a for loop's. Keys (before a : inside braces), types (after a : outside them) and defaults
  /// (after an =) aren't.
  fn pattern(&mut self, from: usize, to: usize, scope: usize, active: usize, hoisted: bool, param: bool) {
    let mut p = from;
    let mut braces: Vec<usize> = Vec::new(); // the brackets open in the pattern
    while p < to && p < self.n() {
      let t = self.t(p);
      let kind = self.kind(p);
      if kind == Kind::Punctuation || kind == Kind::Operator {
        match t {
          "{" | "[" | "(" => { braces.push(p); p += 1; continue; }
          "}" | "]" | ")" => { braces.pop(); p += 1; continue; }
          "=" => {
            // A default: skip it, to the next , or the close of the brackets it's in.
            p += 1;
            while p < to && !(matches!(self.t(p), "," | "}" | "]" | ")") && matches!(self.kind(p), Kind::Punctuation)) { if self.mate[p] != NONE && self.mate[p] > p { p = self.mate[p]; } p += 1; }
            continue;
          }
          ":" if braces.is_empty() || matches!(self.lang, Lang::Python) => {
            // A type annotation: skip it, to an = or , at this depth.
            p += 1;
            while p < to && !(matches!(self.t(p), "=" | ",") && braces.is_empty()) && !(matches!(self.t(p), "," | ")" | "]" | "}") && !braces.is_empty()) { if self.mate[p] != NONE && self.mate[p] > p { p = self.mate[p]; } p += 1; }
            continue;
          }
          _ => { p += 1; continue; }
        }
      }
      if self.name_like(p) {
        let prev = self.t(self.prev(p));
        let next = self.t(p + 1);
        let in_braces = braces.last().is_some_and(|&b| self.is(b, "{"));
        if matches!(prev, "." | "::" | "?." | "->") || matches!(next, "(" | "::" | "!" | ".") && !param || (next == "{" && matches!(self.lang, Lang::Rust)) { p += 1; continue; }
        // (Rust's ref and mut, and a TypeScript parameter's public or readonly, are keywords already.)
        if next == ":" && in_braces { self.keys[p] = true; p += 1; continue; }
        self.declare(p, scope, active, hoisted, param);
      }
      p += 1;
    }
  }
  /// A group's items, split at its commas: (start, end) of each, not including the brackets.
  fn items(&self, open: usize) -> Vec<(usize, usize)> {
    let close = self.mate[open];
    if close == NONE { return vec![]; }
    let mut out = Vec::new();
    let mut s = open + 1;
    let mut p = open + 1;
    while p < close {
      if self.is(p, ",") && self.kind(p) == Kind::Punctuation { out.push((s, p)); s = p + 1; }
      if self.mate[p] != NONE && self.mate[p] > p { p = self.mate[p]; }
      p += 1;
    }
    if s < close { out.push((s, close)); }
    out
  }
  /// The block a function's or a loop's head goes on to (its {, at the same depth), if it comes
  /// before a ; does.
  fn body_after(&self, p: usize) -> Option<usize> {
    let mut q = p;
    while q < self.n() {
      let t = self.t(q);
      if t == "{" && self.kind(q) == Kind::Punctuation { return Some(q); }
      if (t == ";" || t == "}") && self.kind(q) == Kind::Punctuation { return None; }
      if t == "=>" && !matches!(self.lang, Lang::Rust) { return None; }
      if self.mate[q] != NONE && self.mate[q] > q && t != "{" { q = self.mate[q] + 1; continue; }
      q += 1;
    }
    None
  }

  // --- The languages with braces -------------------------------------------------------------------

  fn braces(mut self) -> u32 {
    let n = self.n();
    // Every block a scope.
    for p in 0..n { if matches!(self.t(p), "{" | "${") && self.kind(p) == Kind::Punctuation && self.mate[p] != NONE { let e = self.mate[p]; self.scope(p, e, false); } }
    let mut p = 0;
    while p < n {
      match self.lang {
        Lang::Rust => self.rust_at(p),
        Lang::JavaScript | Lang::TypeScript => self.js_at(p),
        Lang::Go => self.go_at(p),
        Lang::Php => self.php_at(p),
        _ => self.c_at(p),
      }
      p += 1;
    }
    self.finish()
  }

  fn rust_at(&mut self, p: usize) {
    let t = self.t(p);
    let kind = self.kind(p);
    // A struct's fields, declared or given, x: in Name { x: ... }: keys, with where they're read.
    if self.name_like(p) && self.is(p + 1, ":") && !self.declares.contains_key(&p) {
      if let Some(o) = (0..p).rev().find(|&q| self.is(q, "{") && self.mate[q] != NONE && self.mate[q] > p) {
        if matches!(self.kind(self.prev(o)), Kind::Type) || matches!(self.t(self.prev(o)), "union") { self.keys[p] = true; }
      }
    }
    if kind == Kind::Keyword {
      match t {
        "let" => {
          let end = self.ahead(p + 1, &["=", ";", "else"]);
          // (if let and while let: seen in their block; a let statement, after it ends.)
          let guarded = matches!(self.t(self.prev(p)), "if" | "while" | "&&");
          let (scope, active) = if guarded {
            match self.body_after(end) { Some(b) => { let e = self.mate[b]; (self.scope(p, e, false), b) } None => (self.innermost(p), end) }
          } else { (self.innermost(p), self.ahead(end, &[";"])) };
          self.pattern(p + 1, end, scope, active, false, false);
        }
        "fn" => {
          if self.name_like(p + 1) || self.kind(p + 1) == Kind::Function { let s = self.innermost(p); self.declare(p + 1, s, 0, true, false); }
          let open = (p + 1..(p + 40).min(self.n())).find(|&q| self.is(q, "(") && self.kind(q) == Kind::Punctuation);
          if let Some(open) = open { self.params(open); }
        }
        "for" => {
          let end = self.ahead(p + 1, &["in"]);
          if self.is(end, "in") {
            if let Some(b) = self.body_after(end) { let e = self.mate[b]; let s = self.scope(p, e, false); self.pattern(p + 1, end, s, b, false, false); }
          }
        }
        "struct" | "enum" | "trait" | "type" | "union" | "mod" | "const" | "static" | "macro_rules" => {
          let q = if self.is(p + 1, "mut") { p + 2 } else { p + 1 };
          if matches!(self.kind(q), Kind::Type | Kind::Variable | Kind::Constant | Kind::Function | Kind::Macro) && !self.is(q, "fn") { let s = self.innermost(p); self.declare(q, s, 0, true, false); }
        }
        "use" => {
          let end = self.ahead(p + 1, &[";"]);
          let s = self.innermost(p);
          let mut q = p + 1;
          while q < end {
            if matches!(self.kind(q), Kind::Variable | Kind::Type | Kind::Function | Kind::Constant | Kind::Macro) && matches!(self.t(q + 1), "," | ";" | "}" | "as") && !self.is(self.prev(q), "as") || self.is(self.prev(q), "as") { if !self.is(q + 1, "as") { self.declare(q, s, 0, true, false); } }
            q += 1;
          }
        }
        "match" => {
          // Each arm's pattern, seen in its arm.
          if let Some(b) = self.body_after(p + 1) {
            let close = self.mate[b];
            let mut arm = b + 1;
            while arm < close {
              let arrow = self.ahead(arm, &["=>"]);
              if !self.is(arrow, "=>") || arrow >= close { break; }
              let body_end = if self.is(arrow + 1, "{") && self.mate[arrow + 1] != NONE { self.mate[arrow + 1] } else { self.expression_end(arrow + 1, false) };
              let s = self.scope(arm, body_end, false);
              // (A guard's if: its words are references.)
              let pat_end = (arm..arrow).find(|&q| self.is(q, "if") && self.kind(q) == Kind::Keyword).unwrap_or(arrow);
              self.pattern(arm, pat_end, s, arm, false, false);
              arm = body_end + 1;
              if self.is(arm, ",") { arm += 1; }
            }
          }
        }
        "impl" | "where" => {}
        _ => {}
      }
      return;
    }
    // A closure's parameters: |a, b| where a value goes.
    if (t == "|" || t == "||") && kind == Kind::Operator && self.value_here(p) {
      let close = if t == "||" { p } else { (p + 1..self.n()).find(|&q| self.is(q, "|")).unwrap_or(p) };
      let mut body = close + 1;
      if self.is(body, "->") { body = self.ahead(body, &["{"]); }
      let end = if self.is(body, "{") && self.mate[body] != NONE { self.mate[body] } else { self.expression_end(body, false) };
      let s = self.scope(p, end, true);
      if close > p { self.pattern(p + 1, close, s, p, true, true); }
    }
  }
  /// Whether a value is expected at `p` (so | opens a closure, not an or).
  fn value_here(&self, p: usize) -> bool {
    if p == 0 { return true; }
    let q = p - 1;
    match self.kind(q) {
      Kind::Operator => !matches!(self.t(q), "?"),
      Kind::Punctuation => matches!(self.t(q), "(" | "," | "{" | ";" | "[" | ":" | "=>"),
      Kind::Keyword => matches!(self.t(q), "move" | "return" | "in" | "else" | "async"),
      _ => false,
    }
  }
  /// A function's parameters, in the group at `open`, seen in the function: from its ( to the end
  /// of its body (or of the group, a declaration's with none).
  fn params(&mut self, open: usize) {
    let close = self.mate[open];
    if close == NONE { return; }
    let end = match self.body_after(close + 1) { Some(b) => self.mate[b], None => close };
    let s = self.scope(open, end, true);
    for (a, b) in self.items(open) {
      match self.lang {
        // Go's: the first name of each (a, b int: a and b); C's and Java's: the last before any default or [].
        Lang::Go => { if self.name_like(a) && !self.is(a + 1, ".") { self.declare(a, s, open, true, true); } }
        Lang::C | Lang::Cpp | Lang::Java => {
          let stop = (a..b).find(|&q| matches!(self.t(q), "=" | "[")).unwrap_or(b);
          if let Some(q) = (a..stop).rev().find(|&q| self.name_like(q)) { if stop - a > 1 { self.declare(q, s, open, true, true); } }
        }
        Lang::Php => { for q in a..b { if self.t(q).starts_with('$') { self.declare(q, s, open, true, true); break; } } }
        _ => self.pattern(a, b, s, open, true, true),
      }
    }
  }

  fn js_at(&mut self, p: usize) {
    let t = self.t(p);
    let kind = self.kind(p);
    if kind == Kind::Keyword {
      match t {
        "let" | "const" | "var" => {
          // (for (let i ...) and for (const x of ...): seen in the loop.)
          let in_for = self.is(self.prev(p), "(") && matches!(self.t(self.prev(self.prev(p))), "for");
          let scope = if in_for {
            let open = p - 1;
            let close = self.mate[open];
            let end = match self.body_after(close + 1) { Some(b) => self.mate[b], None => self.expression_end(close + 1, true) };
            self.scope(open, end, false)
          } else if t == "var" { self.func_of(p) } else { self.innermost(p) };
          // Each declarator: its pattern, then (skipped) its value, to a , at this depth.
          let mut q = p + 1;
          loop {
            let end = self.ahead(q, &["=", ",", ";", "in", "of"]);
            let end = end.min(self.expression_end(q, true) + 1);
            self.pattern(q, end, scope, 0, true, false);
            if !self.is(end, "=") { if self.is(end, ",") { q = end + 1; continue; } break; }
            let v = self.expression_end(end + 1, true);
            if self.is(v + 1, ",") { q = v + 2; continue; }
            break;
          }
        }
        "function" => {
          let mut q = p + 1;
          if self.is(q, "*") { q += 1; }
          if self.name_like(q) { let s = self.innermost(p); self.declare(q, s, 0, true, false); q += 1; }
          if self.is(q, "<") { q = self.ahead(q, &["("]); }
          if self.is(q, "(") { self.params(q); }
        }
        "class" | "interface" | "enum" | "type" | "namespace" => {
          if matches!(self.kind(p + 1), Kind::Type | Kind::Variable) { let s = self.innermost(p); self.declare(p + 1, s, 0, true, false); }
        }
        "catch" => {
          if self.is(p + 1, "(") && self.mate[p + 1] != NONE {
            let close = self.mate[p + 1];
            if let Some(b) = self.body_after(close + 1) { let e = self.mate[b]; let s = self.scope(p + 1, e, false); self.pattern(p + 2, close, s, 0, true, true); }
          }
        }
        // (Not import(...) nor import.meta, nor import 'a' that only runs it: nothing's named.)
        "import" if matches!(self.t(p + 1), "(" | ".") || self.kind(p + 1) == Kind::String => {}
        "import" => {
          let end = self.ahead(p + 1, &["from", ";"]);
          let mut q = p + 1;
          while q < end {
            let named = matches!(self.kind(q), Kind::Variable | Kind::Type | Kind::Function | Kind::Constant);
            if named && !self.is(q + 1, "as") && !matches!(self.t(q), "type") { self.declare(q, 0, 0, true, false); }
            q += 1;
          }
        }
        _ => {}
      }
      return;
    }
    // Arrow functions: (a, b) => and a =>.
    if t == "=>" {
      let before = self.prev(p);
      let (open, start) = if self.is(before, ")") && self.mate[before] != NONE { (Some(self.mate[before]), self.mate[before]) }
        else if self.name_like(before) { (None, before) }
        else {
          // (a): T => — a return type between.
          let q = (p.saturating_sub(12)..p).rev().find(|&q| self.is(q, ")") && self.mate[q] != NONE && self.is(q + 1, ":"));
          match q { Some(q) => (Some(self.mate[q]), self.mate[q]), None => return }
        };
      let end = if self.is(p + 1, "{") && self.mate[p + 1] != NONE { self.mate[p + 1] } else { self.expression_end(p + 1, true) };
      let s = self.scope(start, end, true);
      match open { Some(o) => { let close = self.mate[o]; for (a, b) in self.items(o) { self.pattern(a, b.min(close), s, 0, true, true); } } None => self.declare(start, s, 0, true, true) }
      return;
    }
    // Methods, name(params) { ... }, in a class or an object.
    if t == "(" && matches!(self.kind(self.prev(p)), Kind::Function | Kind::Variable | Kind::Property) && self.mate[p] != NONE {
      let close = self.mate[p];
      let after = if self.is(close + 1, ":") { self.ahead(close + 2, &["{", ";"]) } else { close + 1 };
      let name = self.prev(p);
      let before = self.t(self.prev(name));
      if self.is(after, "{") && (matches!(before, "{" | "}" | ";" | "," | "static" | "async" | "get" | "set" | "*" | "public" | "private" | "protected" | "readonly" | "override") || self.new_line(name) && !matches!(before, "=" | "(" | "return" | "&&" | "||" | "?" | ":")) {
        self.keys[name] = true;
        self.params(p);
      }
    }
    // An object's keys, { key: value }.
    if self.name_like(p) && self.is(p + 1, ":") && matches!(self.t(self.prev(p)), "{" | ",") && !self.declares.contains_key(&p) && self.in_object(p) { self.keys[p] = true; }
  }
  /// Whether a token's in braces that are an object or a type's members, not a block.
  fn in_object(&self, p: usize) -> bool {
    let open = (0..p).rev().find(|&q| self.is(q, "{") && self.mate[q] != NONE && self.mate[q] > p);
    match open { None => false, Some(o) => { let b = self.t(self.prev(o)); matches!(b, "=" | "(" | "," | ":" | "[" | "return" | "?" | "=>" | "interface" | "type" | "||" | "&&" | "??") || matches!(self.kind(self.prev(o)), Kind::Type) } }
  }

  fn go_at(&mut self, p: usize) {
    let t = self.t(p);
    let kind = self.kind(p);
    if kind == Kind::Keyword {
      match t {
        "func" => {
          let mut q = p + 1;
          // A method's receiver, then its name.
          if self.is(q, "(") { self.params(q); q = self.mate[q].min(self.n()) + 1; }
          if self.name_like(q) { if self.scopes_at_root(p) { self.declare(q, 0, 0, true, false); } q += 1; }
          if self.is(q, "[") && self.mate[q] != NONE { q = self.mate[q] + 1; }
          if self.is(q, "(") {
            self.params(q);
            // Named results, (n int, err error).
            let c = self.mate[q];
            if c != NONE && self.is(c + 1, "(") { self.params(c + 1); }
          }
        }
        "var" | "const" => {
          let s = self.innermost(p);
          let root = s == 0;
          let groups: Vec<(usize, usize)> = if self.is(p + 1, "(") && self.mate[p + 1] != NONE {
            let close = self.mate[p + 1];
            // One per line.
            let mut out = Vec::new();
            let mut a = p + 2;
            for q in p + 2..=close { if q == close || (q > a && self.new_line(q)) { out.push((a, q)); a = q; } }
            out
          } else { vec![(p + 1, self.expression_end(p + 1, true) + 1)] };
          for (a, b) in groups {
            let stop = (a..b).find(|&q| self.is(q, "=")).unwrap_or(b);
            let mut q = a;
            while q < stop && self.name_like(q) { let active = if root { 0 } else { self.expression_end(q, true) + 1 }; self.declare(q, s, active, root, false); q += 1; if self.is(q, ",") { q += 1; } else { break; } }
          }
        }
        "type" => { if matches!(self.kind(p + 1), Kind::Variable | Kind::Type) { let s = self.innermost(p); self.declare(p + 1, s, 0, true, false); } }
        "for" | "if" | "switch" | "select" => {
          if let Some(b) = self.body_after(p + 1) { let e = self.mate[b]; self.scope(p, e, false); }
        }
        "import" => {}
        _ => {}
      }
      return;
    }
    if t == ":=" {
      // a, b := ...: the names before it, new unless already declared in this scope.
      let mut q = p;
      let mut names = Vec::new();
      while q > 0 {
        let a = q - 1;
        if self.name_like(a) { names.push(a); if a > 0 && self.is(a - 1, ",") { q = a - 1; continue; } }
        break;
      }
      let s = self.innermost(p);
      let active = self.expression_end(p + 1, true) + 1;
      for a in names {
        let known = self.decls.iter().any(|d| d.scope == s && d.name == self.t(a));
        if !known { self.declare(a, s, active, false, false); }
      }
    }
  }
  fn scopes_at_root(&self, p: usize) -> bool { self.innermost(p) == 0 }

  fn php_at(&mut self, p: usize) {
    let t = self.t(p);
    if self.kind(p) == Kind::Keyword {
      match t {
        "function" | "fn" => {
          let mut q = p + 1;
          if self.is(q, "&") { q += 1; }
          if self.name_like(q) && !self.t(q).starts_with('$') { let s = self.innermost(p); self.declare(q, s, 0, true, false); q += 1; }
          if self.is(q, "(") {
            let close = self.mate[q];
            self.params(q);
            // A closure's use ($a): the outer $a, so not declared here.
            if t == "fn" && close != NONE {
              // (An arrow function sees out: its scope isn't a function's for $names.)
              let last = self.scopes.len() - 1;
              self.scopes[last].func = false;
            }
          }
        }
        "class" | "interface" | "trait" | "enum" => { if matches!(self.kind(p + 1), Kind::Type | Kind::Variable) { self.declare(p + 1, 0, 0, true, false); } }
        _ => {}
      }
      return;
    }
    // A $name: the function's, from its first use (PHP's variables are its function's).
    if t.starts_with('$') && self.kind(p) == Kind::Variable && !self.declares.contains_key(&p) {
      let s = self.func_of(p);
      let used = self.decls.iter().any(|d| d.scope == s && d.name == t);
      let in_use = (p.saturating_sub(30)..p).rev().take_while(|&q| !self.is(q, ")") || q + 1 == p).any(|q| self.is(q, "use"));
      if !used && !in_use { self.declare(p, s, 0, true, false); }
    }
  }

  /// C, C++ and Java: typed declarations (int x, Map<K, V> m, char *s), functions with bodies, and
  /// their parameters; lambdas; for loops' and catches' own.
  fn c_at(&mut self, p: usize) {
    let t = self.t(p);
    let kind = self.kind(p);
    if kind == Kind::Keyword && matches!(t, "for" | "catch" | "while" | "if" | "switch" | "try") && self.is(p + 1, "(") && self.mate[p + 1] != NONE {
      let close = self.mate[p + 1];
      let end = match self.body_after(close + 1) { Some(b) => self.mate[b], None => self.expression_end(close + 1, false) + 1 };
      self.scope(p + 1, end, false);
      if t == "catch" { if let Some(q) = (p + 2..close).rev().find(|&q| self.name_like(q)) { let s = self.innermost(p + 1); self.declare(q, s, 0, true, true); } }
      return;
    }
    if kind == Kind::Keyword && matches!(t, "class" | "interface" | "enum" | "record" | "struct" | "union" | "namespace") {
      if matches!(self.kind(p + 1), Kind::Type | Kind::Variable) { let s = self.innermost(p); self.declare(p + 1, s, 0, true, false); }
      return;
    }
    // Lambdas: (a, b) -> and x -> (Java); [..](a, b) { (C++).
    if t == "->" && matches!(self.lang, Lang::Java) {
      let before = self.prev(p);
      let end = if self.is(p + 1, "{") && self.mate[p + 1] != NONE { self.mate[p + 1] } else { self.expression_end(p + 1, false) };
      if self.is(before, ")") && self.mate[before] != NONE { let o = self.mate[before]; let s = self.scope(o, end, true); for (a, b) in self.items(o) { if let Some(q) = (a..b).rev().find(|&q| self.name_like(q)) { self.declare(q, s, 0, true, true); } } }
      else if self.name_like(before) { let s = self.scope(before, end, true); self.declare(before, s, 0, true, true); }
      return;
    }
    if t == "(" && matches!(self.lang, Lang::Cpp) && self.is(self.prev(p), "]") && self.mate[p] != NONE {
      let close = self.mate[p];
      if self.body_after(close + 1).is_some() { self.params(p); }
      return;
    }
    if !self.name_like(p) || self.declares.contains_key(&p) { return; }
    let next = self.t(p + 1);
    let before = self.prev(p);
    if before == NONE || !self.type_ends_at(before) { return; }
    // Where the type it follows starts: a statement's start, or a modifier, before it.
    let start = self.type_start(before);
    let lead = self.t(self.prev(start));
    let leads = self.prev(start) == NONE || matches!(lead, ";" | "{" | "}" | "(" | "," | ":" | ")") && !(lead == ")" && !self.new_line(start)) || matches!(self.kind(self.prev(start)), Kind::Keyword) && matches!(lead, "const" | "static" | "final" | "public" | "private" | "protected" | "extern" | "register" | "volatile" | "inline" | "virtual" | "explicit" | "abstract" | "synchronized" | "transient" | "struct" | "unsigned" | "signed" | "auto" | "typedef" | "constexpr" | "mutable" | "default" | "else" | "do");
    if !leads { return; }
    if next == "(" && self.mate[p + 1] != NONE {
      // A function, if a body follows its parameters.
      let close = self.mate[p + 1];
      let mut after = close + 1;
      while matches!(self.t(after), "const" | "override" | "final" | "noexcept" | "throws") || (matches!(self.kind(after), Kind::Type | Kind::Variable) && self.is(after - 1, "throws")) || self.is(after, ",") && self.is(after - 2, "throws") { after += 1; }
      if self.is(after, "{") || self.is(after, ";") && lead != "(" {
        let s = self.innermost(p);
        self.declare(p, s, 0, true, false);
        self.params(p + 1);
      }
      return;
    }
    if !matches!(next, "=" | ";" | "," | ")" | "[" | ":" | "{") { return; }
    // (In a function's parameters, they're its, made when it was.)
    if lead == "(" && next != "=" && self.mate.get(self.prev(start)).is_some_and(|&c| c != NONE) && self.in_params(start) { return; }
    let s = self.innermost(p);
    let active = if s == 0 || self.class_scope(s) { 0 } else { self.ahead(p + 1, &[";"]) };
    self.declare(p, s, active, active == 0, false);
    // int a = 1, b = 2;: the rest of its names.
    if matches!(next, "=" | ",") && lead != "(" {
      let mut q = p + 1;
      let end = self.ahead(p + 1, &[";"]);
      while q < end {
        if self.is(q, ",") && self.name_like(q + 1) && matches!(self.t(q + 2), "=" | ";" | "," | "[") { self.declare(q + 1, s, active, active == 0, false); }
        if self.mate[q] != NONE && self.mate[q] > q { q = self.mate[q]; }
        q += 1;
      }
    }
  }
  /// Whether a type ends at `p` (so a name after it is declared): a type's name, a > closing its
  /// arguments, *, &, or [].
  fn type_ends_at(&self, p: usize) -> bool {
    match self.kind(p) {
      Kind::Type => true,
      Kind::Variable => matches!(self.lang, Lang::C | Lang::Cpp | Lang::Java),
      Kind::Keyword => matches!(self.t(p), "auto" | "var" | "unsigned" | "signed" | "struct"),
      Kind::Operator | Kind::Punctuation => matches!(self.t(p), ">" | ">>" | "*" | "&" | "&&" | "**" | "]" | "...") && (self.t(p) != "]" || self.is(p.saturating_sub(1), "[")),
      _ => false,
    }
  }
  /// Where the type ending at `p` starts: back over its names, ::, <...>, *, & and [].
  fn type_start(&self, mut p: usize) -> usize {
    loop {
      let t = self.t(p);
      let q = match t {
        ">" | ">>" => { let mut depth = if t == ">>" { 2 } else { 1 }; let mut q = p; while q > 0 && depth > 0 { q -= 1; match self.t(q) { ">" => depth += 1, ">>" => depth += 2, "<" => depth -= 1, ";" | "{" | "}" | "=" => return p, _ => {} } } q }
        "]" => p.saturating_sub(1),
        _ => p,
      };
      if q == 0 { return 0; }
      let b = q - 1;
      if matches!(self.t(b), "::" | "." | "*" | "&" | "const" | "unsigned" | "signed" | "long" | "short" | "struct" | "enum") || (matches!(self.t(q), "*" | "&" | "&&" | "**" | "::" | ".") && matches!(self.kind(b), Kind::Type | Kind::Variable | Kind::Keyword | Kind::Operator)) {
        p = b;
        if matches!(self.t(p), "::" | ".") && p > 0 { p -= 1; }
        continue;
      }
      if matches!(self.kind(b), Kind::Type) && matches!(self.kind(q), Kind::Type) { p = b; continue; }
      return q;
    }
  }
  fn in_params(&self, p: usize) -> bool {
    let open = (0..p).rev().find(|&q| self.is(q, "(") && self.mate[q] != NONE && self.mate[q] >= p);
    open.is_some_and(|o| o > 0 && self.name_like(o - 1) && self.declares.contains_key(&(o - 1)))
  }
  fn class_scope(&self, s: usize) -> bool {
    let b = self.scopes[s].start;
    (b.saturating_sub(12)..b).any(|q| matches!(self.t(q), "class" | "struct" | "interface" | "enum" | "record") && self.kind(q) == Kind::Keyword)
  }

  // --- Python ----------------------------------------------------------------------------------------

  fn python(mut self) -> u32 {
    let n = self.n();
    // Each token's logical line's indent, and where each logical line starts.
    let mut depth = 0i32;
    let mut indent = vec![0usize; n];
    let mut starts = vec![false; n];
    let mut cur = 0usize;
    for p in 0..n {
      let begins = depth == 0 && self.new_line(p) && !(p > 0 && self.text[self.toks[self.sig[p - 1]].end..self.toks[self.sig[p]].start].trim_start_matches([' ', '\t']).starts_with('\\'));
      if begins || p == 0 {
        let s = self.toks[self.sig[p]].start;
        let line = self.text[..s].rfind('\n').map_or(0, |i| i + 1);
        cur = self.text[line..s].chars().count();
        starts[p] = true;
      }
      indent[p] = cur;
      match self.t(p) { "(" | "[" | "{" => depth += 1, ")" | "]" | "}" => depth = (depth - 1).max(0), _ => {} }
    }
    // Where the block begun by a statement starting at `p` (with its : at `colon`) ends.
    let block_end = |s: &Scoper, p: usize, colon: usize| -> usize {
      if colon + 1 < n && !starts[colon + 1] { return (colon + 1..n).find(|&q| starts[q]).map_or(n - 1, |q| q - 1); }
      let mut q = colon + 1;
      while q < n { if starts[q] && indent[q] <= indent[p] { return q - 1; } q += 1; }
      let _ = s;
      n - 1
    };
    let mut globals: Vec<(usize, String)> = Vec::new(); // a function's global or nonlocal names
    for p in 0..n {
      let t = self.t(p);
      if self.kind(p) == Kind::Keyword && matches!(t, "def" | "class") {
        let colon = (p + 1..n).find(|&q| self.is(q, ":") && self.depth_zero(p, q)).unwrap_or(n - 1);
        let end = block_end(&self, p, colon);
        let outer = self.innermost(p);
        if self.name_like(p + 1) || matches!(self.kind(p + 1), Kind::Type | Kind::Function) { self.declare(p + 1, outer, 0, true, false); }
        let s = self.scope(p + 1, end, true);
        if t == "class" { self.scopes[s].class = true; }
        if t == "def" && self.is(p + 2, "(") && self.mate[p + 2] != NONE {
          for (a, b) in self.items(p + 2) {
            let mut q = a;
            while matches!(self.t(q), "*" | "**" | "/") && q < b { q += 1; }
            if q < b && self.name_like(q) { self.declare(q, s, 0, true, true); }
          }
        }
        continue;
      }
      if self.kind(p) == Kind::Keyword && t == "lambda" {
        let colon = self.ahead(p + 1, &[":"]);
        let end = self.expression_end(colon + 1, true);
        let s = self.scope(p, end, true);
        let mut q = p + 1;
        while q < colon { if self.name_like(q) && matches!(self.t(q - 1), "lambda" | "," | "*" | "**") { self.declare(q, s, 0, true, true); } q += 1; }
        continue;
      }
      if self.kind(p) == Kind::Keyword && matches!(t, "global" | "nonlocal") {
        let mut q = p + 1;
        while q < n && self.name_like(q) && !starts[q] { globals.push((q, self.t(q).to_string())); self.keys[q] = false; q += 1; if self.is(q, ",") { q += 1; } }
        continue;
      }
      // A comprehension: for ... in, inside brackets, seen in them.
      if self.kind(p) == Kind::Keyword && t == "for" && !starts[p] {
        if let Some(open) = (0..p).rev().find(|&q| matches!(self.t(q), "(" | "[" | "{") && self.mate[q] != NONE && self.mate[q] > p) {
          let close = self.mate[open];
          let s = self.scope(open, close, true);
          let in_ = self.ahead(p + 1, &["in"]);
          self.pattern(p + 1, in_, s, 0, true, false);
          continue;
        }
      }
      if self.kind(p) == Kind::Keyword && (t == "for" || t == "async" && self.is(p + 1, "for")) && starts[p] {
        let f = if t == "async" { p + 1 } else { p };
        let in_ = self.ahead(f + 1, &["in"]);
        let s = self.func_of(p);
        self.pattern(f + 1, in_, s, 0, true, false);
        continue;
      }
      if self.kind(p) == Kind::Keyword && t == "as" && self.name_like(p + 1) { let s = self.func_of(p); self.declare(p + 1, s, 0, true, false); continue; }
      if self.kind(p) == Kind::Keyword && t == "import" {
        // import a.b, c as d; from m import a, b as c.
        let from = (0..p).rev().take_while(|&q| !starts[q] || q == p).last().is_some_and(|q| self.is(q, "from"));
        let mut q = p + 1;
        let s = self.func_of(p);
        while q < n && !starts[q] {
          if self.name_like(q) || self.kind(q) == Kind::Type {
            let first = matches!(self.t(q - 1), "import" | "," | "(");
            if self.is(q + 1, "as") { q += 1; continue; }
            if self.is(q - 1, "as") || first && (from || !self.is(q - 1, ".")) { self.declare(q, s, 0, true, false); }
          }
          q += 1;
        }
        continue;
      }
      if t == ":=" && p > 0 && self.name_like(p - 1) { let s = self.func_of(p); self.declare(p - 1, s, 0, true, false); continue; }
      // Assignments: a, b = ..., x += ..., at a statement's start.
      if starts[p] && (self.name_like(p) || self.is(p, "(") || self.is(p, "[")) {
        let eq = (p..n).take_while(|&q| q == p || !starts[q]).find(|&q| matches!(self.t(q), "=" | "+=" | "-=" | "*=" | "/=" | "//=" | "%=" | "|=" | "&=" | "^=" | ">>=" | "<<=" | "**=" | "@=") && self.depth_zero(p, q));
        let colon = (p..n).take_while(|&q| q == p || !starts[q]).find(|&q| self.is(q, ":") && self.depth_zero(p, q));
        if let Some(eq) = eq.or(colon.filter(|&c| self.name_like(p) && c == p + 1)) {
          let s = self.func_of(p);
          // (Only names, not a.b or a[i].)
          let mut q = p;
          while q < eq {
            if self.name_like(q) && !matches!(self.t(q + 1), "." | "[" | "(") && !matches!(self.t(self.prev(q)), "." ) && !(colon.is_some_and(|c| q > c)) { self.declare(q, s, 0, true, false); }
            q += 1;
          }
        }
      }
    }
    // global and nonlocal: those names in that function are the outer ones.
    for (q, name) in globals {
      let s = self.func_of(q);
      for d in self.decls.iter_mut().filter(|d| d.scope == s && d.name == name) { d.scope = 0; }
    }
    self.finish()
  }
  fn depth_zero(&self, from: usize, to: usize) -> bool {
    let mut d = 0i32;
    for q in from..to { match self.t(q) { "(" | "[" | "{" => d += 1, ")" | "]" | "}" => d -= 1, _ => {} } }
    d == 0
  }

  // --- Ruby ------------------------------------------------------------------------------------------

  fn ruby(mut self) -> u32 {
    let n = self.n();
    // Match each end with what it closes.
    let mut stack: Vec<(usize, &str)> = Vec::new();
    let mut opened: Vec<(usize, usize, &str)> = Vec::new();
    for p in 0..n {
      let t = self.t(p);
      if self.kind(p) != Kind::Keyword { continue; }
      let statement = p == 0 || self.new_line(p) || matches!(self.t(p - 1), ";" | "=" | "(" | "||" | "&&" | "then" | "else" | "begin" | "return");
      match t {
        "def" | "class" | "module" | "do" | "begin" | "case" => stack.push((p, t)),
        "if" | "unless" | "while" | "until" | "for" if statement => stack.push((p, t)),
        "end" => { if let Some((o, k)) = stack.pop() { opened.push((o, p, k)); } }
        _ => {}
      }
    }
    // Blocks with braces too: { |a| ... }.
    for p in 0..n { if self.is(p, "{") && self.mate[p] != NONE && self.is(p + 1, "|") { opened.push((p, self.mate[p], "do")); } }
    for (o, e, k) in opened {
      match k {
        "def" => {
          let s = self.scope(o, e, true);
          self.scopes[s].gate = true;
          // Its name (self.name too), then its parameters, in ( ) or to the line's end.
          let mut q = o + 1;
          if self.is(q, "self") && self.is(q + 1, ".") { q += 2; }
          if self.name_like(q) || self.kind(q) == Kind::Function { self.keys[q] = true; }
          q += 1;
          let end = if self.is(q, "(") && self.mate[q] != NONE { let c = self.mate[q]; q += 1; c } else { (q..n).find(|&x| self.new_line(x) || self.is(x, ";")).unwrap_or(n) };
          self.ruby_params(q, end, s);
        }
        "class" | "module" => { let s = self.scope(o, e, true); self.scopes[s].gate = true; }
        "do" => {
          let s = self.scope(o, e, false);
          let first = o + 1;
          if self.is(first, "|") { let close = (first + 1..e).find(|&x| self.is(x, "|")).unwrap_or(first); self.ruby_params(first + 1, close, s); }
        }
        _ => {}
      }
    }
    // Assignments: a = ..., declared where they're first made (a block's, if not seen outside it).
    for p in 0..n {
      if !(self.name_like(p) && self.is(p + 1, "=") && !self.t(p).starts_with(['@', '$'])) || self.declares.contains_key(&p) || matches!(self.t(self.prev(p)), "." | "::") { continue; }
      let s = self.innermost(p);
      let seen = self.visible(p, self.t(p));
      if !seen { self.declare(p, s, p, false, false); }
    }
    self.finish()
  }
  fn ruby_params(&mut self, from: usize, to: usize, s: usize) {
    let mut q = from;
    while q < to {
      if self.name_like(q) && matches!(self.t(self.prev(q)), "(" | "," | "|" | "*" | "**" | "&") || q == from && self.name_like(q) { self.declare(q, s, 0, true, true); }
      q += 1;
    }
  }
  /// Whether a name's declared where `p` can see it, so far.
  fn visible(&self, p: usize, name: &str) -> bool {
    let mut chain = Vec::new();
    let mut s = self.innermost(p);
    loop {
      chain.push(s);
      if self.scopes[s].gate || s == 0 { break; }
      let parent = (0..self.scopes.len()).filter(|&o| o != s && self.scopes[o].start <= self.scopes[s].start && self.scopes[s].end <= self.scopes[o].end).min_by_key(|&o| self.scopes[o].end - self.scopes[o].start);
      match parent { Some(o) => s = o, None => break }
    }
    self.decls.iter().any(|d| d.name == name && chain.contains(&d.scope) && (d.hoisted || d.active <= p))
  }

  // --- Then, for every language ---------------------------------------------------------------------

  /// Each scope's parent, each name's declaration, and the bindings given to the tokens.
  fn finish(mut self) -> u32 {
    let n = self.n();
    // Parents: the smallest scope around each (scopes sorted by where they start, longest first).
    let mut order: Vec<usize> = (0..self.scopes.len()).collect();
    order.sort_by_key(|&i| (self.scopes[i].start, std::cmp::Reverse(self.scopes[i].end)));
    let mut stack: Vec<usize> = Vec::new();
    for &i in &order {
      while let Some(&top) = stack.last() { if self.scopes[top].end < self.scopes[i].start || (top != 0 && self.scopes[top].end < self.scopes[i].end) { stack.pop(); } else { break; } }
      self.scopes[i].parent = stack.last().copied().filter(|&t| t != i);
      stack.push(i);
    }
    // Each token's innermost scope, sweeping.
    let mut inner = vec![0usize; n];
    let mut active: Vec<usize> = Vec::new();
    let mut next = 0;
    for (p, slot) in inner.iter_mut().enumerate() {
      while next < order.len() && self.scopes[order[next]].start <= p { active.push(order[next]); next += 1; }
      while let Some(&top) = active.last() { if self.scopes[top].end < p { active.pop(); } else { break; } }
      *slot = active.iter().rev().copied().find(|&s| self.scopes[s].end >= p).unwrap_or(0);
    }
    // Declarations by scope and name.
    let mut by: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
    for (i, d) in self.decls.iter().enumerate() { by.entry((d.scope, d.name.as_str())).or_default().push(i); }
    let mut free: HashMap<(u8, String), u32> = HashMap::new();
    let base = self.decls.len() as u32;
    let mut binding: Vec<Option<u32>> = vec![None; n];
    let mut kind_of: Vec<Option<Kind>> = vec![None; n];
    for p in 0..n {
      let k = self.kind(p);
      if !k.named() { continue; }
      if let Some(&d) = self.declares.get(&p) {
        binding[p] = Some(d as u32);
        if self.decls[d].param { kind_of[p] = Some(Kind::Parameter); }
        continue;
      }
      let prev = self.t(self.prev(p));
      let name = self.t(p);
      let property = self.keys[p] || matches!(k, Kind::Property) || matches!(prev, "." | "?." | "->" | "::") && !matches!(self.lang, Lang::Php if name.starts_with('$'));
      if property || matches!(k, Kind::Tag | Kind::Attribute | Kind::Label | Kind::Decorator) {
        let len = free.len() as u32;
        let class = match k { Kind::Tag => 2, Kind::Attribute => 3, Kind::Label => 4, Kind::Decorator => 5, _ => 1 };
        binding[p] = Some(base + *free.entry((class, name.to_string())).or_insert(len));
        continue;
      }
      // The nearest scope out from here with it declared, seen from here.
      let mut s = Some(inner[p]);
      let mut found = None;
      let mut crossed_function = false;
      while let Some(sc) = s {
        // (Python: a class's names aren't seen from the functions in it.)
        let skip = self.scopes[sc].class && crossed_function;
        if !skip {
          if let Some(list) = by.get(&(sc, name)) {
            found = list.iter().copied().filter(|&d| { let d = &self.decls[d]; d.hoisted || d.active <= p }).max_by_key(|&d| (self.decls[d].active, self.decls[d].at));
            if found.is_some() { break; }
          }
        }
        if self.scopes[sc].gate { break; }
        if self.scopes[sc].func { crossed_function = true; }
        s = self.scopes[sc].parent;
      }
      match found {
        Some(d) => { binding[p] = Some(d as u32); if self.decls[d].param && k == Kind::Variable { kind_of[p] = Some(Kind::Parameter); } }
        None => { let len = free.len() as u32; binding[p] = Some(base + *free.entry((0, name.to_string())).or_insert(len)); }
      }
    }
    for p in 0..n {
      let t = &mut self.toks[self.sig[p]];
      t.binding = binding[p];
      if let Some(k) = kind_of[p] { t.kind = k; }
    }
    base + free.len() as u32
  }
}

#[cfg(test)]
mod tests {
  use crate::{analyse, Lang};

  /// Which occurrences of `word` (as a token, counted from 0) a caret on the `nth` finds.
  fn same(lang: Lang, text: &str, word: &str, nth: usize) -> Vec<usize> {
    let a = analyse(lang, text);
    let all: Vec<_> = a.tokens.iter().filter(|t| &text[t.start..t.end] == word).collect();
    let b = all.get(nth).unwrap_or_else(|| panic!("no {word} #{nth}")).binding.expect("a binding");
    all.iter().enumerate().filter(|(_, t)| t.binding == Some(b)).map(|(i, _)| i).collect()
  }
  /// Whether two tokens (by their words and which occurrence) are one binding.
  fn one(lang: Lang, text: &str, a: (&str, usize), b: (&str, usize)) -> bool {
    let an = analyse(lang, text);
    let find = |(w, n): (&str, usize)| an.tokens.iter().filter(|t| &text[t.start..t.end] == w).nth(n).unwrap().binding;
    find(a).is_some() && find(a) == find(b)
  }

  #[test]
  fn imports_that_name_nothing() {
    // (Next.js's next-start.ts, the user's find, 2026-12-28: no semicolons, and import() before.)
    let js = "import './a'\nimport { b } from './b'\nasync function f() {\n  const i = await import('i')\n  if (i) {\n    const wait = false\n    try { i.open(wait) } catch (e) {}\n  }\n}\nconst m = import.meta.url\n";
    assert_eq!(same(Lang::TypeScript, js, "wait", 0), vec![0, 1]);
    assert_eq!(same(Lang::TypeScript, js, "b", 0), vec![0]);
  }
  #[test]
  fn rust_lets_shadow_and_parameters_are_theirs() {
    let code = "fn f(x: u32, y: u32) -> u32 {\n  let x = x + 1;\n  let z = |x| x * y;\n  z(x)\n}\nfn g() { let x = 2; x }\n";
    assert_eq!(same(Lang::Rust, code, "x", 0), [0, 2]); // the parameter, until the let shadows it
    assert_eq!(same(Lang::Rust, code, "x", 1), [1, 5]); // the let's, after its statement
    assert_eq!(same(Lang::Rust, code, "x", 3), [3, 4]); // the closure's own
    assert_eq!(same(Lang::Rust, code, "y", 0), [0, 1]); // seen in the closure
    assert_eq!(same(Lang::Rust, code, "x", 6), [6, 7]); // another function's
    // A field and where it's read, by name, apart from the variable.
    let code = "struct P { x: i32 }\nfn h(p: P) -> i32 { let x = 1; p.x + x }\n";
    assert_eq!(same(Lang::Rust, code, "x", 0), [0, 2]);
    assert_eq!(same(Lang::Rust, code, "x", 1), [1, 3]);
  }

  #[test]
  fn rust_patterns_loops_and_matches() {
    let code = "fn f(v: Vec<(u8, u8)>) {\n  for (a, b) in v { a; }\n  if let Some(a) = g(b) { a; }\n  match v { Some(b) => b, None => b }\n}\n";
    assert_eq!(same(Lang::Rust, code, "a", 0), [0, 1]);
    assert_eq!(same(Lang::Rust, code, "a", 2), [2, 3]);
    assert_eq!(same(Lang::Rust, code, "b", 1), [1, 4]); // the loop's b has ended: a free name
    assert_eq!(same(Lang::Rust, code, "b", 2), [2, 3]); // the arm's
  }

  #[test]
  fn javascript_scopes() {
    let code = "import { a as b, c } from 'm';\nfunction f(x, { y, z: w } = {}) {\n  const g = (x) => x + y;\n  var v = x;\n  if (v) { let v = 2; v; }\n  return { x: w, c, b };\n}\nclass K { m(x) { return x; } }\n";
    assert_eq!(same(Lang::JavaScript, code, "x", 0), [0, 3]);
    assert_eq!(same(Lang::JavaScript, code, "x", 1), [1, 2]);
    assert_eq!(same(Lang::JavaScript, code, "x", 4), [4]); // a key, not the variable
    assert_eq!(same(Lang::JavaScript, code, "x", 5), [5, 6]);
    assert_eq!(same(Lang::JavaScript, code, "y", 0), [0, 1]);
    assert_eq!(same(Lang::JavaScript, code, "w", 0), [0, 1]);
    assert_eq!(same(Lang::JavaScript, code, "v", 0), [0, 1]);
    assert_eq!(same(Lang::JavaScript, code, "v", 2), [2, 3]);
    assert_eq!(same(Lang::JavaScript, code, "b", 0), [0, 1]);
    assert_eq!(same(Lang::JavaScript, code, "c", 0), [0, 1]);
    let ts = "function f(n: number): number { for (let i = 0; i < n; i++) { n += i; } return i; }";
    assert_eq!(same(Lang::TypeScript, ts, "i", 0), [0, 1, 2, 3]);
    assert_eq!(same(Lang::TypeScript, ts, "i", 4), [4]);
    assert_eq!(same(Lang::TypeScript, ts, "n", 0), [0, 1, 2]);
  }

  #[test]
  fn python_scopes() {
    let code = "import os\nx = 1\ndef f(a, b=x):\n    y = a\n    def g():\n        return y + x\n    return [y for y in a]\nclass C:\n    y = 3\n    def m(self):\n        return y\n";
    assert_eq!(same(Lang::Python, code, "x", 0), [0, 1, 2]);
    assert_eq!(same(Lang::Python, code, "y", 0), [0, 1]);
    assert_eq!(same(Lang::Python, code, "y", 2), [2, 3]); // the comprehension's
    assert_eq!(same(Lang::Python, code, "y", 4), [4]); // a method doesn't see its class's names
    assert_eq!(same(Lang::Python, code, "y", 5), [5]);
    assert_eq!(same(Lang::Python, code, "a", 0), [0, 1, 2]);
  }

  #[test]
  fn c_java_go_php_and_ruby_scopes() {
    let c = "int n = 0;\nint f(int a, char *s) {\n  int b = a, c = 2;\n  for (int i = 0; i < a; i++) { b += i; }\n  return b + c + n + i;\n}\n";
    assert_eq!(same(Lang::C, c, "a", 0), [0, 1, 2]);
    assert_eq!(same(Lang::C, c, "b", 0), [0, 1, 2]);
    assert_eq!(same(Lang::C, c, "c", 0), [0, 1]);
    assert_eq!(same(Lang::C, c, "i", 0), [0, 1, 2, 3]);
    assert_eq!(same(Lang::C, c, "i", 4), [4]);
    assert_eq!(same(Lang::C, c, "n", 0), [0, 1]);
    let java = "class A { int count; void add(List<String> xs) { for (String x : xs) { count++; } xs.forEach(x -> use(x)); } }";
    assert_eq!(same(Lang::Java, java, "count", 0), [0, 1]);
    assert_eq!(same(Lang::Java, java, "x", 0), [0]);
    assert_eq!(same(Lang::Java, java, "x", 1), [1, 2]);
    assert_eq!(same(Lang::Java, java, "xs", 0), [0, 1, 2]);
    let go = "package m\nfunc f(a, b int) (n int) {\n  x := a\n  for i, v := range b { x += i + v }\n  if y := x; y > 0 { n = y }\n  return n\n}\n";
    assert_eq!(same(Lang::Go, go, "a", 0), [0, 1]);
    assert_eq!(same(Lang::Go, go, "b", 0), [0, 1]);
    assert_eq!(same(Lang::Go, go, "n", 0), [0, 1, 2]);
    assert_eq!(same(Lang::Go, go, "x", 0), [0, 1, 2]);
    assert_eq!(same(Lang::Go, go, "y", 0), [0, 1, 2]);
    let php = "<?php\n$a = 1;\nfunction f($b) { $a = $b; return $a; }\necho $a;\n";
    assert_eq!(same(Lang::Php, php, "$a", 0), [0, 3]);
    assert_eq!(same(Lang::Php, php, "$a", 1), [1, 2]);
    let rb = "x = 1\ndef f(a)\n  y = a\n  [1].each do |z|\n    y += z\n  end\n  x\nend\nputs x\n";
    assert_eq!(same(Lang::Ruby, rb, "x", 0), [0, 2]);
    assert_eq!(same(Lang::Ruby, rb, "x", 1), [1]); // def sees nothing outside it
    assert_eq!(same(Lang::Ruby, rb, "y", 0), [0, 1]);
    assert_eq!(same(Lang::Ruby, rb, "z", 0), [0, 1]);
  }

  #[test]
  fn other_languages_match_by_name() {
    let y = "a: &x 1\nb: *x\nc:\n  a: 2\n";
    assert!(one(Lang::Yaml, y, ("&x", 0), ("*x", 0)));
    assert_eq!(same(Lang::Yaml, y, "a", 0), [0, 1]);
    let sh = "x=1\necho \"$x\" $x\n";
    assert!(one(Lang::Shell, sh, ("x", 0), ("$x", 0)) && one(Lang::Shell, sh, ("x", 0), ("$x", 1)));
    assert!(one(Lang::Sql, "SELECT Id FROM t WHERE id = 1", ("Id", 0), ("id", 0)));
  }
}
