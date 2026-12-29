fn main() {
  // A development build named apart from the installed app (the user's find, 2026-12-29: the menu bar
  // read "openp41ge" in both, macOS taking it from the Info.plist built into the program, not from
  // the name it's given as it starts). Merged into tauri.conf.json by generate_context!.
  if std::env::var("PROFILE").as_deref() == Ok("debug") && std::env::var_os("TAURI_CONFIG").is_none() {
    println!("cargo:rustc-env=TAURI_CONFIG={{\"productName\":\"openp41ge development\"}}");
  }
  println!("cargo:rerun-if-env-changed=PROFILE");
  println!("cargo:rerun-if-changed=src/main.rs");
  // Every command of the app's needs a permission (plans/2026-12-29-extension-format.md): without
  // the app's own list, Tauri lets any page it counts as local call any of them, and an extension's
  // pages, served by the app, would count. The list is the one main.rs hands Tauri, read from it,
  // so a command added there is the app pages' without another list to keep; the set of them all,
  // `app-pages`, is what capabilities/default.json gives the app's own pages.
  let main = std::fs::read_to_string("src/main.rs").expect("src/main.rs");
  let list = main.split("generate_handler![").nth(1).and_then(|s| s.split(']').next()).expect("the app's commands in main.rs");
  let commands: Vec<&'static str> = list.split(',').map(|c| c.trim()).filter(|c| !c.is_empty())
    .map(|c| &*Box::leak(c.rsplit("::").next().unwrap().to_string().into_boxed_str())).collect();
  let set = format!(
    "# Made by build.rs from main.rs's commands: don't change it by hand.\n[[set]]\nidentifier = \"app-pages\"\ndescription = \"Every command of the app's, for its own pages\"\npermissions = [\n{}]\n",
    commands.iter().map(|c| format!("  \"allow-{}\",\n", c.replace('_', "-"))).collect::<String>()
  );
  std::fs::create_dir_all("permissions").expect("permissions/");
  if std::fs::read_to_string("permissions/app-pages.toml").ok().as_deref() != Some(&set) { std::fs::write("permissions/app-pages.toml", &set).expect("permissions/app-pages.toml"); }
  let commands: &'static [&'static str] = Box::leak(commands.into_boxed_slice());
  // The extensions this repository holds (extensions/), built into the program, installed as the
  // app starts (extension.rs): a table of each file's path and its bytes.
  println!("cargo:rerun-if-changed=extensions");
  fn walk(dir: &std::path::Path, all: &mut Vec<std::path::PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for e in read.flatten() {
      let p = e.path();
      // (Not its packages: the package for making storefronts, openp41ge/storefront's too, isn't the app's.)
      if e.file_name().to_string_lossy().starts_with('.') || p == std::path::Path::new("extensions/packages") { continue; }
      println!("cargo:rerun-if-changed={}", p.display());
      if p.is_dir() { walk(&p, all) } else { all.push(p) }
    }
  }
  let here = std::env::current_dir().expect("the crate's folder");
  // (And the extension maker, maker/: the app's own, never a storefront's: src/maker.rs.)
  println!("cargo:rerun-if-changed=maker");
  let table = |from: &str, name: &str| {
    let mut files = Vec::new();
    walk(std::path::Path::new(from), &mut files);
    files.sort();
    let rows: String = files.iter().map(|f| format!("  ({:?}, include_bytes!({:?})),\n", f.strip_prefix(from).unwrap().to_string_lossy(), here.join(f).to_string_lossy())).collect();
    format!("pub static {name}: &[(&str, &[u8])] = &[\n{rows}];\n")
  };
  std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("bundled.rs"), table("extensions", "BUNDLED") + &table("maker", "MAKER")).expect("bundled.rs");
  tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(commands))).expect("tauri build");
}
