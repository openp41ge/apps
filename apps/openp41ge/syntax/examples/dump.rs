//! Says each name in a file and what it means: `dump <file> [word]`.
fn main() {
  let a: Vec<String> = std::env::args().collect();
  let text = std::fs::read_to_string(&a[1]).unwrap();
  let lang = openp41ge_syntax::language_of(&a[1]).unwrap();
  let r = openp41ge_syntax::analyse(lang, &text);
  for t in &r.tokens {
    let w = &text[t.start..t.end];
    if a.get(2).is_some_and(|x| x != w) { continue; }
    let line = text[..t.start].matches('\n').count() + 1;
    println!("{line}: {w} {:?} {:?}", t.kind, t.binding);
  }
}
