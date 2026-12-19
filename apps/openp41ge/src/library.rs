//! SmartDoc's documents, kept on this Mac (library.json): every document the user has given
//! openp41ge, in the folders they put them in, each with its variations and their drafts (the user's
//! choice, 2026-12-19: an app card shows them, files and folders, then variations, then drafts). A
//! document stays until the user deletes it there, whether a card shows it or not. A draft's id is
//! its PDF's in docs/, and a document's is its original's.
use crate::{doc_file, docs_dir, store_dir, write_doc};
use serde_json::{json, Value};
use std::{fs, sync::Mutex};
use tauri::Emitter;

/// Held while the file is read, changed and written.
static LOCK: Mutex<()> = Mutex::new(());

fn empty() -> Value { json!({ "version": 1, "folders": [], "documents": [] }) }
fn list<'a>(library: &'a Value, what: &str) -> &'a [Value] { library[what].as_array().map_or(&[], |l| l) }
fn list_mut<'a>(library: &'a mut Value, what: &str) -> &'a mut Vec<Value> {
  if !library[what].is_array() { library[what] = json!([]); }
  library[what].as_array_mut().unwrap()
}

/// A document just given, with its original alone.
fn document(id: &str, name: &str, kind: &str, at: u64) -> Value {
  json!({ "id": id, "name": name, "kind": kind, "added": at, "folder": null,
    "variations": [{ "id": "original", "name": "Original", "drafts": [{ "id": id, "at": at }] }] })
}
/// Every draft's id, so every file, a document has.
fn files_of(document: &Value) -> Vec<String> {
  list(document, "variations").iter().flat_map(|v| list(v, "drafts")).filter_map(|d| d["id"].as_str().map(String::from)).collect()
}
/// When a document was given, in ms: its id says (`keep_doc`).
fn given_at(id: &str) -> u64 { id.trim_start_matches('d').split('-').next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) / 1000 }

fn file(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> { Ok(store_dir(app).ok_or("no data folder")?.join("library.json")) }
fn write(app: &tauri::AppHandle, library: &Value) -> Result<(), String> {
  let file = file(app)?;
  let part = file.with_extension("json.part");
  fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
  fs::write(&part, library.to_string()).and_then(|_| fs::rename(&part, &file)).map_err(|e| e.to_string())
}
/// The library, with any document kept before there was one (or in a file that can't be read, which is
/// put aside, never written over).
fn read(app: &tauri::AppHandle) -> Result<Value, String> {
  let file = file(app)?;
  let mut library = match fs::read_to_string(&file) {
    Ok(text) => match serde_json::from_str::<Value>(&text) {
      Ok(library) if library["documents"].is_array() => library,
      _ => { fs::rename(&file, file.with_extension("damaged.json")).map_err(|e| e.to_string())?; empty() }
    },
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => empty(),
    Err(e) => return Err(e.to_string()),
  };
  let known: Vec<String> = list(&library, "documents").iter().flat_map(files_of).collect();
  let mut found = vec![];
  for info in docs_dir(app).ok().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json")) {
    let Some(info) = fs::read_to_string(&info).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
    let Some(id) = info["doc"].as_str().filter(|id| !known.iter().any(|k| k == id) && doc_file(app, id, "pdf").is_ok_and(|f| f.exists())) else { continue };
    found.push(document(id, info["name"].as_str().unwrap_or("Document"), info["kind"].as_str().unwrap_or("pdf"), given_at(id)));
  }
  if !found.is_empty() {
    list_mut(&mut library, "documents").append(&mut found);
    write(app, &library)?;
  }
  Ok(library)
}

/// A document the user gave, put in the library. (Its file is kept already, so it's there even if
/// this fails: `read` finds it.)
pub fn add(app: &tauri::AppHandle, id: &str) {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  if let Ok(library) = read(app) { let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "added": id })); }
}
/// The document with this name whose original is this very PDF, if the user gave it before: opened
/// again rather than kept twice.
pub fn same(app: &tauri::AppHandle, name: &str, pdf: &[u8]) -> Option<String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let library = read(app).ok()?;
  let found = list(&library, "documents").iter().filter(|d| d["name"] == name).filter_map(|d| d["id"].as_str()).find(|id| {
    doc_file(app, id, "pdf").is_ok_and(|f| fs::metadata(&f).is_ok_and(|m| m.len() == pdf.len() as u64) && fs::read(&f).is_ok_and(|b| b == pdf))
  });
  found.map(String::from)
}

/// A name as it's kept: one line, not empty, not endless.
fn clean(name: &Value) -> Result<String, String> {
  let name = name.as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
  if name.is_empty() { return Err("A name can’t be empty.".into()); }
  Ok(name.chars().take(200).collect())
}
fn at<'a>(library: &'a mut Value, what: &str, id: &Value) -> Result<&'a mut Value, String> {
  list_mut(library, what).iter_mut().find(|x| x["id"] == *id).ok_or_else(|| "It’s no longer there.".to_string())
}

/// An empty document's PDF: one blank A4 page, as the Electron app's.
fn blank() -> Vec<u8> {
  let mut pdf = String::from("%PDF-1.4\n");
  let mut starts = vec![];
  for (n, object) in ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595.28 841.89] /Resources << >> >>"].iter().enumerate() {
    starts.push(pdf.len());
    pdf += &format!("{} 0 obj\n{object}\nendobj\n", n + 1);
  }
  let at = pdf.len();
  pdf += "xref\n0 4\n0000000000 65535 f \n";
  for start in starts { pdf += &format!("{start:010} 00000 n \n"); }
  (pdf + &format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n")).into_bytes()
}

/// One change the user made, and the files it leaves nothing for.
fn change(library: &mut Value, change: &Value, new_id: &str) -> Result<Vec<String>, String> {
  let id = &change["id"];
  // Where something goes: a folder there is, or the top (null).
  let place = |library: &Value| -> Result<Value, String> {
    let to = change["to"].clone();
    if to.is_null() || list(library, "folders").iter().any(|f| f["id"] == to) { Ok(to) } else { Err("That folder is no longer there.".into()) }
  };
  match change["do"].as_str().unwrap_or("") {
    "folder-new" => {
      let (name, parent) = (clean(&change["name"])?, place(library)?);
      list_mut(library, "folders").push(json!({ "id": new_id, "name": name, "parent": parent }));
    }
    "folder-rename" => at(library, "folders", id)?["name"] = clean(&change["name"])?.into(),
    // What's in a folder moves up a level: deleting one never deletes a document.
    "folder-delete" => {
      let up = at(library, "folders", id)?["parent"].clone();
      list_mut(library, "folders").retain(|f| f["id"] != *id);
      for f in list_mut(library, "folders").iter_mut().filter(|f| f["parent"] == *id) { f["parent"] = up.clone(); }
      for d in list_mut(library, "documents").iter_mut().filter(|d| d["folder"] == *id) { d["folder"] = up.clone(); }
    }
    "folder-move" => {
      let to = place(library)?;
      let mut above = to.clone();
      // (No more steps than there are folders, should a damaged file go round in a ring.)
      for _ in 0..=list(library, "folders").len() {
        if above == *id { return Err("A folder can’t go inside itself.".into()); }
        above = list(library, "folders").iter().find(|f| f["id"] == above).map_or(Value::Null, |f| f["parent"].clone());
      }
      at(library, "folders", id)?["parent"] = to;
    }
    // (An empty document, its file written already under this id.)
    "new" => {
      let (name, to) = (clean(&change["name"])?, place(library)?);
      let mut made = document(new_id, &name, "pdf", given_at(new_id));
      made["folder"] = to;
      list_mut(library, "documents").push(made);
    }
    "rename" => at(library, "documents", id)?["name"] = clean(&change["name"])?.into(),
    "move" => { let to = place(library)?; at(library, "documents", id)?["folder"] = to; }
    "delete" => {
      let gone = files_of(at(library, "documents", id)?);
      list_mut(library, "documents").retain(|d| d["id"] != *id);
      return Ok(gone);
    }
    _ => return Err("Nothing to do.".into()),
  }
  Ok(vec![])
}

#[tauri::command(async)]
pub fn library(app: tauri::AppHandle) -> Result<Value, String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  read(&app)
}
/// Every page showing the library hears of a change (`library-changed`), and the window's, which
/// closes the cards showing a document that's gone.
#[tauri::command(async)]
pub fn library_change(app: tauri::AppHandle, what: Value) -> Result<Value, String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(&app)?;
  let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros());
  let mut id = format!("f{now}");
  if what["do"] == "new" {
    change(&mut library.clone(), &what, "d0-0")?; // (that it can be, before its file's written)
    id = write_doc(&app, &clean(&what["name"])?, "pdf", json!([]), &blank())?.0;
  }
  let gone = change(&mut library, &what, &id)?;
  // (The files first: one left behind would be found again as a document.)
  for id in &gone { for ext in ["json", "pdf"] {
    let file = doc_file(&app, id, ext)?;
    if file.exists() { fs::remove_file(file).map_err(|e| format!("It couldn’t be deleted: {e}."))?; }
  } }
  write(&app, &library)?;
  let _ = app.emit("library-changed", json!({ "library": library, "gone": gone }));
  Ok(library)
}

#[cfg(test)]
mod tests {
  use super::*;
  fn filled() -> Value {
    let mut l = empty();
    list_mut(&mut l, "documents").push(document("d1797560596677945-0", "CV", "pdf", 5));
    for (name, to, id) in [("Work", Value::Null, "f1"), ("Letters", json!("f1"), "f2")] { change(&mut l, &json!({ "do": "folder-new", "name": name, "to": to }), id).unwrap(); }
    l
  }
  #[test]
  fn folders_hold_documents_and_give_them_back() {
    let mut l = filled();
    change(&mut l, &json!({ "do": "move", "id": "d1797560596677945-0", "to": "f2" }), "").unwrap();
    assert_eq!(l["documents"][0]["folder"], "f2");
    assert!(change(&mut l, &json!({ "do": "move", "id": "d1797560596677945-0", "to": "nowhere" }), "").is_err());
    assert_eq!(change(&mut l, &json!({ "do": "folder-delete", "id": "f2" }), "").unwrap().len(), 0);
    assert_eq!(l["documents"][0]["folder"], "f1");
    change(&mut l, &json!({ "do": "folder-delete", "id": "f1" }), "").unwrap();
    assert!(l["documents"][0]["folder"].is_null() && list(&l, "folders").is_empty());
  }
  #[test]
  fn a_folder_never_goes_inside_itself() {
    let mut l = filled();
    for to in ["f1", "f2"] { assert!(change(&mut l, &json!({ "do": "folder-move", "id": "f1", "to": to }), "").is_err()); }
    change(&mut l, &json!({ "do": "folder-move", "id": "f2", "to": null }), "").unwrap();
    change(&mut l, &json!({ "do": "folder-move", "id": "f1", "to": "f2" }), "").unwrap();
    assert_eq!(l["folders"][0]["parent"], "f2");
  }
  #[test]
  fn deleting_a_document_takes_every_draft() {
    let mut l = filled();
    l["documents"][0]["variations"].as_array_mut().unwrap().push(json!({ "id": "v1", "name": "For a job", "drafts": [{ "id": "d2" }, { "id": "d3" }] }));
    assert_eq!(change(&mut l, &json!({ "do": "delete", "id": "d1797560596677945-0" }), "").unwrap(), ["d1797560596677945-0", "d2", "d3"]);
    assert!(list(&l, "documents").is_empty());
  }
  #[test]
  fn an_empty_document_goes_in_its_folder() {
    let mut l = filled();
    change(&mut l, &json!({ "do": "new", "name": "Notes", "to": "f1" }), "d1797560596677946-1").unwrap();
    assert_eq!((&l["documents"][1]["name"], &l["documents"][1]["folder"], &l["documents"][1]["added"]), (&json!("Notes"), &json!("f1"), &json!(1797560596677u64)));
    assert!(change(&mut l, &json!({ "do": "new", "name": "Notes", "to": "gone" }), "d1-1").is_err());
    let pdf = String::from_utf8(blank()).unwrap();
    let xref: usize = pdf.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
    assert!(pdf[xref..].starts_with("xref") && pdf[pdf[xref..].lines().nth(3).unwrap()[..10].parse::<usize>().unwrap()..].starts_with("1 0 obj"));
  }
  #[test]
  fn names_are_one_line_and_never_empty() {
    let mut l = filled();
    change(&mut l, &json!({ "do": "rename", "id": "d1797560596677945-0", "name": "  My\n CV " }), "").unwrap();
    assert_eq!(l["documents"][0]["name"], "My CV");
    assert!(change(&mut l, &json!({ "do": "rename", "id": "d1797560596677945-0", "name": "  " }), "").is_err());
    assert_eq!(given_at("d1797560596677945-0"), 1797560596677);
  }
}
