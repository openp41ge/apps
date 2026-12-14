// openp41ge, on Tauri: one window, its bar a page of our own (bar.html) under every other
// view, and each tab a web view of its own laid over it where its column is. A tab is a column's
// Home (home.html, ours), a web page, or a PDF (pdf.html, ours).
use serde_json::{json, Value};
use std::{collections::HashMap, fs, sync::{LazyLock, Mutex}};
use tauri::{
  Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewBuilder, WebviewUrl,
};

/// Documents the user has given the window (a PDF dropped on it), kept by an id of their own while
/// a card shows them: a card's page asks for its document's bytes by that id, never by a path, so
/// our pages can read only what the user gave them.
static DOCS: LazyLock<Mutex<(u64, HashMap<String, Vec<u8>>)>> = LazyLock::new(|| Mutex::new((0, HashMap::new())));

/// Keeps a document's bytes (the request's body), giving its id.
#[tauri::command]
fn doc_keep(request: tauri::ipc::Request) -> Result<String, String> {
  let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("expected the document's bytes".into()) };
  Ok(keep_doc(bytes.clone()))
}
fn keep_doc(bytes: Vec<u8>) -> String {
  let mut docs = DOCS.lock().unwrap();
  docs.0 += 1;
  let id = format!("d{}", docs.0);
  docs.1.insert(id.clone(), bytes);
  id
}

/// A kept document's bytes, as an ArrayBuffer in the page.
#[tauri::command]
fn doc_bytes(id: String) -> Result<tauri::ipc::Response, String> {
  DOCS.lock().unwrap().1.get(&id).map(|b| tauri::ipc::Response::new(b.clone())).ok_or_else(|| format!("no document {id}"))
}

/// Lets a document go once no card shows it.
#[tauri::command]
fn doc_forget(id: String) {
  DOCS.lock().unwrap().1.remove(&id);
}

/// Makes a tab's view: `home.html?…` (ours) or a URL, with a script run before the page's own.
#[tauri::command]
fn view_open(app: tauri::AppHandle, label: String, url: String, script: Option<String>, x: f64, y: f64, w: f64, h: f64, clear: Option<bool>) -> Result<(), String> {
  let window = app.get_window("main").ok_or("no window")?;
  let site = url.starts_with("http");
  let target = if site { WebviewUrl::External(Url::parse(&url).map_err(|e| e.to_string())?) } else { WebviewUrl::App(url.into()) };
  let bar = app.clone();
  let mut builder = WebviewBuilder::new(&label, target)
    .on_document_title_changed(move |view, title| { let _ = bar.emit_to("main", "view-title", json!({ "label": view.label(), "title": title })); })
    // Loading from the moment a navigation is asked for (wry's Started comes only as the page
    // commits, just before it finishes), until its WKWebView says it isn't loading.
    .on_navigation({
      let (app, label) = (app.clone(), label.clone());
      move |url| {
        // A PDF dropped on a card's page: WebKit would load it there, in the card's place. It
        // becomes a PDF card of its own instead, the card dropped on staying as it was.
        if url.scheme() == "file" {
          if let Ok(path) = url.to_file_path() {
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
              let app = app.clone();
              std::thread::spawn(move || match fs::read(&path) {
                Ok(bytes) => {
                  let doc = keep_doc(bytes);
                  let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                  let _ = app.emit_to("main", "doc-dropped", json!({ "doc": doc, "name": name }));
                }
                Err(e) => eprintln!("dropped {} not read: {e}", path.display()),
              });
              return false;
            }
          }
        }
        watch_loading(&app, &label);
        true
      }
    })
    .on_page_load({
      let bar = app.clone();
      move |view, page| {
        if matches!(page.event(), tauri::webview::PageLoadEvent::Started) { watch_loading(&bar, view.label()); }
        if matches!(page.event(), tauri::webview::PageLoadEvent::Finished) {
          eprintln!("loaded {} {}", view.label(), page.url());
          // With whether it can go back or forward (its head's buttons), asked of its WKWebView.
          let (bar, label, url) = (bar.clone(), view.label().to_string(), page.url().to_string());
          let _ = view.with_webview(move |web| {
            let (back, forward) = history_of(web.inner());
            let _ = bar.emit_to("main", "view-url", json!({ "label": label, "url": url, "back": back, "forward": forward }));
          });
        }
      }
    });
  if let Some(script) = script { builder = builder.initialization_script(script); }
  // (A card's head: see-through, so only what it draws past the card shows, its focus line.)
  if clear == Some(true) { builder = builder.transparent(true); }
  // Every card's page says it's Safari, as WebKit's own doesn't (no "Version/… Safari/…"), and
  // sites then take it for an old browser: DuckDuckGo laid itself out 1072 wide in a 456 card.
  // A new card starts on our page and goes to a site in the same view, so not only sites'.
  if clear != Some(true) {
    builder = builder.user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.5 Safari/605.1.15");
    // A page's own drag and drop, as in Safari (Tauri's handler would take every drop for its
    // files), and a link dragged out of it reaching the window's page (a new card at the top).
    builder = builder.disable_drag_drop_handler();
  }
  window.add_child(builder, LogicalPosition::new(x, y), LogicalSize::new(w, h)).map_err(|e| e.to_string())?;
  Ok(())
}

/// Where each view goes, and which show: [{ label, x, y, w, h, shown }].
#[tauri::command]
fn views_place(app: tauri::AppHandle, places: Vec<HashMap<String, Value>>, window: Option<Vec<f64>>) {
  // All at once: every page, frame and cut changed in one transaction, on the main thread, so a
  // card and the cut round it in the page behind are never drawn a frame apart. A page not placed
  // before is first found through its web view (its view's address is then known).
  let mut known = Vec::new();
  for place in places {
    let Some(label) = place["label"].as_str().map(String::from) else { continue };
    let n = |k: &str| place[k].as_f64().unwrap_or(0.0);
    let (x, y, w, h, shown) = (n("x"), n("y"), n("w").max(1.0), n("h").max(1.0), place["shown"].as_bool().unwrap_or(false));
    let zoom = place.get("zoom").and_then(|z| z.as_f64()).unwrap_or(1.0);
    let front = place.get("front").and_then(|f| f.as_bool()).unwrap_or(false);
    let alpha = place.get("alpha").and_then(|a| a.as_f64()).unwrap_or(1.0);
    let rects = |key: &str| place.get(key).and_then(|c| c.as_array()).map(|rects| rects.iter().filter_map(|r| r.as_array()).map(|r| {
      let v: Vec<f64> = r.iter().map(|n| n.as_f64().unwrap_or(0.0)).collect();
      (v[0], v[1], v[2], v[3])
    }).collect::<Vec<_>>());
    let (hits, shows) = (rects("hits"), rects("shows"));
    let top = place.get("top").and_then(|t| t.as_f64()).unwrap_or(0.0);
    let head = place.get("head").and_then(|t| t.as_str()).map(String::from);
    let head_laid = place.get("headLaid").and_then(|t| t.as_f64()).unwrap_or(39.0);
    // The page's own size, when the bar sets it apart from what shows (a card gliding: laid out
    // once, as large as either end, and shown at its top left, cut by the card's edges).
    let laid = place.get("laid").and_then(|l| l.as_array()).map(|l| (l[0].as_f64().unwrap_or(1.0).max(1.0), l[1].as_f64().unwrap_or(1.0).max(1.0)));
    // Its bottom corners' radii (left, right), following the window's where it sits in them.
    // How far the head reaches past the card's left, right and top (its outline while typing).
    let grow = place.get("grow").and_then(|g| g.as_array()).map(|g| (g[0].as_f64().unwrap_or(0.0), g[1].as_f64().unwrap_or(0.0))).unwrap_or((0.0, 0.0));
    let round = place.get("round").and_then(|r| r.as_array()).map(|r| (r[0].as_f64().unwrap_or(0.0), r[1].as_f64().unwrap_or(0.0))).unwrap_or((0.0, 0.0));
    let clip = place.get("clip").and_then(|c| c.as_array()).map(|c| { let v: Vec<f64> = c.iter().map(|n| n.as_f64().unwrap_or(0.0)).collect(); (v[0], v[1], v[2], v[3]) });
    // The colour of its page's edge, the head's border colour (0–255 each).
    let edge = place.get("edge").and_then(|e| e.as_array()).map(|e| (e[0].as_f64().unwrap_or(0.0) / 255.0, e[1].as_f64().unwrap_or(0.0) / 255.0, e[2].as_f64().unwrap_or(0.0) / 255.0));
    let fill = place.get("fill").and_then(|e| e.as_array()).map(|e| (e[0].as_f64().unwrap_or(0.0) / 255.0, e[1].as_f64().unwrap_or(0.0) / 255.0, e[2].as_f64().unwrap_or(0.0) / 255.0));
    let p = holder::Place { label: label.clone(), x, y, w, h, shown, zoom, front, alpha, clip, shows, hits, top, head, head_laid, round, grow, edge, fill, laid };
    match holder::page_of(&label) {
      Some(page) => known.push((page, p)),
      None => {
        if let Some(view) = app.get_webview(&label) { let _ = view.with_webview(move |page| holder::place(page.inner(), p)); }
      }
    }
  }
  // The window's own frame with them, when the bar moves it (its zoom, `zoomWindow`): set first, in
  // the same turn, so its cards are placed for the size it now is, never a frame behind it.
  let frame = window.filter(|r| r.len() == 4).zip(app.get_window("main").and_then(|w| w.ns_window().ok()).map(|p| p as usize));
  if known.is_empty() && frame.is_none() { return; }
  let _ = app.run_on_main_thread(move || {
    objc2_quartz_core::CATransaction::begin();
    objc2_quartz_core::CATransaction::setDisableActions(true);
    if let Some((r, ns)) = &frame { unsafe { set_window_frame(*ns, r[0], r[1], r[2], r[3]); } }
    // (Each still open: one closed since is passed over.)
    for (page, p) in known { if holder::page_of(&p.label) == Some(page) { holder::place(page as *mut std::ffi::c_void, p); } }
    objc2_quartz_core::CATransaction::commit();
  });
}

// Each page's view sits in a holder view of its own, the size of its column, which is what's
// placed: WebKit's Web Inspector docks inside the page view's parent, filling it, so with the page
// straight in the window's content view (as wry adds it) a docked inspector took the whole window.
// The focus zone's bars never become the active window (the main window's traffic lights would
// grey), and macOS sends such a window no pointer moves: so no hover, and no cursor from its page.
// A tracking area on each, active always, sets the resize cursor and tells the main window when the
// pointer comes and goes (`zone-hover`), which lights both bars.
#[cfg(target_os = "macos")]
#[allow(deprecated)]
mod hover {
  use objc2::{define_class, msg_send, rc::Retained, runtime::NSObject, AllocAnyThread, MainThreadMarker, MainThreadOnly};
  use objc2_app_kit::{NSCursor, NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow};
  use objc2_foundation::NSRect;
  use std::{ffi::c_void, sync::OnceLock};
  use tauri::Emitter;

  static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

  define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "Openp41geZoneBarHover"]
    struct Watcher;

    impl Watcher {
      #[unsafe(method(mouseEntered:))]
      fn entered(&self, _event: &NSEvent) {
        NSCursor::resizeLeftRightCursor().set();
        if let Some(app) = APP.get() { let _ = app.emit_to("main", "zone-hover", serde_json::json!({ "on": true })); }
      }
      #[unsafe(method(mouseExited:))]
      fn exited(&self, _event: &NSEvent) {
        NSCursor::arrowCursor().set();
        if let Some(app) = APP.get() { let _ = app.emit_to("main", "zone-hover", serde_json::json!({ "on": false })); }
      }
      #[unsafe(method(cursorUpdate:))]
      fn cursor(&self, _event: &NSEvent) { NSCursor::resizeLeftRightCursor().set(); }
    }
  );

  // The dock's: where the pointer is over it, sent to its page (`dock-pointer`, in its points from
  // the top left; `out` once it leaves), which lights the button under it.
  define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "Openp41geDockHover"]
    struct DockWatcher;

    impl DockWatcher {
      // Entering, the arrow, and the window's page told (`dock-hover`): what it lit under the dock
      // (a column's divider, a card's edge) goes out, as it never hears the pointer leave it.
      #[unsafe(method(mouseEntered:))]
      fn entered(&self, event: &NSEvent) {
        NSCursor::arrowCursor().set();
        // (Where the pointer is, the window's page asks of the app while it's here: the moves this
        // heard came from either window, in either's points, and the dock's small card, leaning
        // after both, went back and forth.)
        let _ = event;
        if let Some(app) = APP.get() { let _ = app.emit_to("main", "dock-hover", serde_json::json!({ "on": true })); }
      }
      #[unsafe(method(cursorUpdate:))]
      fn cursor(&self, _event: &NSEvent) { NSCursor::arrowCursor().set(); }
      #[unsafe(method(mouseExited:))]
      fn exited(&self, _event: &NSEvent) {
        if let Some(app) = APP.get() { let _ = app.emit_to("main", "dock-hover", serde_json::json!({ "on": false })); }
      }
    }
  );

  pub fn watch_dock(app: &tauri::AppHandle, ns_window: *mut c_void) {
    let _ = APP.set(app.clone());
    let Some(mtm) = MainThreadMarker::new() else { return };
    unsafe {
      let window: &NSWindow = &*(ns_window as *const NSWindow);
      let Some(view): Option<Retained<NSView>> = window.contentView() else { return };
      let watcher: Retained<DockWatcher> = msg_send![DockWatcher::alloc(mtm), init];
      let options = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::CursorUpdate | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
      let area = NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), NSRect::ZERO, options, Some(&watcher), None);
      view.addTrackingArea(&area);
      std::mem::forget(watcher);
    }
  }

  pub fn watch(app: &tauri::AppHandle, ns_window: *mut c_void) {
    let _ = APP.set(app.clone());
    let Some(mtm) = MainThreadMarker::new() else { return };
    unsafe {
      let window: &NSWindow = &*(ns_window as *const NSWindow);
      let Some(view): Option<Retained<NSView>> = window.contentView() else { return };
      let watcher: Retained<Watcher> = msg_send![Watcher::alloc(mtm), init];
      let options = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::CursorUpdate | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
      let area = NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), NSRect::ZERO, options, Some(&watcher), None);
      view.addTrackingArea(&area);
      // A tracking area doesn't keep its owner: kept for the window's life, which is the app's.
      std::mem::forget(watcher);
    }
  }
}

#[cfg(target_os = "macos")]
mod holder {
  use objc2::{define_class, msg_send, rc::Retained, runtime::AnyObject, MainThreadMarker, MainThreadOnly};
  use objc2_app_kit::{NSApplication, NSAutoresizingMaskOptions, NSEventType, NSView, NSWindowOrderingMode};
  use objc2_foundation::{NSPoint, NSPointInRect, NSRect, NSSize};
  use std::{collections::HashMap, ffi::c_void, sync::{Mutex, OnceLock}};
  use tauri::Emitter;

  pub static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
  // By holder: its page's label, and what of it shows past the cards in front (in its own points;
  // none, all of it). A click anywhere else isn't its: it falls through to what's drawn in front,
  // a card's head or edges in the window's own page, though the page's view is over them.
  struct Hits { label: String, shows: Option<Vec<NSRect>> }
  // Each page's view by its label, once placed.
  static PAGES: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
  // Each card's head's web view by its label, once known (`attach_head`).
  static HEADS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
  pub fn head_of(label: &str) -> Option<usize> { HEADS.lock().unwrap().as_ref().and_then(|m| m.get(label).copied()) }
  pub fn know_head(label: String, view: *mut c_void) {
    HEADS.lock().unwrap().get_or_insert_with(HashMap::new).insert(label.clone(), view as usize);
    // Out of sight until its card takes it in; and see-through, so only what its page draws past
    // the card shows (the focus line), and what's under it there (a lit edge) shows through.
    unsafe {
      let web: &NSView = &*(view as *const NSView);
      web.setHidden(true);
      let no = objc2_foundation::NSNumber::new_bool(false);
      let _: () = msg_send![web, setValue: &*no, forKey: &*objc2_foundation::NSString::from_str("drawsBackground")];
      let clear = objc2_app_kit::NSColor::clearColor();
      let sel = objc2::sel!(setUnderPageBackgroundColor:);
      let responds: bool = msg_send![web, respondsToSelector: sel];
      if responds { let _: () = msg_send![web, setUnderPageBackgroundColor: &*clear]; }
    }
  }
  pub fn forget_head(label: &str) {
    if let Some(view) = HEADS.lock().unwrap().get_or_insert_with(HashMap::new).remove(label) {
      unsafe { let web: &NSView = &*(view as *const NSView); web.removeFromSuperview(); }
    }
  }
  pub fn page_of(label: &str) -> Option<usize> { PAGES.lock().unwrap().as_ref().and_then(|m| m.get(label).copied()) }
  static HITS: Mutex<Option<HashMap<usize, Hits>>> = Mutex::new(None);

  define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "Openp41geCardHolder"]
    struct Holder;

    impl Holder {
      #[unsafe(method(hitTest:))]
      fn hit_test(&self, point: NSPoint) -> *mut NSView {
        let local = self.convertPoint_fromView(point, unsafe { self.superview() }.as_deref());
        let key = self as *const Self as usize;
        let label = {
          let hits = HITS.lock().unwrap();
          match hits.as_ref().and_then(|h| h.get(&key)) {
            Some(Hits { shows: Some(rects), .. }) if !rects.iter().any(|r| NSPointInRect(local, *r)) => return std::ptr::null_mut(),
            Some(h) => Some(h.label.clone()),
            None => None,
          }
        };
        let hit: *mut NSView = unsafe { msg_send![super(self), hitTest: point] };
        // A press on its page brings its card to the front.
        if !hit.is_null() {
          let mtm = MainThreadMarker::from(self);
          let pressed = NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|e| e.r#type() == NSEventType::LeftMouseDown);
          if let (true, Some(label), Some(app)) = (pressed, label, APP.get()) {
            let _ = app.emit_to("main", "view-pressed", serde_json::json!({ "label": label }));
          }
        }
        hit
      }
    }
  );

  // A page's edge: drawn only, never taking a click.
  define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "Openp41geCardEdge"]
    struct Edge;

    impl Edge {
      #[unsafe(method(hitTest:))]
      fn hit_test(&self, _point: NSPoint) -> *mut NSView { std::ptr::null_mut() }
    }
  );

  pub struct Place { pub label: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub shown: bool, pub zoom: f64, pub front: bool, pub alpha: f64, pub clip: Option<(f64, f64, f64, f64)>, pub shows: Option<Vec<(f64, f64, f64, f64)>>, pub hits: Option<Vec<(f64, f64, f64, f64)>>, pub top: f64, pub head: Option<String>, pub head_laid: f64, pub round: (f64, f64), pub grow: (f64, f64), pub edge: Option<(f64, f64, f64)>, pub fill: Option<(f64, f64, f64)>, pub laid: Option<(f64, f64)> }

  // Each page sits in two views of ours: a holder, what of it shows (clipped, masked, placed and
  // faded), and in that a scaler, the page's card, whose bounds are the page's own size while its
  // frame is the card's: so the page is drawn scaled, as a picture is, and never told of a new size
  // (no layout again as a card shrinks or grows). By the page's address: the size it was last laid
  // out at, and the mask last set.
  struct Held { laid: (f64, f64), mask: String, head: usize, head_laid: (f64, f64), edge: usize, fill: usize }
  static HELD: Mutex<Option<HashMap<usize, Held>>> = Mutex::new(None);

  pub fn place(page: *mut c_void, p: Place) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    unsafe {
      let web: &NSView = &*(page as *const NSView);
      let mut held = HELD.lock().unwrap();
      let held = held.get_or_insert_with(HashMap::new);
      let (holder, scaler): (Retained<NSView>, Retained<NSView>) = if held.contains_key(&(page as usize)) {
        let Some(scaler) = web.superview() else { return };
        let Some(holder) = scaler.superview() else { return };
        (holder, scaler)
      } else {
        let Some(parent) = web.superview() else { return };
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(p.w, p.h));
        let holder: Retained<Holder> = msg_send![Holder::alloc(mtm), initWithFrame: frame];
        let holder: Retained<NSView> = Retained::into_super(holder);
        holder.setClipsToBounds(true);
        let scaler = NSView::initWithFrame(NSView::alloc(mtm), frame);
        // The card's head: a small web view of its own (head.html), held here above the page so
        // the two move as one, scaled as the page is (its own size the head's at full size).
        let head = NSView::initWithFrame(NSView::alloc(mtm), NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(p.w, p.top.max(1.0))));
        parent.addSubview(&holder);
        holder.addSubview(&scaler);
        holder.addSubview(&head);
        scaler.addSubview(web);
        web.setFrame(frame);
        // Sized only here, by the page's own size: resized with its holder as well, by AppKit, the
        // two drifted apart as a card scaled (its page left short of its head, a gap between).
        web.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
        web.setHidden(false);
        // The page's edge: a border drawn over it, as the head has its own (a view that takes no
        // clicks, above the page).
        let edge: Retained<Edge> = msg_send![Edge::alloc(mtm), initWithFrame: frame];
        let edge: Retained<NSView> = Retained::into_super(edge);
        // Under the head, which covers its top line (the head and the page meet with no line).
        holder.addSubview_positioned_relativeTo(&edge, NSWindowOrderingMode::Below, Some(&head));
        let edge_ptr = &*edge as *const NSView as usize; // (kept by the holder, as its subview)
        // Under everything, the whole card (head and page) in the head's colour: as a card is
        // resized its web views draw their new size a frame or two after they're given it, and
        // nothing of the card is ever see-through meanwhile (the user's choice, 2026-12-13).
        let fill = NSView::initWithFrame(NSView::alloc(mtm), frame);
        fill.setWantsLayer(true);
        holder.addSubview_positioned_relativeTo(&fill, NSWindowOrderingMode::Below, Some(&scaler));
        let fill_ptr = &*fill as *const NSView as usize;
        held.insert(page as usize, Held { laid: (p.w, p.h), mask: String::new(), head: &*head as *const NSView as usize, head_laid: (0.0, 0.0), edge: edge_ptr, fill: fill_ptr });
        HITS.lock().unwrap().get_or_insert_with(HashMap::new).insert(&*holder as *const NSView as usize, Hits { label: p.label.clone(), shows: None });
        PAGES.lock().unwrap().get_or_insert_with(HashMap::new).insert(p.label.clone(), page as usize);
        (holder, scaler)
      };
      let Some(window_view) = holder.superview() else { return };
      let state = held.get_mut(&(page as usize)).unwrap();
      // The holder is what of the card shows, its head (`top` above the page) and its page: all of
      // it, or the part inside the clip.
      // (`g` past its left and right, `gt` above.)
      let (g, gt) = p.grow;
      let (mut hx, mut hy, mut hw, mut hh) = (p.x - g, p.y - p.top - gt, p.w + 2.0 * g, p.h + p.top + gt);
      if let Some((cx, cy, cw, ch)) = p.clip {
        let (x1, y1) = (hx.max(cx), hy.max(cy));
        let (x2, y2) = ((p.x + p.w + g).min(cx + cw), (p.y + p.h).min(cy + ch));
        hx = x1; hy = y1; hw = (x2 - x1).max(0.0); hh = (y2 - y1).max(0.0);
      }
      let flip = |y: f64, h: f64| if window_view.isFlipped() { y } else { window_view.bounds().size.height - y - h };
      holder.setFrame(NSRect::new(NSPoint::new(hx, flip(hy, hh)), NSSize::new(hw, hh)));
      // The card in the holder (whose origin is its bottom left), and the page's own size in it.
      let scale = p.zoom.max(0.01);
      let laid = p.laid.map(|(w, h)| (w.round(), h.round())).unwrap_or(((p.w / scale).round(), (p.h / scale).round()));
      // Shown at its scale from the page's top left: the card's size unless laid apart from it, and
      // then what's past the card is cut off by the holder.
      let (sw, sh) = if p.laid.is_some() { (laid.0 * scale, laid.1 * scale) } else { (p.w, p.h) };
      scaler.setFrame(NSRect::new(NSPoint::new(p.x - hx, hh - (p.y - hy) - sh), NSSize::new(sw, sh)));
      scaler.setBounds(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(laid.0, laid.1)));
      // Laid out again only when the page's own size changes (a card resized), never as it scales.
      // Left alone otherwise, so a docked Web Inspector keeps the room it took.
      if (laid.0 - state.laid.0).abs() > 0.5 || (laid.1 - state.laid.1).abs() > 0.5 {
        web.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(laid.0, laid.1)));
        state.laid = laid;
      }
      let head_box: &NSView = &*(state.head as *const NSView);
      head_box.setFrame(NSRect::new(NSPoint::new(p.x - g - hx, hh - (p.y - p.top - gt - hy) - p.top - gt), NSSize::new(p.w + 2.0 * g, (p.top + gt).max(0.0))));
      head_box.setHidden(p.top < 1.0);
      if let Some(head) = p.head.as_deref().and_then(head_of) {
        let head_web: &NSView = &*(head as *const NSView);
        // Taken in the first time (or from the card's page before, if it changed).
        if !head_web.superview().is_some_and(|up| std::ptr::eq(&*up, head_box)) {
          head_web.removeFromSuperview();
          head_box.addSubview(head_web);
          head_web.setAutoresizingMask(NSAutoresizingMaskOptions::empty());
          head_web.setHidden(false);
          state.head_laid = (0.0, 0.0);
        }
        // Laid out at the head's full height, as wide as the card at that scale.
        let hs = (p.top / p.head_laid).max(0.01);
        let laid = (((p.w + 2.0 * g) / hs).round(), p.head_laid + gt / hs);
        head_box.setBounds(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(laid.0, laid.1)));
        if (laid.0 - state.head_laid.0).abs() > 0.5 || (laid.1 - state.head_laid.1).abs() > 0.5 {
          head_web.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(laid.0, laid.1)));
          state.head_laid = laid;
        }
      }
      {
        let fill: &NSView = &*(state.fill as *const NSView);
        fill.setFrame(NSRect::new(NSPoint::new(p.x - hx, hh - (p.y + p.h - hy)), NSSize::new(p.w, p.h + p.top)));
        fill.setHidden(p.fill.is_none());
        if let (Some(layer), Some((r, g, b))) = (fill.layer(), p.fill) {
          objc2_quartz_core::CATransaction::begin();
          objc2_quartz_core::CATransaction::setDisableActions(true);
          layer.setBackgroundColor(Some(&objc2_core_graphics::CGColor::new_srgb(r, g, b, 1.0)));
          objc2_quartz_core::CATransaction::commit();
        }
      }
      // The page's edge, on the page's frame: its sides and bottom (the head draws the top),
      // as thick as the head's border at this scale, its bottom corners as the holder's.
      {
        let edge: &NSView = &*(state.edge as *const NSView);
        let bw = scale.max(0.5);
        edge.setFrame(NSRect::new(NSPoint::new(p.x - hx, hh - (p.y - hy) - p.h), NSSize::new(p.w, p.h + bw)));
        edge.setWantsLayer(true);
        edge.setHidden(p.edge.is_none());
        if let (Some(layer), Some((r, g, b))) = (edge.layer(), p.edge) {
          use objc2_quartz_core::CACornerMask;
          let mut corners = CACornerMask::empty();
          if p.round.0 > 0.0 { corners |= CACornerMask::LayerMinXMinYCorner; }
          if p.round.1 > 0.0 { corners |= CACornerMask::LayerMaxXMinYCorner; }
          objc2_quartz_core::CATransaction::begin();
          objc2_quartz_core::CATransaction::setDisableActions(true);
          layer.setBorderWidth(bw);
          layer.setBorderColor(Some(&objc2_core_graphics::CGColor::new_srgb(r, g, b, 1.0)));
          layer.setCornerRadius(p.round.0.max(p.round.1));
          layer.setMaskedCorners(corners);
          layer.setCornerCurve(objc2_quartz_core::kCACornerCurveContinuous);
          objc2_quartz_core::CATransaction::commit();
        }
      }
      holder.setHidden(!p.shown || hw < 1.0 || hh < 1.0 || p.alpha <= 0.001);
      // Fading out, as its card takes its place at a side.
      holder.setAlphaValue(p.alpha.clamp(0.0, 1.0));
      // Its bottom corners rounded where it sits in the window's (the holder isn't flipped: its
      // bottom is min y).
      holder.setWantsLayer(true);
      if let Some(layer) = holder.layer() {
        use objc2_quartz_core::CACornerMask;
        let mut corners = CACornerMask::empty();
        if p.round.0 > 0.0 { corners |= CACornerMask::LayerMinXMinYCorner; }
        if p.round.1 > 0.0 { corners |= CACornerMask::LayerMaxXMinYCorner; }
        objc2_quartz_core::CATransaction::begin();
        objc2_quartz_core::CATransaction::setDisableActions(true);
        layer.setCornerRadius(p.round.0.max(p.round.1));
        layer.setMaskedCorners(corners);
        layer.setCornerCurve(objc2_quartz_core::kCACornerCurveContinuous);
        layer.setMasksToBounds(true);
        objc2_quartz_core::CATransaction::commit();
      }
      // Where it takes clicks (`hits`, as `shows`): what shows, less a strip along each edge of the
      // cards in front and of its own, where the window's page takes them (the edges to resize by).
      let local: Option<Vec<NSRect>> = p.hits.as_ref().map(|rects| rects.iter().map(|&(rx, ry, rw, rh)| NSRect::new(NSPoint::new(rx - hx, hh - (ry - hy) - rh), NSSize::new(rw, rh))).collect());
      if let Some(h) = HITS.lock().unwrap().get_or_insert_with(HashMap::new).get_mut(&(&*holder as *const NSView as usize)) { h.shows = local; }
      // What of the page shows past the cards in front of it (`shows`, rects in the window's points
      // from its top left): the rest masked out, so a card in front shows whole, its head too.
      let key = format!("{:?} {hx:.1} {hy:.1} {hw:.1} {hh:.1}", p.shows);
      if key != state.mask {
        state.mask = key;
        holder.setWantsLayer(true);
        if let Some(layer) = holder.layer() {
          objc2_quartz_core::CATransaction::begin();
          objc2_quartz_core::CATransaction::setDisableActions(true);
          match &p.shows {
            None => layer.setMask(None),
            Some(rects) => {
              let mask = objc2_quartz_core::CALayer::new();
              mask.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(hw, hh)));
              let black = objc2_core_graphics::CGColor::new_generic_gray(0.0, 1.0);
              for &(rx, ry, rw, rh) in rects {
                let piece = objc2_quartz_core::CALayer::new();
                piece.setFrame(NSRect::new(NSPoint::new(rx - hx, hh - (ry - hy) - rh), NSSize::new(rw, rh)));
                piece.setBackgroundColor(Some(&black));
                mask.addSublayer(&piece);
              }
              layer.setMask(Some(&mask));
            }
          }
          objc2_quartz_core::CATransaction::commit();
        }
      }
      if p.front {
        let last = window_view.subviews().lastObject();
        if last.map_or(true, |v| !std::ptr::eq(&*v, &*holder)) {
          window_view.addSubview_positioned_relativeTo(&holder, NSWindowOrderingMode::Above, None);
        }
      }
    }
  }

  // For testing: what takes a click at (x, y) in the window's points from its top left: the label
  // of the card's page, or the window's own page.
  // Every card's views, in the window's points (for checking).
  pub fn print_frames(ns_window: *mut c_void) {
    unsafe {
      let window: &objc2_app_kit::NSWindow = &*(ns_window as *const objc2_app_kit::NSWindow);
      let Some(content) = window.contentView() else { return };
      fn walk(view: &NSView, content: &NSView, depth: usize) {
        unsafe {
          let r = view.convertRect_toView(view.bounds(), Some(content));
          let name = view.class().name().to_str().unwrap_or("?").to_string();
          eprintln!("frames {}{} x {:.2} w {:.2} y {:.2} h {:.2} bounds {:.2}x{:.2}", "  ".repeat(depth), name, r.origin.x, r.size.width, r.origin.y, r.size.height, view.bounds().size.width, view.bounds().size.height);
          if depth < 3 { for sub in view.subviews().iter() { walk(&sub, content, depth + 1); } }
        }
      }
      for sub in content.subviews().iter() {
        if HITS.lock().unwrap().as_ref().is_some_and(|m| m.contains_key(&(&*sub as *const NSView as usize))) { walk(&sub, &content, 0); }
      }
    }
  }
  pub fn hit_at(ns_window: *mut c_void, x: f64, y: f64) -> String {
    unsafe {
      let window: &objc2_app_kit::NSWindow = &*(ns_window as *const objc2_app_kit::NSWindow);
      let Some(content) = window.contentView() else { return "no content".into() };
      let h = content.bounds().size.height;
      let point = if content.isFlipped() { NSPoint::new(x, y) } else { NSPoint::new(x, h - y) };
      let point = content.convertPoint_toView(point, content.superview().as_deref());
      let Some(mut view) = content.hitTest(point) else { return "nothing".into() };
      let hits = HITS.lock().unwrap();
      loop {
        if let Some(h) = hits.as_ref().and_then(|m| m.get(&(&*view as *const NSView as usize))) { return h.label.clone(); }
        match view.superview() { Some(up) => view = up, None => return "the window's page".into() }
      }
    }
  }

  // Every web view in the window hears every pointer move (a web view's tracking area covers it
  // whole, whatever is in front of it), and each sets the cursor from what's under the pointer
  // in its own page: the window's page, under every card, set the arrow as a card's page set the
  // hand, and the cursor flickered between them. So as the pointer moves onto another web view
  // (the one a click would reach, as the holders' hit test says), every other web view in the
  // window is told to ignore the pointer (WebKit's `_ignoresNonWheelEvents`; scrolling is still
  // theirs), and that one to take it. The move itself goes on as usual. (Handing each move to
  // the web view under it ourselves broke hovering: no cursors, no hover styles.)
  static UNDER: Mutex<usize> = Mutex::new(0);
  pub fn route_moves(ns_window: *mut c_void) {
    use block2::RcBlock;
    use objc2::runtime::{AnyClass, Sel};
    use objc2_app_kit::{NSEvent, NSEventMask, NSWindow};
    use std::ptr::NonNull;
    let main = ns_window as usize;
    let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
      unsafe {
        let ev = event.as_ref();
        let window: Option<Retained<NSWindow>> = msg_send![ev, window];
        let Some(window) = window else { return event.as_ptr() };
        if Retained::as_ptr(&window) as usize != main { return event.as_ptr(); }
        let Some(content) = window.contentView() else { return event.as_ptr() };
        let Some(web) = AnyClass::get(c"WKWebView") else { return event.as_ptr() };
        let is_web = |v: &NSView| -> bool { msg_send![v, isKindOfClass: web] };
        let at = ev.locationInWindow();
        let point = match content.superview() { Some(up) => up.convertPoint_fromView(at, None), None => at };
        let mut under: usize = 0;
        let mut view = content.hitTest(point);
        while let Some(v) = view {
          if is_web(&v) { under = Retained::as_ptr(&v) as usize; break; }
          view = v.superview();
        }
        let mut last = UNDER.lock().unwrap();
        if under == 0 || under == *last { return event.as_ptr(); }
        *last = under;
        let set = Sel::register(c"_setIgnoresNonWheelEvents:");
        fn each(v: &NSView, f: &mut dyn FnMut(&NSView)) { f(v); for s in v.subviews().iter() { each(&s, f); } }
        each(&content, &mut |v| {
          if !is_web(v) { return; }
          let ok: bool = msg_send![v, respondsToSelector: set];
          if ok { let _: () = msg_send![v, _setIgnoresNonWheelEvents: (v as *const NSView as usize != under)]; }
        });
        event.as_ptr()
      }
    });
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::MouseMoved, &block) };
    // Kept for the app's life.
    std::mem::forget(monitor);
  }

  // Takes the holder away with its page, before the page closes.
  pub fn remove(page: *mut c_void) {
    let mut held = HELD.lock().unwrap();
    if held.get_or_insert_with(HashMap::new).remove(&(page as usize)).is_none() { return };
    unsafe {
      let web: &NSView = &*(page as *const NSView);
      if let Some(holder) = web.superview().and_then(|scaler| scaler.superview()) {
        HITS.lock().unwrap().get_or_insert_with(HashMap::new).remove(&(&*holder as *const NSView as usize));
        PAGES.lock().unwrap().get_or_insert_with(HashMap::new).retain(|_, v| *v != page as usize);
        // The head goes on to the card's next page (or closes with the card): kept out of sight.
        let heads: Vec<usize> = HEADS.lock().unwrap().as_ref().map(|m| m.values().copied().collect()).unwrap_or_default();
        for head in heads {
          let head_web: &NSView = &*(head as *const NSView);
          if head_web.superview().and_then(|b| b.superview()).is_some_and(|h| std::ptr::eq(&*h, &*holder)) {
            head_web.removeFromSuperview();
            if let Some(window_view) = holder.superview() { window_view.addSubview(head_web); }
            head_web.setHidden(true);
          }
        }
        holder.removeFromSuperview();
      }
    }
  }

  pub fn page_zoom(page: *mut c_void, zoom: f64) {
    unsafe {
      let page_obj: &AnyObject = &*(page as *const AnyObject);
      let () = objc2::msg_send![page_obj, setPageZoom: zoom];
    }
  }
}

/// What the bar wants said (the app's log, as a terminal can't see the window).
#[tauri::command]
fn log(line: String) { eprintln!("bar: {line}"); }

/// OPENP41GE_DEMO: the bar opens a site and a board by itself.
#[tauri::command]
fn demo() -> bool { std::env::var("OPENP41GE_DEMO").is_ok() }

/// The focus zone's half bars: small windows of their own (`handle-<side>-<end>`), attached to the
/// main window, placed by the bar's page in its own points (the main window's content), here put on
/// the screen where the main window is.
#[tauri::command]
fn handles_place(app: tauri::AppHandle, places: Vec<HashMap<String, Value>>) {
  // (The main window, as a window: holding several web views, it's no longer a web view window.)
  let Some(main) = app.get_window("main") else { return };
  let scale = main.scale_factor().unwrap_or(1.0);
  let Ok(origin) = main.inner_position() else { return };
  let origin = origin.to_logical::<f64>(scale);
  for place in places {
    let Some(window) = place["label"].as_str().and_then(|l| app.get_webview_window(l)) else { continue };
    let n = |k: &str| place[k].as_f64().unwrap_or(0.0);
    let shown = place["shown"].as_bool().unwrap_or(false);
    // The overlay is never shown or hidden after it starts (showing a window brings it forward,
    // which took the focus from the main window mid-drag): it's made clear or not. The bars are
    // shown only when hidden.
    let overlay = window.label() == "overlay";
    if shown {
      let _ = window.set_position(LogicalPosition::new(origin.x + n("x"), origin.y + n("y")));
      let _ = window.set_size(LogicalSize::new(n("w"), n("h")));
      if !overlay && !window.is_visible().unwrap_or(false) {
        let _ = window.show();
        // Attached to the main window again: hiding a child window detaches it, and shown again it
        // was a window of its own, which went behind the main one once the app was left.
        // The overlay attached again after it, so what it draws (a card's lit edges) stays over the
        // bars (the user's choice, 2026-12-14: a side's handle, shown later, was drawn over them).
        let lid = app.get_webview_window("overlay").and_then(|o| o.ns_window().ok()).map(|o| o as usize);
        if let (Ok(parent), Ok(child)) = (main.ns_window(), window.ns_window()) {
          let (parent, child) = (parent as usize, child as usize);
          let _ = window.run_on_main_thread(move || unsafe {
            let parent: &objc2_app_kit::NSWindow = &*(parent as *const objc2_app_kit::NSWindow);
            let child: &objc2_app_kit::NSWindow = &*(child as *const objc2_app_kit::NSWindow);
            parent.addChildWindow_ordered(child, objc2_app_kit::NSWindowOrderingMode::Above);
            if let Some(lid) = lid {
              let lid: &objc2_app_kit::NSWindow = &*(lid as *const objc2_app_kit::NSWindow);
              parent.removeChildWindow(lid);
              parent.addChildWindow_ordered(lid, objc2_app_kit::NSWindowOrderingMode::Above);
            }
          });
        }
      }
    } else if !overlay && window.is_visible().unwrap_or(false) {
      let _ = window.hide();
    }
    if overlay { clear(&window, !shown); }
  }
}

/// Marks one of the main window's floating windows (the overlay, the focus zone's bars) transient,
/// hidden in Mission Control (and the overlay, not attached to it, left out of its frame there).
fn transient(window: &tauri::WebviewWindow) {
  #[cfg(target_os = "macos")]
  if let Ok(ns) = window.ns_window() {
    let ns = ns as usize;
    let _ = window.run_on_main_thread(move || unsafe {
      use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};
      let ns: &NSWindow = &*(ns as *const NSWindow);
      ns.setCollectionBehavior(ns.collectionBehavior() | NSWindowCollectionBehavior::Transient | NSWindowCollectionBehavior::FullScreenAuxiliary);
    });
  }
}

/// The overlay: attached to the main window at its level (the user's choice, 2026-12-14), so it's
/// on the window's Space only, goes behind another app's windows with it, and zooms with it in
/// Mission Control. Tried that day: on every Space, what it drew stayed on screen as a swipe took
/// the window's Space away; floating and transient, it stayed over other apps and faded on its own
/// in Mission Control; not attached and managed, Mission Control showed it as a window of its own.
fn own_space(window: &tauri::WebviewWindow) {
  #[cfg(target_os = "macos")]
  if let Ok(ns) = window.ns_window() {
    let ns = ns as usize;
    let _ = window.run_on_main_thread(move || unsafe {
      use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior as B};
      let ns: &NSWindow = &*(ns as *const NSWindow);
      ns.setCollectionBehavior(B::Managed | B::IgnoresCycle | B::FullScreenAuxiliary);
      ns.setLevel(objc2_app_kit::NSNormalWindowLevel);
    });
  }
}

/// Whether Mission Control is open: a window of the Dock's, above the desktop, covering the screen
/// (the Dock's own bar, at the same level, never does).
#[cfg(target_os = "macos")]
fn mission_control(mtm: Option<objc2::MainThreadMarker>) -> bool {
  use objc2::runtime::AnyObject;
  use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption};
  use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
  let Some(screen) = mtm.and_then(objc2_app_kit::NSScreen::mainScreen) else { return false };
  let size = screen.frame().size;
  let Some(list) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0) else { return false };
  // (A CFArray of CFDictionaries is an NSArray of NSDictionaries.)
  let list: &NSArray<NSDictionary<NSString, AnyObject>> = unsafe { &*((&*list) as *const _ as *const NSArray<NSDictionary<NSString, AnyObject>>) };
  let number = |d: &NSDictionary<NSString, AnyObject>, k: &str| d.objectForKey(&NSString::from_str(k)).and_then(|o| o.downcast::<NSNumber>().ok()).map(|n| n.doubleValue());
  list.iter().any(|w| {
    let owner = w.objectForKey(&NSString::from_str("kCGWindowOwnerName")).and_then(|o| o.downcast::<NSString>().ok()).map(|s| s.to_string());
    if owner.as_deref() != Some("Dock") || number(&w, "kCGWindowLayer").unwrap_or(0.0) <= 0.0 { return false; }
    let Some(bounds) = w.objectForKey(&NSString::from_str("kCGWindowBounds")).and_then(|o| o.downcast::<NSDictionary>().ok()) else { return false };
    let bounds: &NSDictionary<NSString, AnyObject> = unsafe { &*((&*bounds) as *const NSDictionary as *const NSDictionary<NSString, AnyObject>) };
    number(bounds, "Width").unwrap_or(0.0) >= size.width * 0.9 && number(bounds, "Height").unwrap_or(0.0) >= size.height * 0.9
  })
}

/// Makes a window clear (or not), leaving it where it is in the order of windows.
fn clear(window: &tauri::WebviewWindow, clear: bool) {
  OVERLAY_CLEAR.store(clear, std::sync::atomic::Ordering::Relaxed);
  #[cfg(target_os = "macos")]
  if let Ok(ns) = window.ns_window() {
    let ns = ns as usize;
    let _ = window.run_on_main_thread(move || unsafe {
      let ns: &objc2_app_kit::NSWindow = &*(ns as *const objc2_app_kit::NSWindow);
      ns.setAlphaValue(if clear || AWAY.load(std::sync::atomic::Ordering::Relaxed) { 0.0 } else { 1.0 });
    });
  }
}

/// Whether the overlay's page has asked for it clear, and whether the user is on another Space
/// than the window's: the overlay is on every Space (so Mission Control leaves it out of the
/// window's frame), so what it showed, a lit bar or the mask, showed on the next Space too.
static OVERLAY_CLEAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static AWAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Moving to another Space (or the window covered, minimised or hidden): the overlay clears, and the window's page is told the pointer has left
/// the bars (it never hears it leave, the window going from under it). Coming back, the overlay
/// shows what its page asks for again. Looked at ten times a second.
fn watch_spaces(app: &tauri::AppHandle) {
  #[cfg(target_os = "macos")]
  {
    use std::sync::atomic::Ordering::Relaxed;
    let app = app.clone();
    std::thread::spawn(move || loop {
      std::thread::sleep(std::time::Duration::from_millis(100));
      let handle = app.clone();
      let _ = app.run_on_main_thread(move || {
        let (Some(main), Some(overlay)) = (handle.get_window("main"), handle.get_window("overlay")) else { return };
        let (Ok(main_ns), Ok(overlay_ns)) = (main.ns_window(), overlay.ns_window()) else { return };
        let (main_ns, overlay_ns) = unsafe { (&*(main_ns as *const objc2_app_kit::NSWindow), &*(overlay_ns as *const objc2_app_kit::NSWindow)) };
        // (Minimised or hidden counts as away too: the overlay isn't the window's then.)
        // macOS says the window can't be seen as soon as a swipe to another Space starts (it says
        // it's off the Space only once the swipe ends), or while other windows cover it all.
        let seen = main_ns.occlusionState().contains(objc2_app_kit::NSWindowOcclusionState::Visible);
        let away = !seen || !main_ns.isOnActiveSpace() || !main_ns.isVisible() || main_ns.isMiniaturized();
        // Mission Control open: nothing tells the app (no notification, the app still active and
        // its window still visible, recorded 2026-12-14), but the Dock shows windows of its own
        // over the whole screen for as long as it's open.
        let expose = mission_control(objc2::MainThreadMarker::new());
        // Another app brought forward (⌘Tab, a click): the window's page told (`app-active`), and
        // what it lit goes out at once, as the pointer never left it (the user's choice,
        // 2026-12-14); it lights nothing more until the app is in front again.
        // Mission Control counts the same (the user's choice, 2026-12-14: what's lit goes as it
        // opens, not when the pointer next moves), its overlay cleared at once too.
        static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        if let Some(mtm) = objc2::MainThreadMarker::new() {
          let active = objc2_app_kit::NSApplication::sharedApplication(mtm).isActive() && !expose;
          if ACTIVE.swap(active, Relaxed) != active {
            let _ = handle.emit_to("main", "app-active", json!({ "on": active }));
            if !active { let _ = handle.emit_to("main", "zone-hover", json!({ "on": false })); }
          }
        }
        let away = away || expose;
        if away == AWAY.swap(away, Relaxed) { return; }
        if away {
          // Faded out, as the page fades what it draws (the user's choice, 2026-12-14: it went at once).
          use objc2_app_kit::NSAnimationContext;
          NSAnimationContext::beginGrouping();
          NSAnimationContext::currentContext().setDuration(0.16);
          let animator: objc2::rc::Retained<objc2_app_kit::NSWindow> = unsafe { objc2::msg_send![overlay_ns, animator] };
          animator.setAlphaValue(0.0);
          NSAnimationContext::endGrouping();
        } else {
          overlay_ns.setAlphaValue(if OVERLAY_CLEAR.load(Relaxed) { 0.0 } else { 1.0 });
        }
        if away {
          let _ = handle.emit_to("main", "zone-hover", json!({ "on": false }));
          let _ = handle.emit_to("main", "dock-hover", json!({ "on": false }));
        }
      });
    });
  }
}

/// A site's icon, as a data: URL: the one its page declares (a <link rel="icon">), else its
/// /favicon.ico; None if neither downloads. Fetched off the main thread.
#[tauri::command]
async fn site_icon(url: String) -> Option<String> {
  tauri::async_runtime::spawn_blocking(move || {
    let page = Url::parse(&url).ok()?;
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(6)).build();
    let mut tries = Vec::new();
    if let Ok(html) = agent.get(page.as_str()).call().ok()?.into_string() {
      tries.extend(declared_icons(&html).into_iter().filter_map(|href| page.join(&href).ok()));
    }
    if let Ok(ico) = page.join("/favicon.ico") { tries.push(ico); }
    for icon in tries {
      if icon.scheme() == "data" { return Some(icon.to_string()); }
      let Ok(reply) = agent.get(icon.as_str()).call() else { continue };
      let kind = reply.content_type().to_string();
      let mut bytes = Vec::new();
      if std::io::Read::read_to_end(&mut std::io::Read::take(reply.into_reader(), 512 * 1024), &mut bytes).is_err() || bytes.is_empty() { continue; }
      if kind.starts_with("text/") { continue; }
      let kind = if kind.starts_with("image/") { kind } else { "image/x-icon".into() };
      use base64::Engine;
      return Some(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)));
    }
    None
  }).await.ok().flatten()
}

/// The icons a page declares, best first: <link rel="icon"> (and "shortcut icon"), then the
/// apple-touch-icon, read plainly from its HTML.
fn declared_icons(html: &str) -> Vec<String> {
  let lower = html.to_ascii_lowercase();
  let attr = |tag: &str, name: &str| -> Option<String> {
    let t = tag.to_ascii_lowercase();
    let at = t.find(&format!("{name}="))? + name.len() + 1;
    let rest = &tag[at..];
    let (quote, rest) = match rest.chars().next()? { q @ ('"' | '\'') => (Some(q), &rest[1..]), _ => (None, rest) };
    let end = match quote { Some(q) => rest.find(q)?, None => rest.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(rest.len()) };
    Some(rest[..end].replace("&amp;", "&"))
  };
  let (mut icons, mut touch) = (Vec::new(), Vec::new());
  let mut from = 0;
  while let Some(i) = lower[from..].find("<link") {
    let start = from + i;
    let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
    let tag = &html[start..end];
    from = end;
    let (Some(rel), Some(href)) = (attr(tag, "rel"), attr(tag, "href")) else { continue };
    let rel = rel.to_ascii_lowercase();
    if rel.split_whitespace().any(|r| r == "icon") { icons.push(href); } else if rel.contains("apple-touch-icon") { touch.push(href); }
  }
  icons.extend(touch);
  icons
}

/// Where the pointer is, in the window's points from its content's top left (whether or not the
/// window's page has been told of its moves: over the title bar's strip it often isn't).
#[tauri::command]
fn pointer_at(app: tauri::AppHandle) -> Option<(f64, f64, bool)> {
  let window = app.get_window("main")?;
  let ns = window.ns_window().ok()? as usize;
  let (tx, rx) = std::sync::mpsc::channel();
  let _ = window.run_on_main_thread(move || unsafe {
    let ns: &objc2_app_kit::NSWindow = &*(ns as *const objc2_app_kit::NSWindow);
    let at = ns.mouseLocationOutsideOfEventStream();
    let Some(content) = ns.contentView() else { return };
    let p = content.convertPoint_fromView(at, None);
    let y = if content.isFlipped() { p.y } else { content.bounds().size.height - p.y };
    // (And whether the main button is held: a let-go over the title bar's strip never reaches the page.)
    let pressed = objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0;
    let _ = tx.send((p.x, y, pressed));
  });
  rx.recv_timeout(std::time::Duration::from_millis(500)).ok()
}

/// Points from the main screen's top, as the bar counts, to AppKit's from its bottom.
fn main_screen_top() -> f64 {
  let Some(mtm) = objc2::MainThreadMarker::new() else { return 0.0 };
  objc2_app_kit::NSScreen::screens(mtm).firstObject().map(|s| s.frame().size.height).unwrap_or(0.0)
}
unsafe fn set_window_frame(ns: usize, x: f64, y: f64, w: f64, h: f64) {
  use objc2_foundation::{NSPoint, NSRect, NSSize};
  let ns: &objc2_app_kit::NSWindow = &*(ns as *const objc2_app_kit::NSWindow);
  ns.setFrame_display(NSRect::new(NSPoint::new(x, main_screen_top() - y - h), NSSize::new(w, h)), true);
}

/// For a double-click on the window's top bar, which the bar answers itself (macOS's own zoom held
/// the app up while it ran, so the cards caught up only once it ended): what the user's settings
/// say it does (Desktop & Dock's "Double-click a window's title bar to"), the window's frame and
/// its screen's visible frame, in points from the main screen's top left.
#[tauri::command]
fn window_zoom_info(app: tauri::AppHandle) -> Value {
  let Some(window) = app.get_window("main") else { return Value::Null };
  let Ok(ns) = window.ns_window() else { return Value::Null };
  let ns = ns as usize;
  let (tx, rx) = std::sync::mpsc::channel();
  let _ = window.run_on_main_thread(move || unsafe {
    use objc2_foundation::{NSRect, NSString, NSUserDefaults};
    let ns: &objc2_app_kit::NSWindow = &*(ns as *const objc2_app_kit::NSWindow);
    let top = main_screen_top();
    let flip = |r: NSRect| json!([r.origin.x, top - r.origin.y - r.size.height, r.size.width, r.size.height]);
    let visible = ns.screen().map(|s| s.visibleFrame()).unwrap_or(ns.frame());
    let action = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("AppleActionOnDoubleClick")).map(|s| s.to_string()).unwrap_or_else(|| "Maximize".into());
    let _ = tx.send(json!({ "frame": flip(ns.frame()), "visible": flip(visible), "action": action }));
  });
  rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap_or(Value::Null)
}

#[tauri::command]
fn window_minimize(app: tauri::AppHandle) {
  if let Some(window) = app.get_window("main") { let _ = window.minimize(); }
}

/// The window's own corner radius (macOS's, which differs between versions), for the cards in its
/// bottom corners to follow.
#[tauri::command]
fn window_radius(app: tauri::AppHandle) -> f64 {
  let Some(window) = app.get_window("main") else { return 16.0 };
  let Ok(ns) = window.ns_window() else { return 16.0 };
  let ns = ns as usize;
  let (tx, rx) = std::sync::mpsc::channel();
  let _ = window.run_on_main_thread(move || unsafe {
    let ns: &objc2_app_kit::NSWindow = &*(ns as *const objc2_app_kit::NSWindow);
    let sel = objc2::sel!(_cornerRadius);
    let radius: f64 = if objc2::msg_send![ns, respondsToSelector: sel] { objc2::msg_send![ns, _cornerRadius] } else { 16.0 };
    let _ = tx.send(radius);
  });
  rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap_or(16.0)
}

#[tauri::command]
fn view_close(app: tauri::AppHandle, label: String) {
  if let Some(view) = app.get_webview(&label) {
    let _ = view.with_webview(|page| holder::remove(page.inner()));
    let head = label.clone();
    let _ = app.run_on_main_thread(move || holder::forget_head(&head));
    let _ = view.close();
  }
}

#[tauri::command]
fn view_focus(app: tauri::AppHandle, label: String) {
  if let Some(view) = app.get_webview(&label) { let _ = view.set_focus(); }
}

/// A card's page's zoom (the card's menu): WebKit's page zoom, apart from the card's scale.
#[tauri::command]
fn view_zoom(app: tauri::AppHandle, label: String, zoom: f64) {
  let zoom = zoom.clamp(0.25, 5.0);
  if let Some(view) = app.get_webview(&label) { let _ = view.with_webview(move |page| holder::page_zoom(page.inner(), zoom)); }
}
/// Gives a window of the app's the keys (the card's menu, once it's shown).
#[tauri::command]
fn window_focus(app: tauri::AppHandle, label: String) {
  if let Some(window) = app.get_webview_window(&label) { let _ = window.set_focus(); }
}

/// A card's head's web view, made with view_open, known by its label for its card to take in.
#[tauri::command]
fn head_attach(app: tauri::AppHandle, label: String) {
  if let Some(view) = app.get_webview(&label) {
    let _ = view.with_webview(move |web| holder::know_head(label, web.inner()));
  }
}

/// Takes a card's page to an address typed in its address bar.
/// A card's page loading: its head's spinner shown, then hidden once its WKWebView isn't loading
/// (looked at every 150 ms, so a navigation stopped or cancelled hides it too). One watch a page.
fn watch_loading(app: &tauri::AppHandle, label: &str) {
  static WATCHING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
  {
    let mut w = WATCHING.lock().unwrap();
    if w.iter().any(|l| l == label) { return; }
    w.push(label.to_string());
  }
  let _ = app.emit_to("main", "view-loading", json!({ "label": label, "loading": true }));
  let (app, label) = (app.clone(), label.to_string());
  std::thread::spawn(move || {
    for _ in 0..400 {
      std::thread::sleep(std::time::Duration::from_millis(150));
      let Some(view) = app.get_webview(&label) else { break };
      let (tx, rx) = std::sync::mpsc::channel();
      let _ = view.with_webview(move |web| {
        #[cfg(target_os = "macos")]
        let loading: bool = unsafe { objc2::msg_send![web.inner() as *mut objc2::runtime::AnyObject, isLoading] };
        #[cfg(not(target_os = "macos"))]
        let loading = false;
        let _ = tx.send(loading);
      });
      if rx.recv_timeout(std::time::Duration::from_secs(2)) == Ok(true) { continue; }
      break;
    }
    WATCHING.lock().unwrap().retain(|l| l != &label);
    let _ = app.emit_to("main", "view-loading", json!({ "label": label, "loading": false }));
  });
}

/// Whether a page's WKWebView can go back, and forward.
fn history_of(web: *mut std::ffi::c_void) -> (bool, bool) {
  #[cfg(target_os = "macos")]
  unsafe {
    let web = web as *mut objc2::runtime::AnyObject;
    let back: bool = objc2::msg_send![web, canGoBack];
    let forward: bool = objc2::msg_send![web, canGoForward];
    return (back, forward);
  }
  #[allow(unreachable_code)]
  (false, false)
}

/// A card's page back (`step` -1) or forward (1) in its history.
#[tauri::command]
fn view_history(app: tauri::AppHandle, label: String, step: i32) -> Result<(), String> {
  let view = app.get_webview(&label).ok_or("no view")?;
  view.with_webview(move |web| {
    #[cfg(target_os = "macos")]
    unsafe {
      let web = web.inner() as *mut objc2::runtime::AnyObject;
      if step < 0 { let _: *mut objc2::runtime::AnyObject = objc2::msg_send![web, goBack]; } else { let _: *mut objc2::runtime::AnyObject = objc2::msg_send![web, goForward]; }
    }
  }).map_err(|e| e.to_string())
}

#[tauri::command]
fn view_go(app: tauri::AppHandle, label: String, url: String) -> Result<(), String> {
  let view = app.get_webview(&label).ok_or("no view")?;
  view.navigate(Url::parse(&url).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
  let _ = view.set_focus();
  Ok(())
}

/// Where the tabs and their pages' snapshots are kept on this Mac (a development build's apart, so
/// it never touches the installed copy's).
fn store_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
  let dir = app.path().app_data_dir().ok()?;
  Some(if cfg!(debug_assertions) { dir.join("Development") } else { dir })
}
/// A card's key, as a file's name: letters, digits and dashes only.
fn plain_key(key: &str) -> bool { !key.is_empty() && key.len() <= 64 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') }

/// The tabs, kept as the bar's page gives them (the user's choice, 2026-12-14: as Chrome keeps
/// them, but put on Home after a restart for the user to reopen, not reopened). Written whole and
/// swapped in, so a quit mid-write never leaves half a file.
#[tauri::command]
fn session_save(app: tauri::AppHandle, text: String) -> Result<(), String> {
  let dir = store_dir(&app).ok_or("no data folder")?;
  fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
  let part = dir.join("session.json.part");
  fs::write(&part, text).map_err(|e| e.to_string())?;
  fs::rename(&part, dir.join("session.json")).map_err(|e| e.to_string())
}
#[tauri::command]
fn session_load(app: tauri::AppHandle) -> Option<String> {
  fs::read_to_string(store_dir(&app)?.join("session.json")).ok()
}

/// A picture of a card's page as it shows (WKWebView's own snapshot, 360pt wide, as JPEG), kept as
/// snapshots/<key>.jpg for Home's overview of the tabs; `snapshot-taken` says it's there.
#[tauri::command]
fn snapshot_take(app: tauri::AppHandle, label: String, key: String) -> Result<(), String> {
  if !plain_key(&key) { return Err("bad key".into()); }
  let view = app.get_webview(&label).ok_or("no view")?;
  let dir = store_dir(&app).ok_or("no data folder")?.join("snapshots");
  fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
  let file = dir.join(format!("{key}.jpg"));
  view.with_webview(move |web| {
    #[cfg(target_os = "macos")]
    unsafe {
      use objc2::{msg_send, rc::Retained, runtime::{AnyClass, AnyObject}};
      use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
      use objc2_foundation::{NSDictionary, NSError, NSNumber, NSString};
      let web = web.inner() as *mut AnyObject;
      let Some(class) = AnyClass::get(c"WKSnapshotConfiguration") else { return };
      let config: Retained<AnyObject> = msg_send![class, new];
      let width = NSNumber::new_f64(360.0);
      let _: () = msg_send![&*config, setSnapshotWidth: &*width];
      let done = block2::RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
        let Some(image) = image.as_ref() else { return };
        let Some(tiff) = image.TIFFRepresentation() else { return };
        let Some(rep) = NSBitmapImageRep::imageRepWithData(&tiff) else { return };
        let quality = NSNumber::new_f64(0.7);
        let props = NSDictionary::<NSString, AnyObject>::from_slices(&[&*NSString::from_str("NSImageCompressionFactor")], &[&*quality as &AnyObject]);
        let Some(jpeg) = rep.representationUsingType_properties(NSBitmapImageFileType::JPEG, &props) else { return };
        if fs::write(&file, jpeg.to_vec()).is_ok() {
          if let Some(app) = holder::APP.get() { let _ = app.emit_to("main", "snapshot-taken", json!({ "key": key })); }
        }
      });
      let _: () = msg_send![web, takeSnapshotWithConfiguration: &*config, completionHandler: &*done];
    }
  }).map_err(|e| e.to_string())
}
/// A card's snapshot, as a data: URL (null if there's none).
#[tauri::command]
fn snapshot_read(app: tauri::AppHandle, key: String) -> Option<String> {
  use base64::Engine;
  if !plain_key(&key) { return None; }
  let bytes = fs::read(store_dir(&app)?.join("snapshots").join(format!("{key}.jpg"))).ok()?;
  Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}
/// Snapshots gone with their cards (a tab or card closed by the user); with `keep`, every one but those.
#[tauri::command]
fn snapshots_drop(app: tauri::AppHandle, keys: Option<Vec<String>>, keep: Option<Vec<String>>) {
  let Some(dir) = store_dir(&app).map(|d| d.join("snapshots")) else { return };
  if let Some(keys) = keys { for key in keys.iter().filter(|k| plain_key(k)) { let _ = fs::remove_file(dir.join(format!("{key}.jpg"))); } }
  if let (Some(keep), Ok(list)) = (keep, fs::read_dir(&dir)) {
    for entry in list.flatten() {
      let name = entry.file_name().to_string_lossy().into_owned();
      if !keep.iter().any(|k| name == format!("{k}.jpg")) { let _ = fs::remove_file(entry.path()); }
    }
  }
}

/// Asks before quitting (⌘Q, or ⌘W with nothing left to close), and quits if the user says so.
#[tauri::command]
fn ask_quit(app: tauri::AppHandle) {
  let handle = app.clone();
  let _ = app.run_on_main_thread(move || {
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
    use objc2_foundation::{MainThreadMarker, NSString};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&format!("Quit {NAME}?")));
    alert.setInformativeText(&NSString::from_str("Your tabs and cards will be closed."));
    alert.addButtonWithTitle(&NSString::from_str("Quit"));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    if alert.runModal() == NSAlertFirstButtonReturn { handle.exit(0); }
  });
}

/// The app's name as people see it: a development build is "openp41ge development" (the user's
/// choice, 2026-12-14), in its menu bar, window, Dock and Mission Control, so it's told apart from
/// the installed copy.
const NAME: &str = if cfg!(debug_assertions) { "openp41ge development" } else { "openp41ge" };

/// A message in a box of its own, with OK.
fn tell(app: &tauri::AppHandle, title: String, text: String) {
  let _ = app.run_on_main_thread(move || {
    use objc2_app_kit::NSAlert;
    use objc2_foundation::{MainThreadMarker, NSString};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(&title));
    alert.setInformativeText(&NSString::from_str(&text));
    alert.runModal();
  });
}

// --- Updates -------------------------------------------------------------------------------
// Tauri's updater, against the repository's GitHub releases, on one of three tracks (the user's
// choice, 2026-12-14): Stable, Beta (versions 0.35.0-beta.1…) and Dev (0.35.0-dev.1…). Each track's
// manifest (stable.json, beta.json, dev.json, written by the Release workflow onto the release
// tagged `updates`) names its newest version and each Mac's signed archive of the app; a Dev
// release reaches only Dev, a Beta one Beta and Dev, a Stable one all three, whichever's newest. An
// installed copy looks at launch and every 4 hours (and from Check for Updates…), downloads a newer
// version and puts it in place of itself, then the window offers Restart to Update; quit instead,
// the new version opens next time. The track is chosen in Settings (a card, not built yet:
// `update_track`, `set_update_track`, `update_go_back`), kept in the app's config folder; until one
// is chosen, a copy is on its own version's track (a Dev release's on Dev). Moving
// to a track whose version is older than this one's, the user is offered it; refused, they stay
// on this one until that track passes it, and can go back later. Only a released copy updates (a
// development build has no app to replace).

const TRACKS: [&str; 3] = ["stable", "beta", "dev"];

fn track_file(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
  app.path().app_config_dir().ok().map(|d| d.join("update-track"))
}
/// The track chosen, else this copy's own (the user's choice, 2026-12-14: a copy installed from a
/// Dev release is on Dev, and so on).
fn update_track_of(app: &tauri::AppHandle) -> String {
  let own = match app.package_info().version.pre.as_str().split('.').next() {
    Some("dev") => "dev",
    Some("beta") => "beta",
    _ => "stable",
  };
  track_file(app).and_then(|f| fs::read_to_string(f).ok()).map(|t| t.trim().to_string()).filter(|t| TRACKS.contains(&t.as_str())).unwrap_or_else(|| own.into())
}

/// How versions compare across tracks: by their number, then Dev before Beta before Stable for the
/// same number, then by the release's own number (0.35.0-dev.3 < 0.35.0-beta.1 < 0.35.0). (Semver
/// alone puts "dev" after "beta".)
fn rank(v: &semver::Version) -> (u64, u64, u64, u8, u64) {
  let pre = v.pre.as_str();
  let (kind, n) = match pre.split_once('.') {
    _ if pre.is_empty() => (3, 0),
    Some(("beta", n)) => (2, n.parse().unwrap_or(0)),
    Some(("dev", n)) => (1, n.parse().unwrap_or(0)),
    _ => (0, 0),
  };
  (v.major, v.minor, v.patch, kind, n)
}

/// The updater for a track: its manifest, and which of its versions it takes: a newer one, or with
/// `back`, any other (going back to an older one, as the user asked).
fn updater_for(app: &tauri::AppHandle, track: &str, back: bool) -> Result<tauri_plugin_updater::Updater, tauri_plugin_updater::Error> {
  use tauri_plugin_updater::UpdaterExt;
  let url = format!("https://github.com/openp41ge/apps/releases/download/updates/{track}.json");
  app.updater_builder()
    .endpoints(vec![Url::parse(&url).expect("the manifest's address")])?
    .version_comparator(move |current, update| if back { update.version != current } else { rank(&update.version) > rank(&current) })
    .build()
}

/// The version downloaded and in place, waiting for a restart.
static UPDATE_READY: Mutex<Option<String>> = Mutex::new(None);

/// Looks for a newer version on the track and installs it (`back`: the track's version, older or
/// not); `asked` (Check for Updates…, Settings) says how it went. Gives the version installed.
async fn update_once(app: &tauri::AppHandle, asked: bool, back: bool) -> Option<String> {
  if !back {
    if let Some(version) = UPDATE_READY.lock().unwrap().clone() {
      let _ = app.emit_to("main", "update-ready", json!({ "version": version }));
      return Some(version);
    }
  }
  let track = update_track_of(app);
  let found = match updater_for(app, &track, back) {
    Ok(updater) => updater.check().await,
    Err(e) => Err(e),
  };
  match found {
    Ok(Some(update)) => {
      let version = update.version.clone();
      match update.download_and_install(|_, _| {}, || {}).await {
        Ok(()) => {
          eprintln!("update {version} ({track}) installed");
          *UPDATE_READY.lock().unwrap() = Some(version.clone());
          let _ = app.emit_to("main", "update-ready", json!({ "version": version }));
          Some(version)
        }
        Err(e) => {
          eprintln!("update {version} not installed: {e}");
          if asked { tell(app, "The update couldn't be installed".into(), format!("openp41ge {version} is out, but installing it failed: {e}")); }
          None
        }
      }
    }
    Ok(None) => {
      if asked { tell(app, "openp41ge is up to date".into(), format!("You have the latest {track} version, {}.", app.package_info().version)); }
      None
    }
    Err(e) => {
      eprintln!("update check failed: {e}");
      if asked { tell(app, "Couldn't check for updates".into(), e.to_string()); }
      None
    }
  }
}

/// The track, this copy's version and the track's newest (for Settings).
#[tauri::command]
async fn update_track(app: tauri::AppHandle) -> Value {
  let track = update_track_of(&app);
  let newest = match updater_for(&app, &track, true) {
    Ok(updater) => updater.check().await.ok().flatten().map(|u| u.version),
    Err(_) => None,
  };
  json!({ "track": track, "version": app.package_info().version.to_string(), "newest": newest.unwrap_or_else(|| app.package_info().version.to_string()) })
}

/// Moves to a track. A newer version there is installed as any update is; an older one isn't, and
/// is given back (`older`) for Settings to offer (`update_go_back`).
#[tauri::command]
async fn set_update_track(app: tauri::AppHandle, track: String) -> Result<Value, String> {
  if !TRACKS.contains(&track.as_str()) { return Err(format!("no track {track}")); }
  let file = track_file(&app).ok_or("no config folder")?;
  if let Some(dir) = file.parent() { fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
  fs::write(&file, &track).map_err(|e| e.to_string())?;
  let current = app.package_info().version.clone();
  let there = match updater_for(&app, &track, true) {
    Ok(updater) => updater.check().await.map_err(|e| e.to_string())?.map(|u| u.version),
    Err(e) => return Err(e.to_string()),
  };
  let Some(there) = there else { return Ok(json!({ "track": track })) };
  let older = semver::Version::parse(&there).map(|v| rank(&v) < rank(&current)).unwrap_or(false);
  if older { return Ok(json!({ "track": track, "older": there })); }
  if cfg!(debug_assertions) { return Ok(json!({ "track": track, "newer": there })); }
  Ok(json!({ "track": track, "installed": update_once(&app, false, false).await }))
}

/// Goes back to the track's version, older than this one (the user agreed, or asked later).
#[tauri::command]
async fn update_go_back(app: tauri::AppHandle) -> Result<Option<String>, String> {
  if cfg!(debug_assertions) { return Err("a development build doesn't update itself".into()); }
  Ok(update_once(&app, true, true).await)
}

/// Check for Updates… (the app menu).
fn check_for_updates(app: &tauri::AppHandle) {
  if cfg!(debug_assertions) {
    return tell(app, "Updates come to an installed copy".into(), "This is a development build, which doesn't update itself.".into());
  }
  let app = app.clone();
  std::thread::spawn(move || { tauri::async_runtime::block_on(update_once(&app, true, false)); });
}

/// An installed copy looks for updates a little after it opens, then every 4 hours.
fn watch_updates(app: &tauri::AppHandle) {
  if cfg!(debug_assertions) { return; }
  let app = app.clone();
  std::thread::spawn(move || loop {
    std::thread::sleep(std::time::Duration::from_secs(10));
    tauri::async_runtime::block_on(update_once(&app, false, false));
    std::thread::sleep(std::time::Duration::from_secs(4 * 60 * 60 - 10));
  });
}

/// Restart to Update (the window's button): the new version, already in place, opened.
// Links to open, each in a new tab with a web card of it (the user's rule, 2026-12-14: a link
// from outside never goes into a tab already open). From other apps (macOS hands openp41ge http
// and https links: Info.plist), and from the Home tab's search. Those arriving before the bar's
// page listens (a link that launched the app) wait here until it asks (`links_ready`).
static LINKS: Mutex<(bool, Vec<String>)> = Mutex::new((false, Vec::new()));

fn open_links(app: &tauri::AppHandle, urls: Vec<String>) {
  let urls: Vec<String> = urls.into_iter().filter(|u| u.starts_with("http://") || u.starts_with("https://")).collect();
  if urls.is_empty() { return; }
  if let Some(main) = app.get_window("main") {
    let _ = main.unminimize();
    let _ = main.set_focus();
  }
  let mut links = LINKS.lock().unwrap();
  if !links.0 { links.1.extend(urls); return; }
  drop(links);
  for url in urls { let _ = app.emit_to("main", "open-link", json!({ "url": url })); }
}

/// The bar's page, listening: the links that came before it.
#[tauri::command]
fn links_ready() -> Vec<String> {
  let mut links = LINKS.lock().unwrap();
  links.0 = true;
  std::mem::take(&mut links.1)
}

/// The Home tab's search or a favourite chosen there: a new tab with it.
#[tauri::command]
fn open_link(app: tauri::AppHandle, url: String) { open_links(&app, vec![url]); }

#[tauri::command]
fn update_restart(app: tauri::AppHandle) {
  app.restart();
}

/// The app's menu: its own Close Card (⌘W), which the bar's page does (a card, then its tab, then
/// asking to quit), and Quit (⌘Q), which asks first; the standard Edit items, for typing in pages.
fn make_menu(app: &tauri::App) -> tauri::Result<()> {
  use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
  let close = MenuItem::with_id(app, "close-card", "Close Card", true, Some("CmdOrCtrl+W"))?;
  let quit = MenuItem::with_id(app, "quit", format!("Quit {NAME}"), true, Some("CmdOrCtrl+Q"))?;
  let updates = MenuItem::with_id(app, "check-updates", "Check for Updates…", true, None::<&str>)?;
  let sep = || PredefinedMenuItem::separator(app);
  let about = tauri::menu::AboutMetadata { name: Some(NAME.into()), ..Default::default() };
  let app_menu = Submenu::with_items(app, NAME, true, &[
    &PredefinedMenuItem::about(app, Some(&format!("About {NAME}")), Some(about))?, &updates, &sep()?,
    &PredefinedMenuItem::hide(app, Some(&format!("Hide {NAME}")))?, &PredefinedMenuItem::hide_others(app, None)?, &PredefinedMenuItem::show_all(app, None)?, &sep()?,
    &quit,
  ])?;
  let file = Submenu::with_items(app, "File", true, &[&close])?;
  let edit = Submenu::with_items(app, "Edit", true, &[
    &PredefinedMenuItem::undo(app, None)?, &PredefinedMenuItem::redo(app, None)?, &sep()?,
    &PredefinedMenuItem::cut(app, None)?, &PredefinedMenuItem::copy(app, None)?, &PredefinedMenuItem::paste(app, None)?, &PredefinedMenuItem::select_all(app, None)?,
  ])?;
  let window = Submenu::with_items(app, "Window", true, &[&PredefinedMenuItem::minimize(app, None)?])?;
  app.set_menu(Menu::with_items(app, &[&app_menu, &file, &edit, &window])?)?;
  app.on_menu_event(|app, event| match event.id().as_ref() {
    "close-card" => { let _ = app.emit_to("main", "close-card", ()); }
    "quit" => ask_quit(app.clone()),
    "check-updates" => check_for_updates(app),
    _ => {}
  });
  Ok(())
}

fn main() {
  tauri::Builder::default()
    .plugin(tauri_plugin_updater::Builder::new().build())
    .invoke_handler(tauri::generate_handler![links_ready, open_link, update_restart, update_track, set_update_track, update_go_back, ask_quit, doc_keep, doc_bytes, doc_forget, log, demo, handles_place, view_open, views_place, view_close, view_focus, view_go, view_history, head_attach, window_radius, window_zoom_info, window_minimize, site_icon, pointer_at, session_save, session_load, snapshot_take, snapshot_read, snapshots_drop, view_zoom, window_focus])
    // openp41ge has one window: closing it (its close button) quits, rather than leaving it running
    // unseen. (⌘W closes a card: see make_menu.)
    .on_window_event(|window, event| {
      if window.label() == "main" && matches!(event, tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed) { window.app_handle().exit(0); }
    })
    .setup(|app| {
      let main = app.get_webview_window("main").expect("the main window, before it holds other views");
      let _ = holder::APP.set(app.handle().clone());
      let _ = main.set_title(NAME);
      #[cfg(target_os = "macos")]
      if cfg!(debug_assertions) {
        // The menu bar's bold name and the Dock's are the process's (an unbundled build has no
        // bundle to name it).
        objc2_foundation::NSProcessInfo::processInfo().setProcessName(&objc2_foundation::NSString::from_str(NAME));
      }
      make_menu(app)?;
      watch_updates(app.handle());
      watch_spaces(app.handle());
      // The focus zone's half bars, at the top and bottom of each of its edges, over the cards (its
      // whole bars, in the middle, are the bar's page's, under them).
      // And whole bars of their own (`middle`), only while the sides are closed: the edge is then
      // the window's, and a bar half off it can't be the page's.
      for (side, end) in [("left", "top"), ("left", "bottom"), ("right", "top"), ("right", "bottom"), ("left", "middle"), ("right", "middle")] {
        tauri::WebviewWindowBuilder::new(app, format!("handle-{side}-{end}"), WebviewUrl::App(format!("handle.html?side={side}&end={end}").into()))
          .parent(&main)?
          .decorations(false)
          .transparent(true)
          .shadow(false)
          .resizable(false)
          .skip_taskbar(true)
          .focused(false)
          .focusable(false)
          .accept_first_mouse(true)
          .visible(false)
          .inner_size(16.0, 30.0)
          .build()?;
        let bar = app.get_webview_window(&format!("handle-{side}-{end}")).expect("the bar just made");
        if let Ok(ns_window) = bar.ns_window() { hover::watch(app.handle(), ns_window); }
        transient(&bar);
      }
      if let Ok(ns) = main.ns_window() { holder::route_moves(ns); }
      // The dock: a small floating bar at the window's bottom, centred (dock.html), over the cards.
      tauri::WebviewWindowBuilder::new(app, "dock", WebviewUrl::App("dock.html".into()))
        .parent(&main)?
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .accept_first_mouse(true)
        .visible(false)
        .inner_size(200.0, 64.0)
        .build()?;
      let dock = app.get_webview_window("dock").expect("the dock just made");
      // A card's menu (menu.html, the user's choice, 2026-12-14: as Chrome's ⋯ menu, a page of
      // our own, so it can hold controls of any kind): a window of its own over the cards, shown
      // under a card's ⋯ button, taking the keys while it's open (it closes as it loses them).
      tauri::WebviewWindowBuilder::new(app, "menu", WebviewUrl::App("menu.html".into()))
        .parent(&main)?
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .accept_first_mouse(true)
        .visible(false)
        .inner_size(260.0, 160.0)
        .build()?;
      if let Some(menu) = app.get_webview_window("menu") { transient(&menu); }
      if let Ok(ns_window) = dock.ns_window() { hover::watch_dock(app.handle(), ns_window); }
      // Where a card dragged to the board's top would go, drawn over the pages, which cover this page.
      // Not attached to the main window, as the bars are: Mission Control frames a window with the
      // windows attached to it, and this one reaches 40pt past it while it draws (the user found the
      // frame too big, 2026-12-14). Floating instead, over every window (it draws only while the
      // user works in the main one, and nothing at rest), on every Space and over a full screen,
      // and hidden in Mission Control (`transient`); placed on the main window by the bar's page
      // each time it draws.
      let overlay = tauri::WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay.html".into()))
        .parent(&main)?
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .inner_size(100.0, 100.0)
        .build()?;
      let _ = overlay.set_ignore_cursor_events(true);
      own_space(&overlay);
      clear(&overlay, true);
      let _ = overlay.show();
      let _ = main.set_focus();
      // OPENP41GE_EVAL=<file>: each time the file appears, "<label>\t<script>" is run in that view and
      // its result logged (this terminal can't see the window), then the file is removed. Only in
      // a development build: a released copy runs no script it's handed.
      if let Some(file) = std::env::var("OPENP41GE_EVAL").ok().filter(|_| cfg!(debug_assertions)) {
        let handle = app.handle().clone();
        std::thread::spawn(move || loop {
          std::thread::sleep(std::time::Duration::from_millis(300));
          let Ok(text) = fs::read_to_string(&file) else { continue };
          let _ = fs::remove_file(&file);
          let Some((label, js)) = text.split_once('\t') else { continue };
          let name = label.to_string();
          if let Some(zoom) = js.strip_prefix("zoom ").and_then(|z| z.trim().parse::<f64>().ok()) {
            if let Some(view) = handle.get_webview(label) { let _ = view.with_webview(move |page| holder::page_zoom(page.inner(), zoom)); }
            eprintln!("zoom {name} {zoom}");
            continue;
          }
          if let Some(rest) = js.strip_prefix("hit ") {
            let n: Vec<f64> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            if let (Some(w), [x, y]) = (handle.get_window("main"), n.as_slice()) {
              let (x, y) = (*x, *y);
              if let Ok(ns) = w.ns_window() {
                let ns = ns as usize;
                let _ = handle.run_on_main_thread(move || eprintln!("hit {x} {y}: {}", holder::hit_at(ns as *mut std::ffi::c_void, x, y)));
              }
            }
            continue;
          }
          if js == "frames" {
            if let Some(w) = handle.get_window("main") {
              if let Ok(ns) = w.ns_window() {
                let ns = ns as usize;
                let _ = handle.run_on_main_thread(move || holder::print_frames(ns as *mut std::ffi::c_void));
              }
            }
            continue;
          }
                    if js == "where" {
            for name in ["main", "handle-left-top", "handle-left-bottom", "handle-right-top", "handle-right-bottom", "handle-left-middle", "handle-right-middle"] {
              if let Some(w) = handle.get_window(name) {
                let scale = w.scale_factor().unwrap_or(1.0);
                let p = w.inner_position().map(|p| p.to_logical::<f64>(scale)).ok();
                let z = w.inner_size().map(|z| z.to_logical::<f64>(scale)).ok();
                eprintln!("where {name}: {:?} {:?} visible {:?}", p.map(|p| (p.x, p.y)), z.map(|z| (z.width, z.height)), w.is_visible().ok());
              }
            }
            continue;
          }
          if js == "devtools" {
            #[cfg(debug_assertions)]
            if let Some(view) = handle.get_webview(label) { view.open_devtools(); eprintln!("devtools {name}"); }
            continue;
          }
          match handle.get_webview(label) {
            Some(view) => { let _ = view.eval_with_callback(js.to_string(), move |out| eprintln!("eval {name}: {out}")); }
            None => eprintln!("eval {name}: no such view"),
          }
        });
      }
      Ok(())
    })
    .build(tauri::generate_context!())
    .expect("openp41ge failed to start")
    .run(|app, event| {
      // A development build's Dock icon: the icon with black and yellow tape across it and a
      // traffic cone in the middle (the user's choice, 2026-12-14; icons/icon-dev.png, written by
      // scripts/make-family-icons.mjs), so it's told apart from the installed copy at a glance. Set
      // once it's Ready: Tauri puts the app's own icon in the Dock then, in development.
      #[cfg(all(target_os = "macos", debug_assertions))]
      if let (tauri::RunEvent::Ready, Some(mtm)) = (&event, objc2::MainThreadMarker::new()) {
        let data = objc2_foundation::NSData::with_bytes(include_bytes!("../icons/icon-dev.png"));
        if let Some(image) = objc2_app_kit::NSImage::initWithData(<objc2_app_kit::NSImage as objc2::AnyThread>::alloc(), &data) {
          unsafe { objc2_app_kit::NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
        }
      }
      // An http or https link opened from another app (openp41ge the default browser, or chosen to
      // open it): a new tab with it.
      #[cfg(any(target_os = "macos", target_os = "ios"))]
      if let tauri::RunEvent::Opened { urls } = event {
        open_links(app, urls.into_iter().map(|u| u.to_string()).collect());
      }
    });
}

#[cfg(test)]
mod tests {
  use super::rank;
  fn v(s: &str) -> semver::Version { semver::Version::parse(s).unwrap() }
  #[test]
  fn tracks_rank_dev_then_beta_then_stable() {
    let order = ["0.34.0", "0.35.0-dev.1", "0.35.0-dev.3", "0.35.0-beta.1", "0.35.0-beta.2", "0.35.0", "0.35.1-dev.1", "0.36.0"];
    for pair in order.windows(2) { assert!(rank(&v(pair[0])) < rank(&v(pair[1])), "{} < {}", pair[0], pair[1]); }
    assert!(rank(&v("0.35.0-dev.10")) > rank(&v("0.35.0-dev.9")));
  }
}
