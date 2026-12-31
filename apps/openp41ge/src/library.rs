//! The documents, kept on this Mac in the space's library: every document the user has given
//! openp41ge, in the folders they put them in, each with its variations and their drafts (the user's
//! choice, 2026-12-19: a document card shows them, files and folders, then variations, then drafts). A
//! document stays until the user deletes it there, whether a card shows it or not. A draft's id is
//! its PDF's in docs/, and a document's is its original's.
//!
//! One whose kind is "note" is Markdown, each of its drafts kept as docs/<id>.md, and shown by a
//! Markdown card (ui/note.js). PDFs and Markdown are listed apart, each in a card of its own, with
//! folders of their own: a folder's `kind` is "note", "table", "diagram" or, if it has none, "pdf" (the user's
//! choice, 2026-12-21, in place of one document card for both). One whose kind is "table" is a table
//! (table.rs), each draft kept as docs/<id>.table; "diagram" a diagram (diagram.rs), as docs/<id>.diagram,
//! with folders of their own too. "code" a code card (code.rs), as docs/<id>.code, listed in its own card.
//!
//! A variation other than the original is the document for a purpose (a CV for one job): `purpose`, in
//! the user's words, and a line of drafts of its own, beginning with those up to the one it was made
//! from, which are the same drafts, so the same files, as the variation's it came from.
//!
//! A variation may have a draft preview: the next draft, written by the AI and waiting for the user,
//! who alone makes it a draft (`draft-accept`) or throws it away (`draft-discard`). It's kept as
//! `preview`: { id, at, from (the draft it was written from, the variation's newest), summary,
//! thread (the one it was written in) }, its files in docs/ as a draft's are, with the HTML a PDF was
//! made from, which the next change is made in.
//!
//! Kept as a file for each document and each folder, library/documents/<id>.json and
//! library/folders/<id>.json in its space (space.rs), so two Macs syncing one space and changing
//! different documents never change the same file. (Until 2026-12-22, all in one, library.json:
//! `split`.) It's read and written whole, as one, and only the files of what's changed are written.
use crate::{doc_file, docs_dir, write_doc, write_doc_in};
use serde_json::{json, Value};
/// A diagram's files' ending: the diagram extension's (extensions/diagram/extension.json), kept
/// here as its documents were the app's before it, and are still found by it.
use std::{collections::HashSet, fs, path::Path, sync::Mutex};
use tauri::Emitter;

/// Held while the file is read, changed and written.
static LOCK: Mutex<()> = Mutex::new(());

/// The file a draft of a document of this kind is kept in: Markdown's text, a table's, or a PDF.
pub fn ext_of(kind: &str) -> String { match kind { "note" => "md".into(), "table" => crate::table::EXT.into(), "code" => crate::code::EXT.into(), _ => crate::extension::ending(kind).unwrap_or_else(|| "pdf".into()) } }
/// Every file a document's draft can be kept as: the app's kinds', and every extension's.
fn endings() -> Vec<String> { ["json", "pdf", "html", "md", crate::table::EXT, crate::code::EXT].iter().map(|s| s.to_string()).chain(crate::extension::endings()).collect() }
/// The kind a document's in the lists as.
fn kind_of(document: &Value) -> String { match document["kind"].as_str() { Some(k @ ("note" | "table" | "code")) => k.into(), Some(k) if crate::extension::is_kind(k) => k.into(), _ => "pdf".into() } }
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
/// Every draft's id, and any preview's, so every file, a document has.
fn files_of(document: &Value) -> Vec<String> {
  list(document, "variations").iter().flat_map(|v| list(v, "drafts").iter().chain(Some(&v["preview"]))).filter_map(|d| d["id"].as_str().map(String::from)).collect()
}
/// What deleting a variation leaves nothing for: its files no other variation has.
fn only_in(document: &Value, id: &Value) -> Vec<String> {
  let part = |its: bool| files_of(&json!({ "variations": list(document, "variations").iter().filter(|v| (v["id"] == *id) == its).collect::<Vec<_>>() }));
  let others = part(false);
  part(true).into_iter().filter(|f| !others.contains(f)).collect()
}
/// A variation's name, from what it's for: the beginning of its first line.
fn short(purpose: &str) -> String {
  let line = purpose.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
  if line.chars().count() <= 40 { return line.into(); }
  let cut: String = line.chars().take(40).collect();
  format!("{}…", cut.rsplit_once(' ').map_or(&*cut, |(words, _)| words).trim_end_matches([',', '.', ':', ';', ' ']))
}
/// When a document was given, in ms: what's known of it says, or its id, if it's from the clock (as
/// those given before 2026-12-22 are: `keep_doc`).
fn given_at(id: &str, info: &Value) -> u64 {
  info["added"].as_u64().unwrap_or_else(|| id.trim_start_matches('d').split('-').next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) / 1000)
}

/// The library's folder, in the space.
/// The shared library, the files' and the tables' (resources/library), and each tab's own, its
/// diagrams' and code cards' (tabs/<key>/library): place.rs. Read as one, each of a tab's own marked
/// with its tab (`tab`), and each written back where its files are.
fn dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> { Ok(crate::place::resources(app)?.join("library")) }
/// What's kept a file each: the documents, and their folders.
const PARTS: [&str; 2] = ["documents", "folders"];
fn write(app: &tauri::AppHandle, library: &Value) -> Result<(), String> {
  let own = |d: &Value| d["tab"].as_str().map(String::from);
  let shared: Vec<Value> = list(library, "documents").iter().filter(|d| own(d).is_none()).cloned().collect();
  write_at(&dir(app)?, &json!({ "documents": shared, "folders": list(library, "folders") }))?;
  let mut keys: HashSet<String> = list(library, "documents").iter().filter_map(own).collect();
  keys.extend(crate::place::every_tab(app).into_iter().filter(|(_, d)| d.join("library").exists()).map(|(k, _)| k));
  for key in keys {
    let theirs: Vec<Value> = list(library, "documents").iter().filter(|d| own(d).as_deref() == Some(key.as_str())).cloned().collect();
    write_at(&crate::place::tab(app, &key)?.join("library"), &json!({ "documents": theirs, "folders": [] }))?;
  }
  Ok(())
}
/// Each document's and folder's file, written if it's changed (beside it, then put in its place, so
/// it's never half written), and those of any gone, deleted.
fn write_at(dir: &Path, library: &Value) -> Result<(), String> {
  for what in PARTS {
    let place = dir.join(what);
    fs::create_dir_all(&place).map_err(|e| e.to_string())?;
    let mut ids = HashSet::new();
    for one in list(library, what) {
      let Some(id) = one["id"].as_str().filter(|id| crate::plain_key(id)) else { continue };
      ids.insert(format!("{id}.json"));
      let (file, text) = (place.join(format!("{id}.json")), one.to_string());
      if fs::read_to_string(&file).is_ok_and(|was| was == text) { continue; }
      let part = place.join(format!("{id}.json.part"));
      fs::write(&part, &text).and_then(|_| fs::rename(&part, &file)).map_err(|e| e.to_string())?;
    }
    for file in fs::read_dir(&place).map_err(|e| e.to_string())?.flatten() {
      let name = file.file_name().to_string_lossy().into_owned();
      if name.ends_with(".json") && !ids.contains(&name) { fs::remove_file(file.path()).map_err(|e| e.to_string())?; }
    }
  }
  Ok(())
}
/// The library, with any document kept before there was one (or whose file can't be read, which is
/// put aside, never written over).
/// The kinds of document kept, as the library says them (extension.rs: what's installed on first run).
pub fn kinds_kept(app: &tauri::AppHandle) -> Vec<String> {
  let mut all: Vec<String> = read(app).map(|l| list(&l, "documents").iter().filter_map(|d| d["kind"].as_str().map(String::from)).collect()).unwrap_or_default();
  all.sort(); all.dedup(); all
}
fn read(app: &tauri::AppHandle) -> Result<Value, String> {
  let mut library = read_at(&dir(app)?, &docs_dir(app)?)?;
  for (_, at) in crate::place::every_tab(app).into_iter().filter(|(_, d)| d.join("library").exists() || d.join("docs").exists()) {
    let theirs = read_at(&at.join("library"), &at.join("docs"))?;
    list_mut(&mut library, "documents").extend(theirs["documents"].as_array().cloned().unwrap_or_default());
  }
  // (Whose each is: where its files are, so one just made in a tab's folder is that tab's.)
  for d in list_mut(&mut library, "documents") {
    match d["id"].as_str().and_then(|id| crate::place::doc_tab(app, id)) { Some(key) => d["tab"] = key.into(), None => { if let Some(o) = d.as_object_mut() { o.remove("tab"); } } }
  }
  list_mut(&mut library, "documents").sort_by(|a, b| (a["added"].as_u64(), a["id"].as_str()).cmp(&(b["added"].as_u64(), b["id"].as_str())));
  Ok(library)
}
pub fn read_at(dir: &Path, docs: &Path) -> Result<Value, String> {
  let mut library = empty();
  for what in PARTS {
    let all = list_mut(&mut library, what);
    for file in fs::read_dir(dir.join(what)).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json")) {
      match fs::read_to_string(&file).map(|text| serde_json::from_str::<Value>(&text)) {
        Ok(Ok(one)) if one.is_object() => all.push(one),
        Ok(_) => { fs::rename(&file, file.with_extension("damaged")).map_err(|e| e.to_string())?; }
        Err(e) => return Err(e.to_string()),
      }
    }
  }
  // (In the order they were given, as they were listed when they were one file; folders by name.)
  list_mut(&mut library, "documents").sort_by(|a, b| (a["added"].as_u64(), a["id"].as_str()).cmp(&(b["added"].as_u64(), b["id"].as_str())));
  list_mut(&mut library, "folders").sort_by_key(|f| f["name"].as_str().unwrap_or("").to_lowercase());
  let known: Vec<String> = list(&library, "documents").iter().flat_map(files_of).collect();
  let mut found = vec![];
  for info in fs::read_dir(docs).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json")) {
    let Some(info) = fs::read_to_string(&info).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
    let Some(id) = info["doc"].as_str().filter(|id| !known.iter().any(|k| k == id) && crate::plain_key(id) && endings().iter().filter(|e| e.as_str() != "json" && e.as_str() != "html").any(|ext| docs.join(format!("{id}.{ext}")).exists())) else { continue };
    found.push(document(id, info["name"].as_str().unwrap_or("Document"), info["kind"].as_str().unwrap_or("pdf"), given_at(id, &info)));
  }
  if !found.is_empty() {
    list_mut(&mut library, "documents").append(&mut found);
    write_at(dir, &library)?;
  }
  Ok(library)
}
/// The library as it was kept before 2026-12-22, in one file (`old`), made a file for each document
/// and folder: written beside where they go, then put there, so they're all there or none are.
pub fn split(old: &Path, to: &Path) -> Result<(), String> {
  let library: Value = serde_json::from_str(&fs::read_to_string(old).map_err(|e| e.to_string())?).map_err(|e| format!("library.json: {e}"))?;
  if !library["documents"].is_array() { return Err("library.json holds no documents".into()); }
  let part = to.with_extension("part");
  if part.exists() { fs::remove_dir_all(&part).map_err(|e| e.to_string())?; }
  write_at(&part, &library)?;
  fs::rename(&part, to).map_err(|e| e.to_string())
}

/// A document the user gave, put in the library. (Its file is kept already, so it's there even if
/// this fails: `read` finds it.)
pub fn add(app: &tauri::AppHandle, id: &str) {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  if let Ok(library) = read(app) { let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "added": id })); }
}
/// The document with this name whose original is this very PDF, or Markdown (`ext`), if the user gave
/// it before: opened again rather than kept twice.
pub fn same(app: &tauri::AppHandle, name: &str, ext: &str, bytes: &[u8]) -> Option<String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let library = read(app).ok()?;
  let found = list(&library, "documents").iter().filter(|d| d["name"] == name).filter_map(|d| d["id"].as_str()).find(|id| {
    doc_file(app, id, ext).is_ok_and(|f| fs::metadata(&f).is_ok_and(|m| m.len() == bytes.len() as u64) && fs::read(&f).is_ok_and(|b| b == bytes))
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

fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
fn variation<'a>(document: &'a mut Value, id: &Value) -> Result<&'a mut Value, String> {
  list_mut(document, "variations").iter_mut().find(|v| v["id"] == *id).ok_or_else(|| "That variation is no longer there.".to_string())
}
/// Where a draft, or a preview, is: its document, and the variation it's read in (or the first it's in).
fn place_of<'a>(library: &'a Value, draft: &str, read_in: Option<&str>) -> Option<(&'a Value, &'a Value)> {
  let holds = |v: &Value| v["preview"]["id"] == draft || list(v, "drafts").iter().any(|d| d["id"] == draft);
  list(library, "documents").iter().find_map(|d| {
    let all: Vec<&Value> = list(d, "variations").iter().filter(|v| holds(v)).collect();
    all.iter().find(|v| Some(v["id"].as_str().unwrap_or("")) == read_in).or(all.first()).map(|v| (d, *v))
  })
}

/// What a change to the document in a card would be made to: the variation's newest, be that its
/// preview or its last draft, with its source: a PDF's HTML, if the AI wrote it, or Markdown's own
/// text (`note`), or a table's (`kind`). `old`: the card shows neither, but a
/// draft others were written from since. `called`: its name, and its variation's, for telling it from
/// another; `link`: what opens it; `purpose`: what its variation's for. `accepted`: its last draft, whatever's waiting, and `summary` what the preview changed.
pub struct Latest { pub link: String, pub name: String, pub called: String, pub purpose: String, pub id: String, pub number: usize, pub preview: bool, pub showing: bool, pub old: bool, pub accepted: String, pub summary: String, pub note: bool, pub kind: String, pub doc: String, pub source: Option<String>,
  /// The topic it's its own of, if any (topic.rs).
  pub topic: Option<String> }
pub fn latest(app: &tauri::AppHandle, draft: &str, read_in: Option<&str>) -> Result<Latest, String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let library = read(app)?;
  let (document, variation) = place_of(&library, draft, read_in).ok_or("that document is no longer kept")?;
  let drafts = list(variation, "drafts");
  let last = drafts.last().and_then(|d| d["id"].as_str()).unwrap_or("");
  let (preview, id) = match variation["preview"]["id"].as_str() { Some(id) => (true, id), None => (false, last) };
  let kind = kind_of(document);
  let note = kind == "note";
  let source = fs::read_to_string(doc_file(app, id, &if kind == "pdf" { "html".to_string() } else { ext_of(&kind) })?).ok();
  let name = document["name"].as_str().unwrap_or("Document");
  let called = if variation["id"] == "original" { name.to_string() } else { format!("{name} ({})", variation["name"].as_str().unwrap_or("a variation")) };
  let link = format!("openp41ge://card/{}{}", document["id"].as_str().unwrap_or(""), if variation["id"] == "original" { String::new() } else { format!("?variation={}", variation["id"].as_str().unwrap_or("")) });
  Ok(Latest { link, name: name.into(), called, purpose: variation["purpose"].as_str().unwrap_or("").into(), id: id.into(), number: if preview { drafts.len() } else { drafts.len() - 1 }, preview, showing: id == draft, old: id != draft && last != draft, accepted: last.into(), summary: variation["preview"]["summary"].as_str().unwrap_or("").into(), note, kind, doc: document["id"].as_str().unwrap_or("").into(), source, topic: document["topic"].as_str().map(String::from) })
}
/// Keeps the next draft, as the AI wrote it, for the user to look at: the variation's preview, in
/// place of one already waiting. `source`: its HTML, with the `pdf` made from it, or with none, its
/// Markdown or table. `was`: the latest it was written from, which must still be that.
/// Gives its id, and which draft it would be.
pub fn preview(app: &tauri::AppHandle, draft: &str, read_in: Option<&str>, was: &str, source: &str, pdf: Option<&[u8]>, summary: &str, thread: &str) -> Result<(String, usize), String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(app)?;
  let (document, its) = place_of(&library, draft, read_in).ok_or("that document is no longer kept")?;
  // (Its variation deleted meanwhile, it's never written to another.)
  if read_in.is_some_and(|v| its["id"] != v) { return Err("that variation is no longer kept".into()); }
  let kind = kind_of(document);
  if (kind == "pdf") != pdf.is_some() { return Err("that’s not the kind of document it is".into()); }
  let (doc, name, its) = (document["id"].clone(), document["name"].as_str().unwrap_or("Document").to_string(), its["id"].clone());
  let variation = variation(at(&mut library, "documents", &doc)?, &its)?;
  let last = list(variation, "drafts").last().ok_or("that document has no drafts")?["id"].clone();
  let before = variation["preview"]["id"].as_str().map(String::from);
  if before.as_deref().or(last.as_str()) != Some(was) { return Err("the document has changed since you read it: read its source again and make your change to that".into()); }
  // (A tab's own document's drafts are that tab's too.)
  let tab = crate::place::doc_tab(app, draft);
  let id = match pdf { Some(pdf) => write_doc(app, &name, "pdf", json!([]), "pdf", pdf), None => write_doc_in(app, &name, &kind, json!([]), &ext_of(&kind), source.as_bytes(), tab.as_deref()) }?.0;
  let html = if pdf.is_some() { doc_file(app, &id, "html").and_then(|f| fs::write(f, source).map_err(|e| e.to_string())) } else { Ok(()) };
  let kept = html.and_then(|_| {
    variation["preview"] = json!({ "id": id, "at": now_ms(), "from": last, "summary": summary, "thread": thread });
    Ok(list(variation, "drafts").len())
  }).and_then(|number| write(app, &library).map(|_| number));
  // (Not kept: nothing of it left, or it'd be found as a document of its own.)
  let number = match kept { Ok(n) => n, Err(e) => { let _ = remove(app, &id); return Err(e); } };
  // Its threads go with it, marked on the new one. (Written: let go first, as finding them reads the
  // library, which waits for it.)
  drop(_held);
  if let Some(old) = &before {
    carry_threads(app, old, &id);
    let _ = remove(app, old);
  }
  let moved = before.map_or(json!({}), |old| json!({ old: id }));
  let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "moved": moved }));
  Ok((id, number))
}
/// A change the user made to a table by hand, a row moved on its board (the user's choice,
/// 2026-12-21: as it's convenient, though moving them is mostly the AI's) or a cell typed in (the
/// user's choice, 2026-12-22): its variation's next draft straight away, as it's theirs, made to the
/// newest only (`draft`, the one their card shows). Changes made by hand one soon after another are
/// one draft: the newest, if it's the user's and they last changed it less than `GROUP_MS` ago, is
/// changed again, in place, so a few cells typed in aren't a draft each. A preview waiting has it
/// made too, so it's still from the newest; one it can't be made to (a row it takes out, say) holds
/// it up. Threads go on to the new ones, their cells being the same. Gives the draft it's in.
const GROUP_MS: u64 = 15 * 60 * 1000;
#[tauri::command(async)]
pub fn table_by_hand(app: tauri::AppHandle, draft: String, variation: Option<String>, changes: Value, summary: String) -> Result<String, String> {
  let changes = changes.as_array().cloned().unwrap_or_default();
  if changes.iter().any(|c| !matches!(c["do"].as_str(), Some("set" | "move_row"))) { return Err("only a row’s place and its cells can be changed by hand".into()); }
  let none_rows = |_: &str| None;
  let none_links = |_: &str| None;
  let changed = |id: &str| -> Result<Value, String> {
    let t = crate::table::parse(&fs::read_to_string(doc_file(&app, id, crate::table::EXT)?).map_err(|_| "it’s no longer kept on this Mac")?)?;
    Ok(crate::table::apply(&t, &changes, &none_rows, &none_links)?.0)
  };
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(&app)?;
  let (document, its) = place_of(&library, &draft, variation.as_deref()).ok_or("that table is no longer kept")?;
  if kind_of(document) != "table" { return Err("that’s not a table".into()); }
  let (doc, name, its) = (document["id"].clone(), document["name"].as_str().unwrap_or("Table").to_string(), its["id"].clone());
  let v = self::variation(at(&mut library, "documents", &doc)?, &its)?;
  let last = list(v, "drafts").last().and_then(|d| d["id"].as_str()).unwrap_or("").to_string();
  if last != draft { return Err("Only the newest draft can be changed: switch to it first.".into()); }
  let next = changed(&last)?;
  let waiting = v["preview"]["id"].as_str().map(String::from);
  let next_preview = match &waiting { Some(p) => Some(changed(p).map_err(|_| "The draft preview waiting changes this too: accept or discard it first.".to_string())?), None => None };
  let summary: String = summary.chars().take(300).collect();
  let newest = list(v, "drafts").last().cloned().unwrap_or(Value::Null);
  let again = list(v, "drafts").len() > 1 && newest["by"] == "user" && now_ms().saturating_sub(newest["at"].as_u64().unwrap_or(0)) < GROUP_MS
    && waiting.as_ref().is_none_or(|_| v["preview"]["from"] == last.as_str());
  if again {
    // (Written beside it, then put in its place, so it's never half written.)
    let put = |id: &str, t: &Value| -> Result<(), String> {
      let file = doc_file(&app, id, crate::table::EXT)?;
      let new = file.with_extension("writing");
      fs::write(&new, crate::table::to_text(t)?).and_then(|_| fs::rename(&new, &file)).map_err(|e| format!("It couldn’t be saved: {e}."))
    };
    put(&last, &next)?;
    if let (Some(p), Some(t)) = (&waiting, &next_preview) { put(p, t)?; }
    let d = list_mut(v, "drafts").last_mut().ok_or("that draft is no longer kept")?;
    let had = d["summary"].as_str().unwrap_or("").to_string();
    d["at"] = now_ms().into();
    if !had.split("; ").any(|s| s == summary) {
      let both = if had.is_empty() { summary.clone() } else { format!("{had}; {summary}") };
      d["summary"] = (if both.chars().count() > 300 { format!("{}…", both.chars().take(299).collect::<String>()) } else { both }).into();
    }
    write(&app, &library)?;
    let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "moved": {}, "changed": [last] }));
    return Ok(last);
  }
  let id = write_doc(&app, &name, "table", json!([]), crate::table::EXT, crate::table::to_text(&next)?.as_bytes())?.0;
  let preview_id = match &next_preview {
    Some(t) => match crate::table::to_text(t).and_then(|text| write_doc(&app, &name, "table", json!([]), crate::table::EXT, text.as_bytes())) { Ok((p, _)) => Some(p), Err(e) => { let _ = remove(&app, &id); return Err(e); } },
    None => None,
  };
  list_mut(v, "drafts").push(json!({ "id": id, "at": now_ms(), "summary": summary, "by": "user" }));
  if let Some(p) = &preview_id { v["preview"]["id"] = p.as_str().into(); v["preview"]["from"] = id.as_str().into(); }
  if let Err(e) = write(&app, &library) { let _ = remove(&app, &id); if let Some(p) = &preview_id { let _ = remove(&app, p); } return Err(e); }
  // (Written: let go, as finding its threads reads the library, which waits for it.)
  drop(_held);
  carry_threads(&app, &last, &id);
  let mut moved = json!({ last.as_str(): id });
  if let (Some(old), Some(new)) = (&waiting, &preview_id) { carry_threads(&app, old, new); let _ = remove(&app, old); moved[old.as_str()] = new.as_str().into(); }
  let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "moved": moved }));
  Ok(id)
}
/// Threads about passages of a preview that's going, made about what its cards show next.
fn carry_threads(app: &tauri::AppHandle, from: &str, to: &str) {
  if let (Some(from), Some(to)) = (print(app, from), print(app, to)) { crate::manager::carry_threads(app, &from, &to); }
}
/// What a draft's known by in the threads about it, whichever card shows it: a PDF, by what's in it;
/// Markdown or a table, by its id (as pdf.js, note.js and table.js say).
pub fn print(app: &tauri::AppHandle, id: &str) -> Option<String> {
  if doc_file(app, id, "md").ok()?.exists() { return Some(format!("note:{id}")); }
  if doc_file(app, id, crate::table::EXT).ok()?.exists() { return Some(format!("table:{id}")); }
  for kind in crate::extension::kinds() { if doc_file(app, id, &ext_of(&kind)).ok()?.exists() { return Some(format!("{kind}:{id}")); } }
  if doc_file(app, id, crate::code::EXT).ok()?.exists() { return Some(format!("code:{id}")); }
  fs::read(doc_file(app, id, "pdf").ok()?).ok().map(|pdf| crate::manager::print_of(&pdf))
}
/// A Markdown document the AI's made, as the user asked: its id. Made in a topic's tab, it's the
/// topic's (topic.rs).
pub fn new_note(app: &tauri::AppHandle, name: &str, text: &str, topic: Option<&str>) -> Result<(String, String), String> {
  let name = clean(&name.into())?;
  let id = write_doc(app, &name, "note", json!([]), "md", text.as_bytes())?.0;
  made(app, &id, topic);
  Ok((id, name))
}
/// A table the AI's made, as the user asked: its id.
pub fn new_table(app: &tauri::AppHandle, name: &str, text: &str, topic: Option<&str>) -> Result<(String, String), String> {
  let name = clean(&name.into())?;
  let id = write_doc(app, &name, "table", json!([]), crate::table::EXT, text.as_bytes())?.0;
  made(app, &id, topic);
  Ok((id, name))
}
/// An extension's card the AI's made, as the user asked (its data as it's kept, `text`): its id and
/// name. (A tab's own, the tab it's made in: `tab`.)
pub fn new_of(app: &tauri::AppHandle, kind: &str, name: &str, text: &str, topic: Option<&str>, tab: &str) -> Result<(String, String), String> {
  let name = clean(&name.into())?;
  let ending = crate::extension::ending(kind).ok_or("its extension isn’t installed")?;
  let id = write_doc_in(app, &name, kind, json!([]), &ending, text.as_bytes(), Some(tab))?.0;
  made(app, &id, topic);
  Ok((id, name))
}
/// A code card the AI's made, as the user asked (code.rs): its id.
pub fn new_code(app: &tauri::AppHandle, name: &str, text: &str, topic: Option<&str>, tab: &str) -> Result<(String, String), String> {
  let name = clean(&name.into())?;
  let id = write_doc_in(app, &name, "code", json!([]), crate::code::EXT, text.as_bytes(), Some(tab))?.0;
  made(app, &id, topic);
  Ok((id, name))
}
fn made(app: &tauri::AppHandle, id: &str, topic: Option<&str>) {
  match topic { Some(topic) => { let _ = make_own(app, &[id.to_string()], topic); } None => add(app, id) }
}
/// Documents (by their ids) made a topic's own: listed only in it (topic.rs). One that's another
/// topic's already stays that one's.
pub fn make_own(app: &tauri::AppHandle, ids: &[String], topic: &str) -> Result<(), String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(app)?;
  for d in list_mut(&mut library, "documents").iter_mut().filter(|d| d["topic"].is_null() && ids.iter().any(|id| d["id"] == id.as_str())) { d["topic"] = topic.into(); d["folder"] = Value::Null; }
  write(app, &library)?;
  let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "added": ids.first() }));
  Ok(())
}
/// A tab's own document (a diagram or code card) copied into another tab, as its card's dragged
/// there (the user's choice, 2026-12-29: a card copied, its data with it): every draft and
/// preview, under new ids, that tab's own. The copy's id for `draft`.
pub fn copy_to_tab(app: &tauri::AppHandle, draft: &str, tab: &str) -> Result<String, String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(app)?;
  let document = list(&library, "documents").iter().find(|d| files_of(d).iter().any(|f| f == draft)).cloned().ok_or("that card’s document is no longer kept")?;
  let mut text = document.to_string();
  let mut new_of = std::collections::HashMap::new();
  for old in files_of(&document).into_iter().chain(document["id"].as_str().map(String::from)) {
    if new_of.contains_key(&old) { continue; }
    let new = crate::space::new_id("d");
    crate::place::own_doc(app, &new, tab);
    for ext in endings() {
      let Ok(from) = doc_file(app, &old, &ext) else { continue };
      let Ok(bytes) = fs::read(&from) else { continue };
      let to = doc_file(app, &new, &ext)?;
      fs::create_dir_all(to.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
      let bytes = if ext == "json" { String::from_utf8_lossy(&bytes).replace(&old, &new).into_bytes() } else { bytes };
      fs::write(to, bytes).map_err(|e| e.to_string())?;
    }
    text = text.replace(&old, &new);
    new_of.insert(old, new);
  }
  let mut copy: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
  copy["tab"] = tab.into();
  copy["added"] = now_ms().into();
  if let Some(o) = copy.as_object_mut() { o.remove("topic"); o.remove("folder"); }
  list_mut(&mut library, "documents").push(copy);
  write(app, &library)?;
  let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "moved": {} }));
  new_of.get(draft).cloned().ok_or_else(|| "not copied".into())
}
/// A tab's own document moved into another tab, its card with it (tabs.rs's card_move): every
/// draft's and preview's files moved to that tab's folder, kept as they are.
pub fn move_to_tab(app: &tauri::AppHandle, draft: &str, tab: &str) -> Result<(), String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(app)?;
  let document = list(&library, "documents").iter().find(|d| files_of(d).iter().any(|f| f == draft)).cloned().ok_or("that card’s document is no longer kept")?;
  let mut ids = files_of(&document);
  ids.extend(document["id"].as_str().map(String::from));
  ids.dedup();
  for id in &ids {
    let was: Vec<(std::path::PathBuf, String)> = endings().into_iter().filter_map(|ext| doc_file(app, id, &ext).ok().filter(|f| f.exists()).map(|f| (f, ext))).collect();
    crate::place::own_doc(app, id, tab);
    for (from, ext) in was {
      let to = doc_file(app, id, &ext)?;
      fs::create_dir_all(to.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
      fs::rename(&from, &to).map_err(|e| e.to_string())?;
    }
  }
  if let Some(d) = list_mut(&mut library, "documents").iter_mut().find(|d| d["id"] == document["id"]) { d["tab"] = tab.into(); if let Some(o) = d.as_object_mut() { o.remove("topic"); } }
  write(app, &library)?;
  let _ = app.emit("library-changed", json!({ "library": library, "gone": [], "moved": {} }));
  Ok(())
}
/// A tab's own documents deleted, with it (tabs.rs): their files first, as a file left behind
/// would be found again as a document; and the files and tables that were a topic's own, no longer
/// only its, listed for every tab (the user's choice, 2026-12-29: a tab's deleting never takes them).
pub fn delete_tab(app: &tauri::AppHandle, key: &str) -> Result<(), String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(app)?;
  let ids: Vec<String> = list(&library, "documents").iter().filter(|d| d["tab"] == key).filter_map(|d| d["id"].as_str().map(String::from)).collect();
  let mut gone = Vec::new();
  for id in &ids { gone.extend(change(&mut library, &json!({ "do": "delete", "id": id }), "")?); }
  for id in &gone { remove(app, id)?; }
  for d in list_mut(&mut library, "documents").iter_mut().filter(|d| d["topic"] == key) { if let Some(o) = d.as_object_mut() { o.remove("topic"); } }
  write(app, &library)?;
  let _ = app.emit("library-changed", json!({ "library": library, "gone": gone, "moved": {} }));
  Ok(())
}
/// A table's newest draft the user's accepted, by the table's own id (as a link column has it).
pub fn table_of(app: &tauri::AppHandle, doc: &str) -> Option<(String, Value)> {
  let library = { let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner()); read(app).ok()? };
  let document = list(&library, "documents").iter().find(|d| d["id"] == doc && d["kind"] == "table")?;
  let last = list(&document["variations"][0], "drafts").last()?["id"].as_str()?.to_string();
  let t = crate::table::parse(&fs::read_to_string(doc_file(app, &last, crate::table::EXT).ok()?).ok()?).ok()?;
  Some((document["name"].as_str().unwrap_or("Table").into(), t))
}
/// A draft's files, deleted. (What's known of it first: that's what `read` finds one left behind by.)
fn remove(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
  for ext in endings() {
    let file = doc_file(app, id, &ext)?;
    if file.exists() { fs::remove_file(file).map_err(|e| format!("It couldn’t be deleted: {e}."))?; }
  }
  Ok(())
}

/// Which list a folder's in: "note" (Markdown), "table" or "pdf".
fn folder_kind(folder: &Value) -> String { kind_of(folder) }
/// One change the user made, and the files it leaves nothing for.
fn change(library: &mut Value, change: &Value, new_id: &str) -> Result<Vec<String>, String> {
  let id = &change["id"];
  // Where something goes: a folder there is, or the top (null).
  let place = |library: &Value| -> Result<Value, String> {
    let to = change["to"].clone();
    if to.is_null() || list(library, "folders").iter().any(|f| f["id"] == to) { Ok(to) } else { Err("That folder is no longer there.".into()) }
  };
  // (And only among its own kind's.)
  let fits = |library: &Value, to: &Value, kind: &str| -> Result<(), String> {
    if to.is_null() || list(library, "folders").iter().any(|f| f["id"] == *to && folder_kind(f) == kind) { Ok(()) } else { Err("That folder holds another kind.".into()) }
  };
  match change["do"].as_str().unwrap_or("") {
    "folder-new" => {
      let (name, parent) = (clean(&change["name"])?, place(library)?);
      let kind = kind_of(change);
      fits(library, &parent, &kind)?;
      list_mut(library, "folders").push(json!({ "id": new_id, "name": name, "parent": parent, "kind": kind }));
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
      let kind = folder_kind(at(library, "folders", id)?);
      fits(library, &to, &kind)?;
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
      fits(library, &to, "pdf")?;
      let mut made = document(new_id, &name, "pdf", now_ms());
      made["folder"] = to;
      list_mut(library, "documents").push(made);
    }
    "rename" => at(library, "documents", id)?["name"] = clean(&change["name"])?.into(),
    "move" => {
      let to = place(library)?;
      let kind = kind_of(at(library, "documents", id)?);
      fits(library, &to, &kind)?;
      at(library, "documents", id)?["folder"] = to;
    }
    // A variation, for a purpose, from one of another's drafts (`variation`, `draft`).
    "variation-new" => {
      let purpose: String = change["purpose"].as_str().unwrap_or("").trim().chars().take(50_000).collect();
      if purpose.is_empty() { return Err("A variation needs to be for something.".into()); }
      let document = at(library, "documents", id)?;
      let from = variation(document, &change["variation"])?;
      let drafts = list(from, "drafts");
      let last = drafts.iter().position(|d| d["id"] == change["draft"]).ok_or("That draft is no longer there.")?;
      let made = json!({ "id": new_id, "name": clean(&short(&purpose).into())?, "purpose": purpose, "from": { "variation": from["id"], "draft": change["draft"] }, "created": now_ms(), "drafts": drafts[..=last] });
      list_mut(document, "variations").push(made);
    }
    "variation-rename" | "variation-delete" if change["variation"] == "original" => return Err("The original stays as it is.".into()),
    "variation-rename" => variation(at(library, "documents", id)?, &change["variation"])?["name"] = clean(&change["name"])?.into(),
    "variation-delete" => {
      let document = at(library, "documents", id)?;
      variation(document, &change["variation"])?;
      let gone = only_in(document, &change["variation"]);
      list_mut(document, "variations").retain(|v| v["id"] != change["variation"]);
      return Ok(gone);
    }
    // The user's decision on a preview, about the very one they saw (`preview`).
    "draft-accept" | "draft-discard" => {
      let variation = variation(at(library, "documents", id)?, &change["variation"])?;
      let preview = variation["preview"].clone();
      if preview["id"].as_str().is_none_or(|p| change["preview"] != p) { return Err("That draft preview has changed, or is no longer there.".into()); }
      if change["do"] == "draft-discard" { variation["preview"] = Value::Null; return Ok(vec![preview["id"].as_str().unwrap().into()]); }
      let drafts = list_mut(variation, "drafts");
      if drafts.last().is_none_or(|d| d["id"] != preview["from"]) { return Err("It was written from a draft that’s no longer the newest.".into()); }
      drafts.push(json!({ "id": preview["id"], "at": now_ms(), "summary": preview["summary"] }));
      variation["preview"] = Value::Null;
    }
    "delete" => {
      let gone = files_of(at(library, "documents", id)?);
      list_mut(library, "documents").retain(|d| d["id"] != *id);
      return Ok(gone);
    }
    _ => return Err("Nothing to do.".into()),
  }
  Ok(vec![])
}

/// A Markdown file's text: UTF-8, or UTF-16 as some editors on Windows write it.
pub const MOST_NOTE: usize = 4 << 20;
pub fn note_text(bytes: &[u8]) -> Result<String, String> {
  if bytes.len() > MOST_NOTE { return Err("This file is too long for a Markdown card.".into()); }
  let wide = |big: bool| String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|b| if big { u16::from_be_bytes([b[0], b[1]]) } else { u16::from_le_bytes([b[0], b[1]]) }).collect::<Vec<_>>());
  let text = match bytes {
    [0xFF, 0xFE, ..] => wide(false),
    [0xFE, 0xFF, ..] => wide(true),
    [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
    _ => String::from_utf8_lossy(bytes).into_owned(),
  };
  if text.contains('\0') { return Err("This file isn’t text, whatever its name says.".into()); }
  Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}
#[tauri::command(async)]
pub fn note_read(app: tauri::AppHandle, id: String) -> Result<String, String> {
  fs::read_to_string(doc_file(&app, &id, "md")?).map_err(|_| "it’s no longer kept on this Mac".into())
}
#[tauri::command(async)]
pub fn table_read(app: tauri::AppHandle, id: String) -> Result<Value, String> {
  crate::table::parse(&fs::read_to_string(doc_file(&app, &id, crate::table::EXT)?).map_err(|_| "it’s no longer kept on this Mac")?)
}
#[tauri::command(async)]
pub fn library(app: tauri::AppHandle, webview: tauri::Webview) -> Result<Value, String> {
  let all = self::all(app)?;
  Ok(if webview.label() == "main" { all } else { for_tab(all, crate::manager::tab_with(webview.label()).ok().as_deref()) })
}
/// The library as a card in a tab sees it (the user's choice, 2026-12-29: a tab's cards are its
/// own, the files and tables shared): the shared documents, and that tab's own, none of another's.
pub fn for_tab(mut library: Value, tab: Option<&str>) -> Value {
  list_mut(&mut library, "documents").retain(|d| d["tab"].as_str().is_none_or(|t| Some(t) == tab));
  library
}
/// Every document, every tab's.
pub fn all(app: tauri::AppHandle) -> Result<Value, String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  read(&app)
}
/// Every page showing the library hears of a change (`library-changed`), and the window's, which
/// closes the cards showing a document that's gone.
#[tauri::command(async)]
pub fn library_change(app: tauri::AppHandle, what: Value) -> Result<Value, String> {
  let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
  let mut library = read(&app)?;
  let mut id = crate::space::new_id(if what["do"] == "variation-new" { "v" } else { "f" });
  if what["do"] == "new" {
    change(&mut library.clone(), &what, "d-0")?; // (that it can be, before its file's written)
    id = write_doc(&app, &clean(&what["name"])?, "pdf", json!([]), "pdf", &blank())?.0;
  }
  let from = place_of(&library, what["preview"].as_str().unwrap_or(""), what["variation"].as_str()).map_or(Value::Null, |(_, v)| v["preview"]["from"].clone());
  let gone = change(&mut library, &what, &id)?;
  // (The files first: one left behind would be found again as a document.)
  let discarded = what["do"] == "draft-discard";
  if !discarded { for id in &gone { remove(&app, id)?; } }
  write(&app, &library)?;
  // (Written: let go, as finding its threads reads the library, which waits for it.)
  drop(_held);
  // (A preview's after: one that couldn't be discarded is still all there.)
  if discarded { for id in &gone { carry_threads(&app, id, from.as_str().unwrap_or("")); let _ = remove(&app, id); } }
  // Cards showing a preview that's discarded go back to the draft it was written from.
  let moved = match gone.first().filter(|_| discarded) { Some(p) => json!({ p: from }), None => json!({}) };
  // (Cards showing a variation that's gone close, whichever of its drafts they show.)
  let left = if what["do"] == "variation-delete" { what["variation"].clone() } else { Value::Null };
  let _ = app.emit("library-changed", json!({ "library": library, "gone": if discarded { vec![] } else { gone }, "left": left, "moved": moved }));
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
  fn pdfs_and_markdown_keep_to_their_own_folders() {
    let mut l = filled();
    list_mut(&mut l, "documents").push(document("d2", "Plan", "note", 6));
    change(&mut l, &json!({ "do": "folder-new", "name": "Notes", "to": null, "kind": "note" }), "f3").unwrap();
    assert!(change(&mut l, &json!({ "do": "move", "id": "d2", "to": "f1" }), "").is_err());
    assert!(change(&mut l, &json!({ "do": "move", "id": "d1797560596677945-0", "to": "f3" }), "").is_err());
    change(&mut l, &json!({ "do": "move", "id": "d2", "to": "f3" }), "").unwrap();
    assert!(change(&mut l, &json!({ "do": "folder-move", "id": "f3", "to": "f1" }), "").is_err());
    assert!(change(&mut l, &json!({ "do": "folder-new", "name": "In", "to": "f1", "kind": "note" }), "f4").is_err());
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
  fn a_variation_shares_the_drafts_it_began_from() {
    let mut l = filled();
    let id = json!("d1797560596677945-0");
    list_mut(&mut l["documents"][0]["variations"][0], "drafts").extend([json!({ "id": "d2" }), json!({ "id": "d3" })]);
    let new = |l: &mut Value, purpose: &str, draft: &str| change(l, &json!({ "do": "variation-new", "id": id, "variation": "original", "draft": draft, "purpose": purpose }), "v1");
    assert!(new(&mut l, "  ", "d2").is_err() && new(&mut l, "A job", "d9").is_err());
    new(&mut l, "The product lead role at Acme, which wants somebody\nwho leads", "d2").unwrap();
    let v = l["documents"][0]["variations"][1].clone();
    assert_eq!(v["name"], "The product lead role at Acme, which…");
    assert_eq!(list(&v, "drafts").iter().map(|d| d["id"].as_str().unwrap()).collect::<Vec<_>>(), ["d1797560596677945-0", "d2"]);
    assert_eq!(place_of(&l, "d2", Some("v1")).unwrap().1["id"], "v1");
    // What's written in it is its own, and goes with it; what it shares stays.
    list_mut(&mut l["documents"][0]["variations"][1], "drafts").push(json!({ "id": "d4" }));
    l["documents"][0]["variations"][1]["preview"] = json!({ "id": "d5", "from": "d4" });
    let end = |l: &mut Value, v: &str| change(l, &json!({ "do": "variation-delete", "id": id, "variation": v }), "");
    assert!(end(&mut l, "original").is_err());
    assert_eq!(end(&mut l, "v1").unwrap(), ["d4", "d5"]);
    assert_eq!(files_of(&l["documents"][0]), ["d1797560596677945-0", "d2", "d3"]);
  }
  #[test]
  fn only_the_user_makes_a_preview_a_draft() {
    let mut l = filled();
    let id = json!("d1797560596677945-0");
    l["documents"][0]["variations"][0]["preview"] = json!({ "id": "d9-0", "from": id, "summary": "Shorter" });
    assert_eq!(files_of(&l["documents"][0]), ["d1797560596677945-0", "d9-0"]);
    assert_eq!(place_of(&l, "d9-0", Some("gone")).unwrap().1["id"], "original");
    let decide = |l: &mut Value, what: &str, preview: &str| change(l, &json!({ "do": what, "id": id, "variation": "original", "preview": preview }), "");
    assert!(decide(&mut l, "draft-accept", "d8-0").is_err());
    let mut other = l.clone();
    assert_eq!(decide(&mut other, "draft-discard", "d9-0").unwrap(), ["d9-0"]);
    assert_eq!(files_of(&other["documents"][0]), ["d1797560596677945-0"]);
    assert!(decide(&mut l, "draft-accept", "d9-0").unwrap().is_empty());
    let v = &l["documents"][0]["variations"][0];
    assert!(v["preview"].is_null() && v["drafts"][1]["id"] == "d9-0" && v["drafts"][1]["summary"] == "Shorter");
    assert!(decide(&mut l, "draft-accept", "d9-0").is_err());
  }
  #[test]
  fn each_document_and_folder_is_a_file_of_its_own() {
    let dir = std::env::temp_dir().join(format!("openp41ge-library-{}", crate::space::new_id("t")));
    let mut l = filled();
    write_at(&dir, &l).unwrap();
    assert!(dir.join("documents/d1797560596677945-0.json").exists() && dir.join("folders/f1.json").exists() && dir.join("folders/f2.json").exists());
    // (Only what's changed is written; what's gone is deleted.)
    let kept = fs::metadata(dir.join("folders/f1.json")).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    change(&mut l, &json!({ "do": "folder-delete", "id": "f2" }), "").unwrap();
    change(&mut l, &json!({ "do": "rename", "id": "d1797560596677945-0", "name": "CV 2" }), "").unwrap();
    write_at(&dir, &l).unwrap();
    assert!(!dir.join("folders/f2.json").exists());
    assert_eq!(fs::metadata(dir.join("folders/f1.json")).unwrap().modified().unwrap(), kept);
    let again = read_at(&dir, &dir.join("docs")).unwrap();
    assert_eq!((&again["documents"][0]["name"], again["folders"].as_array().unwrap().len()), (&json!("CV 2"), 1));
    // (One that can't be read is put aside, not lost, and not written over.)
    fs::write(dir.join("documents/d2.json"), "{ half").unwrap();
    assert_eq!(read_at(&dir, &dir.join("docs")).unwrap()["documents"].as_array().unwrap().len(), 1);
    assert!(dir.join("documents/d2.damaged").exists());
    let _ = fs::remove_dir_all(&dir);
  }
  #[test]
  fn an_empty_document_goes_in_its_folder() {
    let mut l = filled();
    change(&mut l, &json!({ "do": "new", "name": "Notes", "to": "f1" }), &crate::space::new_id("d")).unwrap();
    assert_eq!((&l["documents"][1]["name"], &l["documents"][1]["folder"]), (&json!("Notes"), &json!("f1")));
    assert!(l["documents"][1]["added"].as_u64().unwrap() >= now_ms() - 1000);
    assert!(change(&mut l, &json!({ "do": "new", "name": "Notes", "to": "gone" }), "d1-1").is_err());
    let pdf = String::from_utf8(blank()).unwrap();
    let xref: usize = pdf.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
    assert!(pdf[xref..].starts_with("xref") && pdf[pdf[xref..].lines().nth(3).unwrap()[..10].parse::<usize>().unwrap()..].starts_with("1 0 obj"));
  }
  #[test]
  fn markdown_is_read_however_its_written() {
    assert_eq!(note_text("# Été\r\nb\rc".as_bytes()).unwrap(), "# Été\nb\nc");
    assert_eq!(note_text(b"\xEF\xBB\xBFa").unwrap(), "a");
    assert_eq!(note_text(b"\xFF\xFEa\0\xE9\0").unwrap(), "aé");
    assert!(note_text(b"%P\0\0").is_err());
  }
  #[test]
  fn names_are_one_line_and_never_empty() {
    let mut l = filled();
    change(&mut l, &json!({ "do": "rename", "id": "d1797560596677945-0", "name": "  My\n CV " }), "").unwrap();
    assert_eq!(l["documents"][0]["name"], "My CV");
    assert!(change(&mut l, &json!({ "do": "rename", "id": "d1797560596677945-0", "name": "  " }), "").is_err());
    assert_eq!(given_at("d1797560596677945-0", &json!({})), 1797560596677);
    assert_eq!(given_at("d-3f0a", &json!({ "added": 7 })), 7);
  }
}
