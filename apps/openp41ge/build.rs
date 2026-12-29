fn main() {
  // A development build named apart from the installed app (the user's find, 2026-12-29: the menu bar
  // read "openp41ge" in both, macOS taking it from the Info.plist built into the program, not from
  // the name it's given as it starts). Merged into tauri.conf.json by generate_context!.
  if std::env::var("PROFILE").as_deref() == Ok("debug") && std::env::var_os("TAURI_CONFIG").is_none() {
    println!("cargo:rustc-env=TAURI_CONFIG={{\"productName\":\"openp41ge development\"}}");
  }
  println!("cargo:rerun-if-env-changed=PROFILE");
  tauri_build::build()
}
