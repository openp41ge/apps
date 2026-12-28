//! Reads every file of a known language under the folders given, as a code card would: says how
//! long it took, and any file that made it fail.
use std::time::Instant;

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
  let Ok(entries) = std::fs::read_dir(dir) else { return };
  for e in entries.flatten() {
    let p = e.path();
    let name = e.file_name().to_string_lossy().to_string();
    if name.starts_with('.') && name != ".github" || matches!(name.as_str(), "node_modules" | "target" | "dist" | "build" | "__pycache__") { continue; }
    if p.is_dir() { walk(&p, out); } else { out.push(p); }
  }
}

fn main() {
  let mut files = Vec::new();
  for d in std::env::args().skip(1) { walk(std::path::Path::new(&d), &mut files); }
  let (mut n, mut bytes, mut worst) = (0, 0, (0.0f64, String::new()));
  let start = Instant::now();
  for f in &files {
    let path = f.to_string_lossy().to_string();
    let Some(lang) = openp41ge_syntax::language_of(&path) else { continue };
    let Ok(text) = std::fs::read_to_string(f) else { continue };
    if text.len() > 2_000_000 { continue; }
    let t = Instant::now();
    let r = std::panic::catch_unwind(|| openp41ge_syntax::analyse(lang, &text).tokens.len());
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    match r {
      Ok(_) => { n += 1; bytes += text.len(); if ms > worst.0 { worst = (ms, path.clone()); } }
      Err(_) => println!("FAILED {path} ({lang:?})"),
    }
  }
  println!("{n} files, {:.1} MB, in {:.0} ms; slowest {:.1} ms: {}", bytes as f64 / 1e6, start.elapsed().as_secs_f64() * 1000.0, worst.0, worst.1);
}
