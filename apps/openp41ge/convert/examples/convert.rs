//! cargo run --release --example convert -- <file> <out.pdf> [locale]
fn main() {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let [file, out, rest @ ..] = &args[..] else { panic!("convert <file> <out.pdf> [locale]") };
  openp41ge_convert::use_bundled(|name| std::fs::read(format!("{}/../ui/reader/fonts/{name}", env!("CARGO_MANIFEST_DIR"))).ok());
  let name = std::path::Path::new(file).file_name().unwrap().to_string_lossy();
  match openp41ge_convert::convert(&std::fs::read(file).unwrap(), &name, rest.first().map_or("en_GB", |l| l)) {
    Ok(done) => { std::fs::write(out, &done.pdf).unwrap(); println!("{name}: {:?} {:?} {:?}", done.kind, done.pages, done.report); }
    Err(e) => { eprintln!("{name}: {e}"); std::process::exit(1); }
  }
}
