// openp41ge, on Tauri: one window, its bar a page of our own (bar.html) under every other
// view, and each tab a web view of its own laid over it where its column is. A tab is a column's
// Home (home.html, ours), a web page, or a PDF (pdf.html, ours).
mod agent;
mod code;
mod connect;
mod extension;
mod maker;
mod storefront;
mod flow;
mod library;
mod place;
mod manager;
mod reading;
mod render;
mod repo;
mod tidy;
mod space;
mod suggest;
mod table;
mod tabs;
mod threads;
mod topic;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, sync::Mutex};
use tauri::{
  Emitter, LogicalPosition, LogicalSize, Manager, Url, WebviewBuilder, WebviewUrl,
};

/// Documents the user has given the window, as PDFs: each kept in the app's data as docs/<id>.pdf
/// until the user deletes it (library.rs), beside what's known of it (docs/<id>.json: its
/// name, its kind, and what didn't come out as it is when it was converted). A card's page asks for
/// its document by that id, never by a path, so our pages can read only what the user gave them.
/// (Since 2026-12-29, the shared ones in resources/docs/, and a tab's own, its diagrams and code cards,
/// in its own: place.rs.)
fn docs_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> { Ok(place::resources(app)?.join("docs")) }
fn doc_file(app: &tauri::AppHandle, id: &str, ext: &str) -> Result<std::path::PathBuf, String> {
  if !plain_key(id) { return Err("bad id".into()); }
  Ok(place::docs_of(app, id)?.join(format!("{id}.{ext}")))
}

/// The files that can be a document: kept as PDFs, converted if they aren't one, but for Markdown,
/// which is kept as it is, for a Markdown card (the user's choice, 2026-12-19); and older
/// Office files, which can't, so the card can say why.
const DOC_TYPES: &[&str] = &["pdf", "docx", "xlsx", "pptx", "md", "markdown", "txt", "png", "jpg", "jpeg", "doc", "xls", "ppt"];

/// Keeps a file the user gave as a PDF, converted if it isn't one: { doc (its id), name, kind,
/// notes (what didn't come out as it is) }, or why it can't be, a sentence for the user.
fn keep_doc(app: &tauri::AppHandle, bytes: Vec<u8>, name: &str) -> Result<Value, String> {
  let title = std::path::Path::new(name).file_stem().map_or(name.into(), |s| s.to_string_lossy()).into_owned();
  if std::path::Path::new(name).extension().is_some_and(|e| ["md", "markdown"].iter().any(|m| e.eq_ignore_ascii_case(m))) {
    let text = library::note_text(&bytes)?;
    if let Some(info) = library::same(app, &title, "md", text.as_bytes()).and_then(|id| doc_info(app.clone(), id)) { return Ok(info); }
    let (id, info) = write_doc(app, &title, "note", json!([]), "md", text.as_bytes())?;
    library::add(app, &id);
    return Ok(info);
  }
  // On a thread of its own, so a damaged file that stops the converter stops nothing else, and one
  // nested deeply has the room it needs.
  let (file, locale) = (name.to_string(), locale());
  let converted = std::thread::Builder::new().stack_size(64 << 20).spawn(move || openp41ge_convert::convert(&bytes, &file, &locale))
    .map_err(|e| e.to_string())?.join().unwrap_or_else(|_| Err("This file is damaged, or holds something that can’t be converted yet.".into()))?;
  if let Some(info) = library::same(app, &title, "pdf", &converted.pdf).and_then(|id| doc_info(app.clone(), id)) { return Ok(info); }
  let (id, info) = write_doc(app, &title, &format!("{:?}", converted.kind).to_lowercase(), json!(converted.report), "pdf", &converted.pdf)?;
  library::add(app, &id);
  Ok(info)
}
/// A PDF's files in docs/, or Markdown's (`ext`), under an id of its own: the id, and what's known of it.
fn write_doc(app: &tauri::AppHandle, title: &str, kind: &str, notes: Value, ext: &str, bytes: &[u8]) -> Result<(String, Value), String> { write_doc_in(app, title, kind, notes, ext, bytes, None) }
/// The same, a tab's own if it names one (a diagram or code card made there).
fn write_doc_in(app: &tauri::AppHandle, title: &str, kind: &str, notes: Value, ext: &str, bytes: &[u8], tab: Option<&str>) -> Result<(String, Value), String> {
  let id = space::new_id("d");
  if let Some(tab) = tab { place::own_doc(app, &id, tab); }
  let added = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
  let info = json!({ "doc": id, "name": title, "kind": kind, "notes": notes, "added": added });
  fs::create_dir_all(place::docs_of(app, &id)?).map_err(|e| e.to_string())?;
  fs::write(doc_file(app, &id, ext)?, bytes).map_err(|e| e.to_string())?;
  fs::write(doc_file(app, &id, "json")?, info.to_string()).map_err(|e| e.to_string())?;
  Ok((id, info))
}

/// The user's locale, as macOS says it ("en_GB"): for paper sizes, and Excel's currencies and dates.
fn locale() -> String {
  #[cfg(target_os = "macos")]
  return objc2_foundation::NSLocale::currentLocale().localeIdentifier().to_string();
  #[cfg(not(target_os = "macos"))]
  "en_US".into()
}

#[cfg(all(target_os = "macos", debug_assertions))]
unsafe fn on_screen(ns: usize, to: &str) -> bool {
  use objc2::{msg_send, rc::Retained, AnyThread};
  use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWindow};
  use objc2_core_foundation::{CGPoint, CGRect, CGSize};
  use objc2_core_graphics::CGImage;
  extern "C" { fn CGWindowListCreateImage(area: CGRect, which: u32, window: u32, how: u32) -> *mut CGImage; }
  let nowhere = CGRect { origin: CGPoint { x: f64::INFINITY, y: f64::INFINITY }, size: CGSize { width: 0.0, height: 0.0 } };
  let image = CGWindowListCreateImage(nowhere, 1 << 3, (*(ns as *const NSWindow)).windowNumber() as u32, 1); // (that window alone, without its shadow)
  if image.is_null() { return false; }
  let rep: Retained<NSBitmapImageRep> = msg_send![NSBitmapImageRep::alloc(), initWithCGImage: image];
  rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()).is_some_and(|png| fs::write(to, png.to_vec()).is_ok())
}

/// For checking: one step of a trackpad's scroll given to a page (`phase`: 1 begun, 2 moving, 4 ended).
#[cfg(all(target_os = "macos", debug_assertions))]
unsafe fn scrolled(page: usize, x: f64, y: f64, dy: f64, phase: i64) {
  use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
  use objc2_foundation::{NSPoint, NSRect};
  #[link(name = "CoreGraphics", kind = "framework")]
  extern "C" {
    fn CGEventCreateScrollWheelEvent2(source: *const AnyObject, units: u32, count: u32, w1: i32, w2: i32, w3: i32) -> *mut AnyObject;
    fn CGEventSetIntegerValueField(event: *mut AnyObject, field: u32, value: i64);
    fn CGEventSetLocation(event: *mut AnyObject, at: NSPoint);
    fn CFRelease(it: *const AnyObject);
  }
  let view = page as *mut AnyObject;
  let (bounds, flipped): (NSRect, bool) = (msg_send![view, bounds], msg_send![view, isFlipped]);
  let at = NSPoint::new(x, if flipped { y } else { bounds.size.height - y });
  let at: NSPoint = msg_send![view, convertPoint: at, toView: std::ptr::null::<AnyObject>()];
  // (An event of no window says where it is on the screen, from the bottom of the first: so it's put
  // where that reads as the place in ours.)
  let screens: Retained<AnyObject> = msg_send![class!(NSScreen), screens];
  let first: Retained<AnyObject> = msg_send![&screens, firstObject];
  let screen: NSRect = msg_send![&first, frame];
  let event = CGEventCreateScrollWheelEvent2(std::ptr::null(), 0, 1, dy as i32, 0, 0);
  CGEventSetIntegerValueField(event, 88, 1); // continuous
  CGEventSetIntegerValueField(event, 99, phase);
  CGEventSetLocation(event, NSPoint::new(at.x, screen.size.height - at.y));
  let ns: Retained<AnyObject> = msg_send![class!(NSEvent), eventWithCGEvent: event as *mut std::ffi::c_void];
  let _: () = msg_send![view, scrollWheel: &*ns];
  CFRelease(event);
}

/// A kept document's bytes, as an ArrayBuffer in the page.
#[tauri::command(async)]
fn doc_bytes(app: tauri::AppHandle, id: String) -> Result<tauri::ipc::Response, String> {
  fs::read(doc_file(&app, &id, "pdf")?).map(tauri::ipc::Response::new).map_err(|_| "it’s no longer kept on this Mac".into())
}
/// What's known of a kept document (`keep_doc`'s answer).
#[tauri::command]
fn doc_info(app: tauri::AppHandle, id: String) -> Option<Value> {
  serde_json::from_str(&fs::read_to_string(doc_file(&app, &id, "json").ok()?).ok()?).ok()
}

/// The web address some text is, as words highlighted in a page are ("example.com", "(www.a.org/b)."),
/// or None. Not an email address, nor a file's name ("letter.docx", which reads like a domain).
fn address_in(text: &str) -> Option<String> {
  const FILES: &[&str] = &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "json", "xml", "png", "jpg", "jpeg", "gif", "svg", "js", "ts", "css", "html", "htm", "py", "rs", "sh", "zip", "dmg", "exe", "mp3", "mp4", "mov"];
  let text = text.trim().trim_start_matches(['(', '[', '<', '{', '"', '\'', '“', '‘']).trim_end_matches([')', ']', '>', '}', '"', '\'', '”', '’', '.', ',', ';', ':', '!', '?']);
  // One broken over lines, as a long one is in a document: joined where a break comes at its
  // punctuation (elsewhere, what follows is other words).
  let mut one = String::new();
  for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
    let joins = |c: Option<char>| c.is_some_and(|c| "/-?&=._%#".contains(c));
    if !one.is_empty() && !joins(one.chars().last()) && !joins(line.chars().next()) { return None; }
    one.push_str(line);
  }
  if one.is_empty() || one.len() > 2048 || one.chars().any(|c| c.is_whitespace() || c.is_control()) { return None; }
  let lower = one.to_ascii_lowercase();
  if lower.starts_with("http://") || lower.starts_with("https://") { return Url::parse(&one).ok().filter(|u| u.has_host()).map(|u| u.to_string()); }
  let host = one.split(['/', '?', '#']).next()?;
  let name = host.split_once(':').map_or(Some(host), |(name, port)| port.parse::<u16>().ok().map(|_| name))?;
  let parts: Vec<&str> = name.split('.').collect();
  let last = parts.last()?.to_lowercase();
  let plain = parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && p.len() <= 63 && p.chars().all(|c| c.is_alphanumeric() || c == '-'));
  let ends = last.starts_with("xn--") || last.chars().count() >= 2 && last.chars().all(char::is_alphabetic);
  if !plain || !ends || (host == one && parts[0] != "www" && FILES.contains(&last.as_str())) { return None; }
  Url::parse(&format!("https://{one}")).ok().map(|u| u.to_string())
}
/// An address as a menu or a card says it: short, without its scheme.
fn address_shown(url: &str) -> String {
  let plain = url.split_once("://").map_or(url, |(_, rest)| rest).trim_end_matches('/');
  let plain = plain.strip_prefix("www.").unwrap_or(plain);
  if plain.chars().count() > 40 { format!("{}…", plain.chars().take(39).collect::<String>()) } else { plain.into() }
}

/// The web cards on the board showing, told by the bar's page as they change: what a highlighted
/// address can be opened in. [{ view, head, title }]
#[derive(Clone, serde::Deserialize)]
struct WebCard { view: String, head: String, title: String }
static WEB_CARDS: Mutex<Vec<WebCard>> = Mutex::new(Vec::new());
#[tauri::command]
fn web_cards(cards: Vec<WebCard>) { *WEB_CARDS.lock().unwrap() = cards; }

/// Where a web card's page is, and whether it can go back or forward (its head's address and
/// buttons), told as WebKit says each changes: many sites move on with no page loaded (YouTube,
/// GitHub), which a load finishing never told of.
#[cfg(target_os = "macos")]
mod history {
  use super::*;
  use objc2::{define_class, msg_send, rc::Retained, runtime::AnyObject, AllocAnyThread};
  use objc2_foundation::NSString;
  use std::{cell::RefCell, collections::HashMap, sync::OnceLock};

  const KEYS: [&str; 3] = ["URL", "canGoBack", "canGoForward"];
  thread_local! {
    // Each page watched: its label, and what was last told of it.
    static PAGES: RefCell<HashMap<usize, (String, Value)>> = RefCell::new(HashMap::new());
  }
  define_class!(
    #[unsafe(super(objc2::runtime::NSObject))]
    #[name = "Openp41geHistory"]
    struct Watcher;
    impl Watcher {
      #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
      fn changed(&self, _key: *mut AnyObject, page: *mut AnyObject, _change: *mut AnyObject, _context: *mut std::ffi::c_void) {
        if page.is_null() { return; }
        let url: Option<String> = unsafe {
          let url: Option<Retained<AnyObject>> = msg_send![page, URL];
          url.and_then(|u| { let text: Option<Retained<NSString>> = msg_send![&u, absoluteString]; text }).map(|t| t.to_string())
        };
        let Some(url) = url else { return };
        let (back, forward) = history_of(page as *mut std::ffi::c_void);
        let told = PAGES.with_borrow_mut(|all| {
          let (label, last) = all.get_mut(&(page as usize))?;
          let now = json!({ "label": label, "url": url, "back": back, "forward": forward });
          if *last == now { return None; }
          *last = now.clone();
          Some(now)
        });
        if let (Some(now), Some(app)) = (told, holder::APP.get()) { let _ = app.emit_to("main", "view-url", now); }
      }
    }
  );
  // (One for every page, kept for the app's life.)
  fn watcher() -> &'static AnyObject {
    static ONE: OnceLock<usize> = OnceLock::new();
    let at = *ONE.get_or_init(|| { let one: Retained<Watcher> = unsafe { msg_send![Watcher::alloc(), init] }; Retained::into_raw(one) as usize });
    unsafe { &*(at as *const AnyObject) }
  }
  pub unsafe fn watch(page: *mut std::ffi::c_void, label: String) {
    PAGES.with_borrow_mut(|all| all.insert(page as usize, (label, Value::Null)));
    for key in KEYS { let _: () = msg_send![page as *mut AnyObject, addObserver: watcher(), forKeyPath: &*NSString::from_str(key), options: 0usize, context: std::ptr::null_mut::<std::ffi::c_void>()]; }
  }
  /// Its card closing.
  pub unsafe fn forget(page: *mut std::ffi::c_void) {
    if PAGES.with_borrow_mut(|all| all.remove(&(page as usize))).is_none() { return; }
    for key in KEYS { let _: () = msg_send![page as *mut AnyObject, removeObserver: watcher(), forKeyPath: &*NSString::from_str(key)]; }
  }
}

/// Two fingers swiped sideways over a web card go back or forward in it, active or not (the user's
/// choice, 2026-12-19). Not macOS's own gesture, which slides the whole page aside (the user didn't
/// like it): the page stays, and a pill comes in from the card's edge, at the pointer's height,
/// naming the page it would go to; blue once it's far enough, when letting go goes there. Only with
/// macOS's "Swipe between pages" on, and never where the page wants the swipe for itself: a script
/// in a world of its own (as the menu's) says of each whether the page left it alone, and nothing
/// under the pointer could scroll that way. WebKit keeps the last pages whole, so most show at once.
#[cfg(target_os = "macos")]
mod swipe {
  use block2::RcBlock;
  use objc2::{class, define_class, msg_send, rc::Retained, runtime::AnyObject, AllocAnyThread, MainThreadMarker};
  use objc2_app_kit::{NSEvent, NSEventMask, NSEventPhase, NSFont, NSView};
  use objc2_core_graphics::{CGColor, CGMutablePath};
  use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
  use objc2_quartz_core::{kCACornerCurveContinuous, kCALineCapRound, kCALineJoinRound, kCATruncationEnd, CALayer, CAShapeLayer, CATextLayer, CATransaction};
  use std::{cell::RefCell, collections::HashSet, ptr::NonNull, sync::OnceLock};

  /// How far the fingers go before it's sure they're going sideways, and before letting go counts.
  const SURE: f64 = 10.0;
  const FAR: f64 = 110.0;
  const PILL: f64 = 36.0;
  const IN: f64 = 14.0;

  // ("b" or "f", back or forward, then "y" if the page leaves the swipe alone. Read once the page's
  // own listeners have run.)
  const SCRIPT: &str = "addEventListener('wheel', (e) => {
    if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
    const back = e.deltaX < 0;
    let free = true;
    for (const n of e.composedPath()) {
      if (!(n instanceof Element)) continue;
      const style = getComputedStyle(n), root = n === document.scrollingElement;
      const flow = root && style.overflowX === 'visible' && document.body ? getComputedStyle(document.body).overflowX : style.overflowX;
      const scrolls = root ? !/hidden|clip/.test(flow) : /auto|scroll/.test(flow), room = n.scrollWidth - n.clientWidth;
      if ((root || scrolls) && style.overscrollBehaviorX !== 'auto') { free = false; break; }
      if (!scrolls || room <= 1) continue;
      const left = style.direction === 'rtl' ? room + n.scrollLeft : n.scrollLeft;
      if ((back ? left : room - left) > 1) { free = false; break; }
    }
    setTimeout(() => webkit.messageHandlers.openp41geSwipe.postMessage((back ? 'b' : 'f') + (free && !e.defaultPrevented ? 'y' : 'n')));
  }, { capture: true, passive: true });";

  /// The pill, its layers in the card's holder.
  struct Pill { layer: Retained<CALayer>, text: Retained<CATextLayer>, arrow: Retained<CAShapeLayer>, width: f64, edge: NSRect, y: f64, back: bool, dark: bool, ready: bool }
  /// A swipe under way: over which page (kept while it lasts, should its card close), how far, what
  /// the page said of it (back or not, left alone or not), and its pill once it's ours.
  struct Swipe { web: Retained<NSView>, y: f64, dx: f64, dy: f64, said: Option<(bool, bool)>, not: bool, pill: Option<Pill> }
  thread_local! {
    static WEB_CARDS: RefCell<HashSet<usize>> = RefCell::new(HashSet::new());
    static NOW: RefCell<Option<Swipe>> = const { RefCell::new(None) };
    // (The last swipe was ours: what it coasts on to isn't the page's.)
    static COASTING: RefCell<bool> = const { RefCell::new(false) };
  }

  define_class!(
    #[unsafe(super(objc2::runtime::NSObject))]
    #[name = "Openp41geSwipe"]
    struct Heard;
    impl Heard {
      #[unsafe(method(userContentController:didReceiveScriptMessage:))]
      fn said(&self, _from: &AnyObject, message: &AnyObject) {
        let (view, body): (*const AnyObject, Retained<AnyObject>) = unsafe { (msg_send![message, webView], msg_send![message, body]) };
        let Ok(text) = body.downcast::<NSString>() else { return };
        let text = text.to_string();
        NOW.with_borrow_mut(|now| {
          let Some(s) = now.as_mut().filter(|s| Retained::as_ptr(&s.web) as usize == view as usize && s.dx != 0.0) else { return };
          // (The first answer for the way it's going: something scrolled to its end meanwhile had it.)
          if s.said.is_none() && text.starts_with('b') == (s.dx > 0.0) { s.said = Some((s.dx > 0.0, text.ends_with('y'))); }
        });
      }
    }
  );
  fn heard() -> &'static AnyObject {
    static ONE: OnceLock<usize> = OnceLock::new();
    let at = *ONE.get_or_init(|| { let one: Retained<Heard> = unsafe { msg_send![Heard::alloc(), init] }; Retained::into_raw(one) as usize });
    unsafe { &*(at as *const AnyObject) }
  }

  /// A page just made: a web card's can be swiped.
  pub unsafe fn listen(view: *mut std::ffi::c_void, web_card: bool) {
    WEB_CARDS.with_borrow_mut(|all| if web_card { all.insert(view as usize); } else { all.remove(&(view as usize)); });
    if !web_card { return; }
    let view = &*(view as *const AnyObject);
    let world: Retained<AnyObject> = msg_send![class!(WKContentWorld), defaultClientWorld];
    let script: *mut AnyObject = msg_send![class!(WKUserScript), alloc];
    let script: *mut AnyObject = msg_send![script, initWithSource: &*NSString::from_str(SCRIPT), injectionTime: 0isize, forMainFrameOnly: false, inContentWorld: &*world];
    let config: Retained<AnyObject> = msg_send![view, configuration];
    let pages: Retained<AnyObject> = msg_send![&config, userContentController];
    let _: () = msg_send![&pages, addScriptMessageHandler: heard(), contentWorld: &*world, name: &*NSString::from_str("openp41geSwipe")];
    let _: () = msg_send![&pages, addUserScript: script];
    let _: () = msg_send![script, release];
  }

  /// Every scroll in the app is seen here first.
  pub fn watch() {
    let block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
      let ev = unsafe { event.as_ref() };
      if step(ev.phase(), ev.momentumPhase(), ev.scrollingDeltaX(), ev.scrollingDeltaY(), || over(ev)) { event.as_ptr() } else { std::ptr::null_mut() }
    });
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::ScrollWheel, &block) };
    std::mem::forget(monitor); // (kept for the app's life)
  }

  /// The web card's page under the pointer, and how far up it the pointer is (a share of it).
  fn over(ev: &NSEvent) -> Option<(Retained<NSView>, f64)> {
    let window: Option<Retained<objc2_app_kit::NSWindow>> = unsafe { msg_send![ev, window] };
    let content = window?.contentView()?;
    let at = ev.locationInWindow();
    let point = match unsafe { content.superview() } { Some(up) => up.convertPoint_fromView(at, None), None => at };
    let mut view = content.hitTest(point)?;
    while !WEB_CARDS.with_borrow(|all| all.contains(&(Retained::as_ptr(&view) as usize))) { view = unsafe { view.superview() }?; }
    let (local, size) = (view.convertPoint_fromView(at, None), view.bounds().size);
    let up = if view.isFlipped() { size.height - local.y } else { local.y };
    Some((view, (up / size.height.max(1.0)).clamp(0.0, 1.0)))
  }

  /// One scroll event. Whether the page gets it too.
  pub fn step(phase: NSEventPhase, coasting: NSEventPhase, dx: f64, dy: f64, over: impl FnOnce() -> Option<(Retained<NSView>, f64)>) -> bool {
    if !coasting.is_empty() { return !COASTING.with_borrow(|c| *c); }
    if phase.contains(NSEventPhase::Began) {
      COASTING.set(false);
      if let Some(p) = NOW.take().and_then(|s| s.pill) { leave(p, false); }
      let on: bool = unsafe { msg_send![class!(NSEvent), isSwipeTrackingFromScrollEventsEnabled] };
      if let Some((web, y)) = over().filter(|_| on) { NOW.set(Some(Swipe { web, y, dx, dy, said: None, not: false, pill: None })); }
      return true;
    }
    if phase.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled) {
      if let Some(Swipe { web, pill: Some(pill), .. }) = NOW.take() {
        COASTING.set(true);
        let go = pill.ready && phase.contains(NSEventPhase::Ended);
        if go { unsafe { let _: *mut AnyObject = if pill.back { msg_send![&web, goBack] } else { msg_send![&web, goForward] }; } }
        leave(pill, go);
      }
      // (The page is told it ended, having seen it begin.)
      return true;
    }
    NOW.with_borrow_mut(|now| {
      let Some(s) = now.as_mut().filter(|s| !s.not) else { return true };
      s.dx += dx;
      s.dy += dy;
      if s.pill.is_none() {
        if s.dx.abs().max(s.dy.abs()) < SURE { return true; }
        if s.dy.abs() > s.dx.abs() * 0.6 { s.not = true; return true; }
        let Some((back, free)) = s.said else { return true };
        let there: bool = unsafe { if back { msg_send![&s.web, canGoBack] } else { msg_send![&s.web, canGoForward] } };
        if !free || !there || back != (s.dx > 0.0) { s.not = true; return true; }
        s.pill = unsafe { pill(&s.web, back, s.y) };
        if s.pill.is_none() { s.not = true; return true; }
      }
      if let Some(p) = s.pill.as_mut() { draw(p, if p.back { s.dx } else { -s.dx }); }
      false
    })
  }

  /// Whether the page it would go to has a name, or its site's.
  unsafe fn name_of(web: &NSView, back: bool) -> String {
    let list: Retained<AnyObject> = msg_send![web, backForwardList];
    let item: Option<Retained<AnyObject>> = if back { msg_send![&list, backItem] } else { msg_send![&list, forwardItem] };
    let Some(item) = item else { return String::new() };
    let title: Option<Retained<NSString>> = msg_send![&item, title];
    if let Some(title) = title.map(|t| t.to_string()).filter(|t| !t.trim().is_empty()) { return title.trim().to_string(); }
    let url: Option<Retained<AnyObject>> = msg_send![&item, URL];
    let host: Option<Retained<NSString>> = url.and_then(|u| msg_send![&u, host]);
    host.map(|h| h.to_string()).unwrap_or_else(|| if back { "Back" } else { "Forward" }.into())
  }

  unsafe fn pill(web: &NSView, back: bool, y: f64) -> Option<Pill> {
    let mtm = MainThreadMarker::new()?;
    let scaler = web.superview()?;
    let holder = scaler.superview()?;
    let edge = scaler.frame();
    let scale = web.window().map_or(2.0, |w| w.backingScaleFactor());
    let dark = objc2_app_kit::NSApplication::sharedApplication(mtm).effectiveAppearance().name().to_string().contains("Dark");
    let name = NSString::from_str(&name_of(web, back));
    let font = NSFont::systemFontOfSize_weight(13.0, objc2_app_kit::NSFontWeightMedium);
    let text = CATextLayer::new();
    let _: () = msg_send![&text, setString: &*name];
    let _: () = msg_send![&text, setFont: &*font];
    text.setFontSize(13.0);
    text.setContentsScale(scale);
    text.setTruncationMode(kCATruncationEnd);
    let natural: NSSize = msg_send![&text, preferredFrameSize];
    let room = (edge.size.width - 2.0 * IN - PILL - 14.0).clamp(0.0, 240.0);
    let words = natural.width.ceil().min(room);
    let words = if words < 24.0 { 0.0 } else { words };
    let width = if words > 0.0 { PILL + words + 12.0 } else { PILL };
    text.setFrame(NSRect::new(NSPoint::new(if back { PILL - 2.0 } else { 14.0 }, ((PILL - natural.height) / 2.0).round()), NSSize::new(words, natural.height)));
    let arrow = CAShapeLayer::new();
    let path = CGMutablePath::new();
    // (The head's own arrows' shape.)
    let (tip, tail) = if back { (14.0, 21.0) } else { (22.0, 15.0) };
    CGMutablePath::move_to_point(Some(&path), std::ptr::null(), tail, PILL / 2.0 + 6.0);
    CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), tip, PILL / 2.0);
    CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), tail, PILL / 2.0 - 6.0);
    arrow.setPath(Some(&path));
    arrow.setFillColor(None);
    arrow.setLineWidth(2.0);
    arrow.setLineCap(kCALineCapRound);
    arrow.setLineJoin(kCALineJoinRound);
    arrow.setContentsScale(scale);
    arrow.setFrame(NSRect::new(NSPoint::new(if back { 0.0 } else { width - PILL }, 0.0), NSSize::new(PILL, PILL)));
    let layer = CALayer::new();
    layer.setCornerRadius(PILL / 2.0);
    layer.setCornerCurve(kCACornerCurveContinuous);
    layer.setBorderWidth(1.0);
    layer.setShadowOpacity(0.28);
    layer.setShadowRadius(8.0);
    layer.setShadowOffset(NSSize::new(0.0, -2.0));
    layer.setZPosition(1000.0);
    layer.addSublayer(&text);
    layer.addSublayer(&arrow);
    let y = (edge.origin.y + edge.size.height * y - PILL / 2.0).clamp(edge.origin.y + IN, (edge.origin.y + edge.size.height - PILL - IN).max(edge.origin.y + IN)).round();
    let p = Pill { layer, text, arrow, width, edge, y, back, dark, ready: false };
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    paint(&p);
    draw_at(&p, 0.0);
    holder.setWantsLayer(true);
    holder.layer()?.addSublayer(&p.layer);
    CATransaction::commit();
    Some(p)
  }

  fn colour(hex: u32) -> objc2_core_foundation::CFRetained<CGColor> {
    let c = |shift: u32| f64::from((hex >> shift) & 0xff) / 255.0;
    CGColor::new_srgb(c(16), c(8), c(0), 1.0)
  }
  /// Its colours: blue once letting go would go there.
  fn paint(p: &Pill) {
    let (fill, line, ink) = match (p.ready, p.dark) {
      (true, true) => (0x3f7ae0, 0x5b91ee, 0xffffff),
      (true, false) => (0x2f6fde, 0x2f6fde, 0xffffff),
      (false, true) => (0x2c2c31, 0x4a4a51, 0xd1d1d6),
      (false, false) => (0xffffff, 0xd2d2d8, 0x3c3c43),
    };
    p.layer.setBackgroundColor(Some(&colour(fill)));
    p.layer.setBorderColor(Some(&colour(line)));
    p.text.setForegroundColor(Some(&colour(ink)));
    p.arrow.setStrokeColor(Some(&colour(ink)));
  }
  /// Placed `share` of the way in (1, its resting place; a little past it as the fingers go on).
  fn draw_at(p: &Pill, share: f64) {
    let (out, rest) = (-p.width - 12.0, IN);
    let from_edge = out + (rest - out) * share;
    let x = if p.back { p.edge.origin.x + from_edge } else { p.edge.origin.x + p.edge.size.width - from_edge - p.width };
    p.layer.setFrame(NSRect::new(NSPoint::new(x, p.y), NSSize::new(p.width, PILL)));
  }
  fn draw(p: &mut Pill, far: f64) {
    let t = (far / FAR).clamp(0.0, 1.0);
    // (Quick to show, slowing as it arrives; then giving a little.)
    let past = (far - FAR).max(0.0);
    let share = 1.0 - (1.0 - t).powi(2) + 0.06 * (1.0 - (-past / 120.0).exp());
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    draw_at(p, share);
    CATransaction::commit();
    if p.ready != (far >= FAR) {
      p.ready = far >= FAR;
      CATransaction::begin();
      CATransaction::setAnimationDuration(0.12);
      paint(p);
      CATransaction::commit();
      // A tap felt through the trackpad, on reaching it.
      if p.ready { unsafe {
        let hand: Retained<AnyObject> = msg_send![class!(NSHapticFeedbackManager), defaultPerformer];
        let _: () = msg_send![&hand, performFeedbackPattern: 1isize, performanceTime: 1usize];
      } }
    }
  }
  /// Let go: gone there, it fades where it is; else back out of the edge it came from.
  fn leave(p: Pill, gone: bool) {
    let layer = p.layer.clone();
    let done = RcBlock::new(move || layer.removeFromSuperlayer());
    CATransaction::begin();
    CATransaction::setAnimationDuration(if gone { 0.35 } else { 0.2 });
    unsafe { CATransaction::setCompletionBlock(Some(&done)); }
    if gone { p.layer.setOpacity(0.0); } else { draw_at(&p, 0.0); }
    CATransaction::commit();
  }

  /// For checking (development builds): `swipe <dx> [<dy>] [hold]` over a page, stepped as a
  /// trackpad's would be, the page told of each step as its own events would tell it.
  #[cfg(debug_assertions)]
  pub fn fake(view: usize, dx: f64, dy: f64, stage: usize) -> bool {
    let web = unsafe { Retained::retain(view as *mut NSView) }.expect("a page");
    let phase = match stage { 0 => NSEventPhase::Began, 1 => NSEventPhase::Changed, _ => NSEventPhase::Ended };
    step(phase, NSEventPhase::empty(), dx, dy, || WEB_CARDS.with_borrow(|all| all.contains(&view)).then_some((web, 0.5)))
  }
  /// The pill as it stands, said, and drawn to a picture.
  #[cfg(debug_assertions)]
  pub fn look(file: &str) -> String {
    NOW.with_borrow(|now| {
      let Some(s) = now.as_ref() else { return "nothing".into() };
      let Some(p) = s.pill.as_ref() else { return format!("no pill, {:?}, not {}", s.said, s.not) };
      unsafe {
        let (w, h) = ((p.width * 2.0) as isize, (PILL * 2.0) as isize);
        let rep: *mut AnyObject = msg_send![class!(NSBitmapImageRep), alloc];
        let rep: *mut AnyObject = msg_send![rep, initWithBitmapDataPlanes: std::ptr::null_mut::<*mut u8>(), pixelsWide: w, pixelsHigh: h, bitsPerSample: 8isize, samplesPerPixel: 4isize, hasAlpha: true, isPlanar: false, colorSpaceName: &*NSString::from_str("NSDeviceRGBColorSpace"), bytesPerRow: 0isize, bitsPerPixel: 0isize];
        let context: Retained<objc2_app_kit::NSGraphicsContext> = msg_send![class!(NSGraphicsContext), graphicsContextWithBitmapImageRep: rep];
        let cg = context.CGContext();
        objc2_core_graphics::CGContext::scale_ctm(Some(&cg), 2.0, 2.0);
        p.layer.renderInContext(&cg);
        let props: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
        let png: Retained<AnyObject> = msg_send![rep, representationUsingType: 4usize, properties: &*props];
        let _: bool = msg_send![&png, writeToFile: &*NSString::from_str(file), atomically: true];
      }
      format!("pill {:?} in {:?}, ready {}", p.layer.frame(), p.edge, p.ready)
    })
  }
}

/// A card's right-click menu, aware of what was right-clicked and what else is on the board (the
/// user's choice, 2026-12-18): with a web address highlighted, it starts with opening it in a new
/// web card, or in one already there. What's highlighted is sent by a script in a world of its own
/// in every page (a site can't see it, nor send anything by it) as the click is heard, which WebKit
/// delivers ahead of asking for the menu.
#[cfg(target_os = "macos")]
mod menus {
  use super::*;
  use objc2::{class, define_class, msg_send, rc::Retained, runtime::{AnyClass, AnyObject, Imp, Sel}, sel, AllocAnyThread};
  use objc2_app_kit::{NSMenu, NSMenuItem};
  use objc2_foundation::NSString;
  use std::{sync::OnceLock, time::{Duration, Instant}};

  static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
  /// What was right-clicked last: in which page, and the words highlighted there (or a PDF's link's).
  static CLICKED: Mutex<Option<(usize, String, Instant)>> = Mutex::new(None);
  const SCRIPT: &str = "addEventListener('contextmenu', (e) => {
    const link = e.target.closest?.('[data-address]')?.dataset.address;
    webkit.messageHandlers.openp41geMenu.postMessage((link || getSelection().toString()).slice(0, 4096));
  }, true);";

  define_class!(
    #[unsafe(super(objc2::runtime::NSObject))]
    #[name = "Openp41geMenu"]
    struct Heard;
    impl Heard {
      #[unsafe(method(userContentController:didReceiveScriptMessage:))]
      fn clicked(&self, _from: &AnyObject, message: &AnyObject) {
        let (view, body): (*const AnyObject, Retained<AnyObject>) = unsafe { (msg_send![message, webView], msg_send![message, body]) };
        if let Ok(text) = body.downcast::<NSString>() { *CLICKED.lock().unwrap() = Some((view as usize, text.to_string(), Instant::now())); }
      }
      #[unsafe(method(openAddress:))]
      fn open(&self, item: &NSMenuItem) {
        let what = item.representedObject().and_then(|o| o.downcast::<NSString>().ok()).and_then(|s| serde_json::from_str::<Value>(&s.to_string()).ok());
        if let (Some(app), Some(what)) = (APP.get(), what) { let _ = app.emit_to("main", if what.get("type").is_some() { "new-card" } else { "address-open" }, what); }
      }
    }
  );
  // (One for every page and menu, kept for the app's life; only ever used on the main thread.)
  fn heard() -> &'static AnyObject {
    static ONE: OnceLock<usize> = OnceLock::new();
    let at = *ONE.get_or_init(|| { let one: Retained<Heard> = unsafe { msg_send![Heard::alloc(), init] }; Retained::into_raw(one) as usize });
    unsafe { &*(at as *const AnyObject) }
  }

  type Opening = unsafe extern "C-unwind" fn(&AnyObject, Sel, &NSMenu, *mut AnyObject);
  /// Has every web view of wry's class (`class`) ask here as its menu opens.
  pub unsafe fn take(app: &tauri::AppHandle, class: &AnyClass) {
    let _ = APP.set(app.clone());
    let types = c"v@:@@";
    objc2::ffi::class_addMethod(class as *const AnyClass as *mut AnyClass, sel!(willOpenMenu:withEvent:), std::mem::transmute::<Opening, Imp>(opening), types.as_ptr());
  }
  /// Has a card's page say what's right-clicked in it.
  pub unsafe fn listen(view: *mut std::ffi::c_void) {
    let view = &*(view as *const AnyObject);
    let world: Retained<AnyObject> = msg_send![class!(WKContentWorld), defaultClientWorld];
    let source = NSString::from_str(SCRIPT);
    let script: *mut AnyObject = msg_send![class!(WKUserScript), alloc];
    let script: *mut AnyObject = msg_send![script, initWithSource: &*source, injectionTime: 0isize, forMainFrameOnly: false, inContentWorld: &*world];
    let config: Retained<AnyObject> = msg_send![view, configuration];
    let pages: Retained<AnyObject> = msg_send![&config, userContentController];
    let _: () = msg_send![&pages, addScriptMessageHandler: heard(), contentWorld: &*world, name: &*NSString::from_str("openp41geMenu")];
    let _: () = msg_send![&pages, addUserScript: script];
    let _: () = msg_send![script, release];
  }

  unsafe extern "C-unwind" fn opening(view: &AnyObject, sel: Sel, menu: &NSMenu, event: *mut AnyObject) {
    if let Some(theirs) = AnyClass::get(c"WKWebView").and_then(|c| c.instance_method(sel)) {
      std::mem::transmute::<Imp, Opening>(theirs.implementation())(view, sel, menu, event);
    }
    let clicked = CLICKED.lock().unwrap().take().filter(|(of, _, at)| *of == view as *const AnyObject as usize && at.elapsed() < Duration::from_secs(2));
    if let Some(url) = clicked.and_then(|(_, text, _)| address_in(&text)) {
      let own = holder::label_of(view as *const AnyObject as usize);
      let shown = address_shown(&url);
      let mut items = vec![(format!("Open “{shown}” in a New Web Card"), json!({ "url": url }))];
      for card in WEB_CARDS.lock().unwrap().iter().filter(|c| own.as_deref() != Some(&c.view)) {
        let title: String = if card.title.chars().count() > 40 { card.title.chars().take(39).chain(['…']).collect() } else { card.title.clone() };
        items.push((format!("Open “{shown}” in “{title}”"), json!({ "url": url, "card": card.view })));
      }
      let mtm = objc2::MainThreadMarker::new().unwrap();
      for (i, (title, what)) in items.iter().enumerate() {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(title));
        item.setTarget(Some(heard()));
        item.setAction(Some(sel!(openAddress:)));
        item.setRepresentedObject(Some(&NSString::from_str(&what.to_string())));
        menu.insertItem_atIndex(&item, i as isize);
      }
      menu.insertItem_atIndex(&NSMenuItem::separatorItem(mtm), items.len() as isize);
    }
    // New Card, at the end of any card's menu, opening it where it was clicked (the user's choice,
    // 2026-12-19). (A site with a menu of its own in place of this one has neither.)
    if holder::label_of(view as *const AnyObject as usize).is_some_and(|l| l.starts_with("v-") || l.starts_with("x-") || l.starts_with("h-")) && !event.is_null() {
      let mtm = objc2::MainThreadMarker::new().unwrap();
      let at: objc2_foundation::NSPoint = msg_send![event, locationInWindow];
      let window: Option<Retained<objc2_app_kit::NSWindow>> = msg_send![view, window];
      let height = window.and_then(|w| w.contentView()).map(|v| v.frame().size.height).unwrap_or(0.0);
      let kinds = NSMenu::new(mtm);
      for (kind, name) in new_cards() {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(&name));
        item.setTarget(Some(heard()));
        item.setAction(Some(sel!(openAddress:)));
        item.setRepresentedObject(Some(&NSString::from_str(&json!({ "type": kind, "at": [at.x, height - at.y] }).to_string())));
        kinds.addItem(&item);
      }
      let item = NSMenuItem::new(mtm);
      item.setTitle(&NSString::from_str("New Card"));
      item.setSubmenu(Some(&kinds));
      if menu.numberOfItems() > 0 { menu.addItem(&NSMenuItem::separatorItem(mtm)); }
      menu.addItem(&item);
    }
    // (Development's `menu`: what's in it said, and one chosen.)
    #[cfg(debug_assertions)]
    if let Some(pick) = PROBE.lock().unwrap().take() {
      let titles: Vec<String> = menu.itemArray().iter().map(|i| if i.isSeparatorItem() { "—".into() } else { i.title().to_string() }).collect();
      eprintln!("eval menu: {titles:?}");
      if let Some(n) = pick { menu.performActionForItemAtIndex(n); }
      // (Shown for a moment, then dismissed, as by a person: emptied, WebKit took it as still open.)
      let modes = objc2_foundation::NSArray::from_slice(&[objc2_foundation::NSRunLoopCommonModes]);
      let none: *const AnyObject = std::ptr::null();
      let _: () = msg_send![menu, performSelector: sel!(cancelTrackingWithoutAnimation), withObject: none, afterDelay: 0.2f64, inModes: &*modes];
    }
  }
  #[cfg(debug_assertions)]
  pub static PROBE: Mutex<Option<Option<isize>>> = Mutex::new(None);
  /// A right-click at a point of the window, its menu said, then dismissed (OPENP41GE_EVAL's
  /// `menu <x> <y> [the item to choose]`).
  #[cfg(debug_assertions)]
  pub unsafe fn probe(ns: usize, what: &str) {
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSWindow};
    let n: Vec<f64> = what.split_whitespace().filter_map(|v| v.parse().ok()).collect();
    let [x, y, pick @ ..] = &n[..] else { return };
    let Some((view, at)) = files::view_at(&*(ns as *const NSWindow), *x, *y) else { return };
    *PROBE.lock().unwrap() = Some(pick.first().map(|p| *p as isize));
    for kind in [NSEventType::RightMouseDown, NSEventType::RightMouseUp] {
      let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(kind, at, NSEventModifierFlags::empty(), 0.0, (*(ns as *const NSWindow)).windowNumber(), None, 0, 1, 1.0);
      if let Some(event) = event { if kind == NSEventType::RightMouseDown { view.rightMouseDown(&event) } else { view.rightMouseUp(&event) } }
    }
  }

  /// A press, a drag if there's a second point, and letting go, given to the app as macOS gives them.
  #[cfg(debug_assertions)]
  pub unsafe fn clicked(ns: usize, what: &str) -> String {
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSWindow};
    let app = NSApplication::sharedApplication(objc2_foundation::MainThreadMarker::new_unchecked());
    let window = &*(ns as *const NSWindow);
    let n: Vec<f64> = what.split_whitespace().filter_map(|v| v.parse().ok()).collect();
    let [x, y, to @ ..] = &n[..] else { return "click <window> <x> <y>".into() };
    let (tx, ty) = if let [a, b] = to { (*a, *b) } else { (*x, *y) };
    let height = window.contentView().map(|v| v.frame().size.height).unwrap_or(0.0);
    // (The pointer moved there first, as a hand's is.)
    let mut steps = vec![(NSEventType::MouseMoved, *x, *y), (NSEventType::LeftMouseDown, *x, *y)];
    if to.len() == 2 { for i in 1..=8 { let k = i as f64 / 8.0; steps.push((NSEventType::LeftMouseDragged, x + (tx - x) * k, y + (ty - y) * k)); } }
    steps.push((NSEventType::LeftMouseUp, tx, ty));
    for (kind, x, y) in steps {
      let at = objc2_foundation::NSPoint::new(x, height - y);
      let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(kind, at, NSEventModifierFlags::empty(), objc2_foundation::NSProcessInfo::processInfo().systemUptime(), window.windowNumber(), None, 0, 1, 1.0);
      if let Some(event) = event { app.postEvent_atStart(&event, false); }
    }
    "clicked".into()
  }

  /// Words typed, for checking where typing goes: to the window with the keys, if one has them.
  #[cfg(debug_assertions)]
  pub unsafe fn typed(words: &str) -> String {
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
    let app = NSApplication::sharedApplication(objc2_foundation::MainThreadMarker::new_unchecked());
    let Some(window) = app.keyWindow() else { return format!("no window has the keys (app active: {})", app.isActive()) };
    for c in words.chars() {
      let c = objc2_foundation::NSString::from_str(&c.to_string());
      for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
        let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
          kind, objc2_foundation::NSPoint::new(0.0, 0.0), NSEventModifierFlags::empty(), 0.0, window.windowNumber(), None, &c, &c, false, 0);
        if let Some(event) = event { app.postEvent_atStart(&event, false); }
      }
    }
    let first: *const objc2::runtime::AnyObject = objc2::msg_send![&*window, firstResponder];
    let who = if first.is_null() { "nothing".into() } else { holder::label_of(first as usize).unwrap_or_else(|| (*first).class().name().to_string_lossy().into_owned()) };
    format!("to “{}”, {who}", window.title())
  }
}

/// Files dragged over the window (the user's choice, 2026-12-18: what's dropped where is shown as a
/// card while they're over it). Every view in it is a web view, each hearing only the drags over it,
/// so wry's class of them answers for all of them here, in the window's own points: the bar's page
/// is told where the files are (`file-drag`), draws where they'd go, and takes them when they're let
/// go (`file-drop`, then `doc-dropped` for each). A site that takes files itself where they are (an
/// attachment, an upload) has them, as in Safari: WebKit says which, None being "not here".
///
/// A web address dragged the same way (words highlighted in a card, or a link) over a web card opens
/// in that card (the user's choice, 2026-12-18), the bar's page showing so (`address-drag`,
/// `address-drop`); a site's own text field there takes it as text.
#[cfg(target_os = "macos")]
mod files {
  use super::*;
  use objc2::{ffi::objc_getClass, msg_send, rc::Retained, runtime::{AnyClass, AnyObject, Imp, Sel}, sel};
  use objc2_app_kit::{NSPasteboard, NSWindow};
  use objc2_foundation::{NSArray, NSPoint, NSURL};
  use std::{path::PathBuf, sync::{atomic::{AtomicU64, Ordering}, OnceLock}};

  type Over = unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize;
  type Left = unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject);
  type Drop = unsafe extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> bool;
  const COPY: usize = 1;

  static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
  /// wry's own answers, for a drag that isn't of files.
  static WRY: OnceLock<[Imp; 4]> = OnceLock::new();
  /// The drag going on: its number, whether it's of files, those that can be a card's document,
  /// and whether the site under it is taking them.
  struct Drag { number: isize, files: bool, docs: Vec<PathBuf>, theirs: bool, address: Option<String> }
  static DRAG: Mutex<Drag> = Mutex::new(Drag { number: -1, files: false, docs: Vec::new(), theirs: false, address: None });

  fn sels() -> [Sel; 4] { [sel!(draggingEntered:), sel!(draggingUpdated:), sel!(draggingExited:), sel!(performDragOperation:)] }

  /// Takes over drags for every web view of `view`'s class (a WKWebView's).
  pub unsafe fn take(app: &tauri::AppHandle, view: *mut std::ffi::c_void) {
    if APP.set(app.clone()).is_err() { return; }
    // (The class that answers them itself: the view's own may be one macOS made from it.)
    let webkit = class();
    let mut class: &AnyClass = (*(view as *const AnyObject)).class();
    while let Some(up) = class.superclass().filter(|up| *up != webkit) { class = up; }
    menus::take(app, class);
    let [entered, updated, exited, perform] = sels().map(|s| class.instance_method(s).expect("a web view takes drags"));
    let _ = WRY.set([entered, updated, exited, perform].map(|m| m.implementation()));
    entered.set_implementation(std::mem::transmute::<Over, Imp>(over));
    updated.set_implementation(std::mem::transmute::<Over, Imp>(over));
    exited.set_implementation(std::mem::transmute::<Left, Imp>(left));
    perform.set_implementation(std::mem::transmute::<Drop, Imp>(dropped));
  }
  fn class() -> &'static AnyClass { unsafe { &*(objc_getClass(c"WKWebView".as_ptr()) as *const AnyClass) } }
  fn wry(sel: Sel) -> Imp { WRY.get().unwrap()[sels().iter().position(|s| *s == sel).unwrap()] }
  fn webkit(sel: Sel) -> Imp { class().instance_method(sel).unwrap().implementation() }

  /// Whether a drag is of files, read once as it starts.
  unsafe fn of_files(info: &AnyObject) -> bool {
    let number: isize = msg_send![info, draggingSequenceNumber];
    let mut drag = DRAG.lock().unwrap();
    if drag.number != number {
      let board: Retained<NSPasteboard> = msg_send![info, draggingPasteboard];
      let urls = board.readObjectsForClasses_options(&NSArray::from_slice(&[objc2::class!(NSURL)]), None);
      let paths: Vec<PathBuf> = urls.iter().flat_map(|all| all.iter()).filter_map(|u| u.downcast::<NSURL>().ok())
        .filter(|u| u.isFileURL()).filter_map(|u| Some(PathBuf::from(u.filePathURL()?.path()?.to_string()))).collect();
      let docs = paths.iter().filter(|p| p.extension().is_some_and(|e| DOC_TYPES.iter().any(|t| e.eq_ignore_ascii_case(t)))).cloned().collect();
      // (Not a picture, whose address is the picture's.)
      let picture = board.types().is_some_and(|all| all.iter().any(|t| matches!(t.to_string().as_str(), "public.tiff" | "public.png" | "public.jpeg")));
      let address = board.stringForType(unsafe { objc2_app_kit::NSPasteboardTypeString }).filter(|_| paths.is_empty() && !picture).and_then(|s| address_in(&s.to_string()));
      *drag = Drag { number, files: !paths.is_empty(), docs, theirs: false, address };
    }
    drag.files
  }
  unsafe fn is_site(view: &AnyObject) -> bool {
    let url: Option<Retained<NSURL>> = msg_send![view, URL];
    url.and_then(|u| u.scheme()).is_some_and(|s| s.to_string().starts_with("http"))
  }
  /// Where a drag is, in the window's points from its content's top left, and the files' names.
  unsafe fn place(info: &AnyObject) -> Option<Value> {
    let window: Retained<NSWindow> = msg_send![info, draggingDestinationWindow];
    let at: NSPoint = msg_send![info, draggingLocation];
    let main = &*(APP.get()?.get_window("main")?.ns_window().ok()? as *const NSWindow);
    let content = main.contentView()?;
    let p = content.convertPoint_fromView(main.convertPointFromScreen(window.convertPointToScreen(at)), None);
    let y = if content.isFlipped() { p.y } else { content.bounds().size.height - p.y };
    let names: Vec<_> = DRAG.lock().unwrap().docs.iter().map(|d| name_of(d)).collect();
    Some(json!({ "x": p.x, "y": y, "names": names }))
  }
  /// The web card under a dragged address, and the address: none over the card it came from.
  unsafe fn address_over(view: &AnyObject, info: &AnyObject) -> Option<(String, String)> {
    let url = DRAG.lock().unwrap().address.clone()?;
    let source: *const AnyObject = msg_send![info, draggingSource];
    if source == view as *const AnyObject { return None; }
    let label = holder::label_of(view as *const AnyObject as usize)?;
    let card = WEB_CARDS.lock().unwrap().iter().find(|c| c.view == label || c.head == label)?.view.clone();
    Some((card, url))
  }
  unsafe fn address_dragged(view: &AnyObject, sel: Sel, info: &AnyObject) -> Option<usize> {
    let (card, url) = address_over(view, info)?;
    let op = std::mem::transmute::<Imp, Over>(webkit(sel))(view, sel, info);
    DRAG.lock().unwrap().theirs = op != 0;
    tell("address-drag", if op != 0 { Value::Null } else { json!({ "card": card, "url": url, "shown": address_shown(&url) }) });
    Some(if op != 0 { op } else { COPY })
  }
  fn name_of(path: &std::path::Path) -> String { path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }
  fn tell(event: &str, what: Value) { if let Some(app) = APP.get() { let _ = app.emit_to("main", event, what); } }

  unsafe extern "C-unwind" fn over(view: &AnyObject, sel: Sel, info: &AnyObject) -> usize {
    if !of_files(info) { return address_dragged(view, sel, info).unwrap_or_else(|| std::mem::transmute::<Imp, Over>(wry(sel))(view, sel, info)); }
    let op = if is_site(view) { std::mem::transmute::<Imp, Over>(webkit(sel))(view, sel, info) } else { 0 };
    let none = { let mut drag = DRAG.lock().unwrap(); drag.theirs = op != 0; drag.docs.is_empty() };
    if op != 0 || none { tell("file-drag", Value::Null); return op; }
    if let Some(at) = place(info) { tell("file-drag", at); }
    COPY
  }
  unsafe extern "C-unwind" fn left(view: &AnyObject, sel: Sel, info: &AnyObject) {
    // (Nothing said of the drag, as it can be once it's cancelled: wry's way.)
    if !of_files(info) {
      if address_over(view, info).is_some() { tell("address-drag", Value::Null); }
      return std::mem::transmute::<Imp, Left>(wry(sel))(view, sel, info);
    }
    if is_site(view) { std::mem::transmute::<Imp, Left>(webkit(sel))(view, sel, info); }
    tell("file-drag", Value::Null);
  }
  unsafe extern "C-unwind" fn dropped(view: &AnyObject, sel: Sel, info: &AnyObject) -> bool {
    if !of_files(info) {
      if let Some((card, url)) = address_over(view, info).filter(|_| !DRAG.lock().unwrap().theirs) {
        std::mem::transmute::<Imp, Left>(webkit(sel!(draggingExited:)))(view, sel!(draggingExited:), info);
        tell("address-drop", json!({ "card": card, "url": url }));
        return true;
      }
      return std::mem::transmute::<Imp, Drop>(wry(sel))(view, sel, info);
    }
    let (theirs, docs) = { let drag = DRAG.lock().unwrap(); (drag.theirs, drag.docs.clone()) };
    if theirs { return std::mem::transmute::<Imp, Drop>(webkit(sel))(view, sel, info); }
    // (The site it was over never has it: for its page, the drag went away.)
    if is_site(view) { std::mem::transmute::<Imp, Left>(webkit(sel!(draggingExited:)))(view, sel!(draggingExited:), info); }
    let Some(mut at) = place(info).filter(|_| !docs.is_empty()) else { return false };
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    at["drop"] = json!(id);
    tell("file-drop", at);
    let app = APP.get().unwrap().clone();
    std::thread::spawn(move || {
      for (i, path) in docs.iter().enumerate() {
        let name = name_of(path);
        let mut kept = fs::read(path).map_err(|e| format!("It couldn’t be read: {e}.")).and_then(|bytes| keep_doc(&app, bytes, &name)).unwrap_or_else(|problem| json!({ "name": name, "problem": problem }));
        kept["drop"] = json!(id);
        kept["last"] = json!(i + 1 == docs.len());
        let _ = app.emit_to("main", "doc-dropped", kept);
      }
    });
    true
  }

  // Development's own drag, for checking all this with no hand on a mouse (OPENP41GE_EVAL's
  // `drag <x> <y> <path>`, again elsewhere, then `drag drop` or `drag leave`): the view at that
  // point told as macOS tells it.
  #[cfg(debug_assertions)]
  pub struct Fake { at: std::cell::Cell<NSPoint>, number: isize, window: usize, board: Retained<NSPasteboard> }
  #[cfg(debug_assertions)]
  objc2::define_class!(
    #[unsafe(super(objc2::runtime::NSObject))]
    #[name = "Openp41geFakeDrag"]
    #[ivars = Fake]
    struct FakeDrag;
    impl FakeDrag {
      #[unsafe(method(draggingLocation))]
      fn location(&self) -> NSPoint { objc2::DefinedClass::ivars(self).at.get() }
      #[unsafe(method(draggingSequenceNumber))]
      fn number(&self) -> isize { objc2::DefinedClass::ivars(self).number }
      #[unsafe(method(draggingSourceOperationMask))]
      fn mask(&self) -> usize { 1 | 4 | 16 } // (copy, generic and move, as WebKit's own drags)
      #[unsafe(method(draggingDestinationWindow))]
      fn window(&self) -> *mut AnyObject { objc2::DefinedClass::ivars(self).window as *mut AnyObject }
      #[unsafe(method(draggingPasteboard))]
      fn board(&self) -> *mut NSPasteboard { Retained::as_ptr(&objc2::DefinedClass::ivars(self).board) as *mut NSPasteboard }
      #[unsafe(method(draggingSource))]
      fn source(&self) -> *mut AnyObject { std::ptr::null_mut() }
      #[unsafe(method(numberOfValidItemsForDrop))]
      fn valid(&self) -> isize { 1 }
      #[unsafe(method(draggingFormation))]
      fn formation(&self) -> isize { 0 }
      #[unsafe(method(setDraggingFormation:))]
      fn set_formation(&self, _f: isize) {}
      #[unsafe(method(animatesToDestination))]
      fn animates(&self) -> bool { false }
      #[unsafe(method(setAnimatesToDestination:))]
      fn set_animates(&self, _a: bool) {}
      #[unsafe(method(draggedImage))]
      fn image(&self) -> *mut AnyObject { std::ptr::null_mut() }
      #[unsafe(method(draggedImageLocation))]
      fn image_at(&self) -> NSPoint { objc2::DefinedClass::ivars(self).at.get() }
      #[unsafe(method(setNumberOfValidItemsForDrop:))]
      fn set_valid(&self, _n: isize) {}
      // (WebKit counts the items by it, for the number on the pointer.)
      #[unsafe(method(enumerateDraggingItemsWithOptions:forView:classes:searchOptions:usingBlock:))]
      fn each(&self, _options: usize, _view: *mut AnyObject, _classes: *mut AnyObject, _search: *mut AnyObject, _block: *mut AnyObject) {}
      #[unsafe(method(doesNotRecognizeSelector:))]
      fn unknown(&self, sel: Sel) { eprintln!("eval drag: asked for {sel:?}, which this hasn't"); std::process::abort() }
    }
  );
  /// The web view at a point of the window (from its content's top left), and that point as events say it.
  #[cfg(debug_assertions)]
  pub unsafe fn view_at(window: &NSWindow, x: f64, y: f64) -> Option<(Retained<objc2_app_kit::NSView>, NSPoint)> {
    let content = window.contentView()?;
    let local = if content.isFlipped() { NSPoint::new(x, y) } else { NSPoint::new(x, content.bounds().size.height - y) };
    let mut view = content.hitTest(content.convertPoint_toView(local, content.superview().as_deref()))?;
    loop {
      let web: bool = msg_send![&view, isKindOfClass: class()];
      if web { return Some((view, content.convertPoint_toView(local, None))); }
      view = view.superview()?;
    }
  }
  #[cfg(debug_assertions)]
  pub unsafe fn fake(ns: usize, what: &str) -> String {
    use objc2::{AllocAnyThread, DefinedClass};
    use objc2_app_kit::NSView;
    thread_local! { static NOW: std::cell::RefCell<Option<(Retained<FakeDrag>, Retained<NSView>)>> = const { std::cell::RefCell::new(None) }; }
    let send = |view: &NSView, sel: Sel, info: &FakeDrag| -> String {
      let view: &AnyObject = view;
      if sel == sel!(draggingExited:) { let _: () = msg_send![view, draggingExited: info]; return "left".into(); }
      if sel == sel!(performDragOperation:) { let done: bool = msg_send![view, performDragOperation: info]; return format!("dropped {done}"); }
      let op: usize = if sel == sel!(draggingEntered:) { msg_send![view, draggingEntered: info] } else { msg_send![view, draggingUpdated: info] };
      format!("op {op}")
    };
    NOW.with_borrow_mut(|now| {
      let end = match what { "drop" => Some(sel!(performDragOperation:)), "leave" => Some(sel!(draggingExited:)), _ => None };
      if let Some(sel) = end { return now.take().map_or("no drag".into(), |(info, view)| send(&view, sel, &info)); }
      let mut parts = what.splitn(3, ' ');
      let (Some(x), Some(y)) = (parts.next().and_then(|v| v.parse::<f64>().ok()), parts.next().and_then(|v| v.parse::<f64>().ok())) else { return "drag <x> <y> <path>".into() };
      let window = &*(ns as *const NSWindow);
      let Some((view, at)) = view_at(window, x, y) else { return "no view there".into() };
      if let Some((info, last)) = now.as_mut() {
        info.ivars().at.set(at);
        if *last == view { return send(&view, sel!(draggingUpdated:), info); }
        send(last, sel!(draggingExited:), info);
        *last = view;
        return send(last, sel!(draggingEntered:), info);
      }
      let Some(path) = parts.next() else { return "no path".into() };
      static NUMBER: AtomicU64 = AtomicU64::new(1 << 40);
      let board = NSPasteboard::pasteboardWithUniqueName();
      board.clearContents();
      // (`text:…`, words rather than files.)
      if let Some(text) = path.strip_prefix("text:") { board.setString_forType(&objc2_foundation::NSString::from_str(text), objc2_app_kit::NSPasteboardTypeString); }
      let path = if path.starts_with("text:") { "" } else { path };
      let urls: Vec<_> = path.split('|').filter(|p| !p.is_empty()).map(|p| objc2::runtime::ProtocolObject::from_retained(NSURL::fileURLWithPath(&objc2_foundation::NSString::from_str(p)))).collect();
      if !urls.is_empty() { board.writeObjects(&NSArray::from_retained_slice(&urls)); }
      let info = FakeDrag::alloc().set_ivars(Fake { at: std::cell::Cell::new(at), number: NUMBER.fetch_add(1, Ordering::Relaxed) as isize, window: ns, board });
      let info: Retained<FakeDrag> = msg_send![super(info), init];
      let said = send(&view, sel!(draggingEntered:), &info);
      *now = Some((info, view));
      said
    })
  }
}

/// Makes a tab's view: `home.html?…` (ours) or a URL, with a script run before the page's own.
#[tauri::command]
fn view_open(app: tauri::AppHandle, label: String, url: String, script: Option<String>, x: f64, y: f64, w: f64, h: f64, clear: Option<bool>) -> Result<(), String> {
  let window = app.get_window("main").ok_or("no window")?;
  // An extension's card is a view of its own, `x-…`, only ever on its own pages (extension.rs; the
  // window's page picks the label, bar.html's extensionPage).
  let ext = label.starts_with("x-");
  if ext != url.starts_with(&format!("{}://", extension::SCHEME)) { return Err("an extension’s page opens only in an extension’s view".into()); }
  if ext { extension::opened(&label, &url); }
  let site = url.starts_with("http") || ext;
  // A web card's page: a site, or a new card's, which becomes one.
  #[cfg(target_os = "macos")]
  let named = label.clone();
  #[cfg(target_os = "macos")]
  let web_card = label.starts_with("v-") && (site || url.starts_with("home.html"));
  // A document card's page too goes from one to the next (the documents, one of them),
  // and back.
  #[cfg(target_os = "macos")]
  let goes = web_card || ext || (label.starts_with("v-") && ["documents.html", "pdf.html", "note.html", "table.html", "diagram.html", "code.html"].iter().any(|p| url.starts_with(p)));
  let target = if site { WebviewUrl::External(Url::parse(&url).map_err(|e| e.to_string())?) } else { WebviewUrl::App(url.into()) };
  let bar = app.clone();
  let mut builder = WebviewBuilder::new(&label, target)
    .on_document_title_changed(move |view, title| { let _ = bar.emit_to("main", "view-title", json!({ "label": view.label(), "title": title })); })
    // Loading from the moment a navigation is asked for (wry's Started comes only as the page
    // commits, just before it finishes), until its WKWebView says it isn't loading.
    .on_navigation({
      let (app, label) = (app.clone(), label.clone());
      move |url| {
        if is_card_link(url.as_str()) { card_link(&app, &label, url.to_string()); return false; }
        // An extension's view goes to its own pages only; a card going between an app page and an
        // extension's goes into another view, made by the window's page (`card-swap`).
        // (The maker's card frames a draft tried, which has no way to the app: maker.rs.)
        if label.starts_with("x-") && extension::may_frame(&label, url.as_str()) { return true; }
        if label.starts_with("x-") && !extension::may_go(&label, url.as_str()) {
          if url.scheme() == "tauri" || extension::of_url(url.as_str()).is_some() { let _ = app.emit_to("main", "card-swap", json!({ "label": label, "url": url.as_str() })); }
          return false;
        }
        if label.starts_with("v-") {
          if let Some(to) = if url.scheme() == extension::SCHEME { Some(url.to_string()) } else if url.scheme() == "tauri" { extension::page_for(url.as_str()) } else { None } {
            let _ = app.emit_to("main", "card-swap", json!({ "label": label, "url": to }));
            return false;
          }
        }
        watch_loading(&app, &label);
        true
      }
    })
    .on_page_load({
      let bar = app.clone();
      move |view, page| {
        PAGES_AT.lock().unwrap().get_or_insert_default().insert(view.label().to_string(), page.url().to_string());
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
  // (An extension's card says what goes wrong in it: extension.rs's WATCH.)
  if ext { builder = builder.initialization_script(extension::WATCH); }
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
  let view = window.add_child(builder, LogicalPosition::new(x, y), LogicalSize::new(w, h)).map_err(|e| e.to_string())?;
  #[cfg(target_os = "macos")]
  if clear != Some(true) { let _ = view.with_webview(move |page| unsafe {
    menus::listen(page.inner());
    swipe::listen(page.inner(), goes);
    if goes { history::watch(page.inner(), named); }
  }); }
  Ok(())
}

/// Something the window's page tells a card's page (an event of the bar's, to that view alone): to an
/// extension's, on its channel, as it hears nothing else (extension.rs).
#[tauri::command]
fn extension_tell(app: tauri::AppHandle, label: String, what: String, payload: Value) -> bool { extension::tell(&app, &label, &what, payload) }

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
    // How far the head reaches past the card's left, right and top (its outline while typing).
    let grow = place.get("grow").and_then(|g| g.as_array()).map(|g| (g[0].as_f64().unwrap_or(0.0), g[1].as_f64().unwrap_or(0.0))).unwrap_or((0.0, 0.0));
    // Its bottom corners' radii (left, right), and its top ones' (a card of its own is round all
    // over; one in a column only where it follows the window's).
    let round_top = place.get("round").and_then(|r| r[2].as_f64()).unwrap_or(0.0);
    let round = place.get("round").and_then(|r| r.as_array()).map(|r| (r[0].as_f64().unwrap_or(0.0), r[1].as_f64().unwrap_or(0.0))).unwrap_or((0.0, 0.0));
    let clip = place.get("clip").and_then(|c| c.as_array()).map(|c| { let v: Vec<f64> = c.iter().map(|n| n.as_f64().unwrap_or(0.0)).collect(); (v[0], v[1], v[2], v[3]) });
    // The colour of its page's edge, the head's border colour (0–255 each).
    let edge = place.get("edge").and_then(|e| e.as_array()).map(|e| (e[0].as_f64().unwrap_or(0.0) / 255.0, e[1].as_f64().unwrap_or(0.0) / 255.0, e[2].as_f64().unwrap_or(0.0) / 255.0));
    let fill = place.get("fill").and_then(|e| e.as_array()).map(|e| (e[0].as_f64().unwrap_or(0.0) / 255.0, e[1].as_f64().unwrap_or(0.0) / 255.0, e[2].as_f64().unwrap_or(0.0) / 255.0));
    let shadow = place.get("shadow").and_then(|s| s.as_bool()).unwrap_or(false);
    let shade = place.get("shade").and_then(|c| c.as_array()).map(|rects| rects.iter().filter_map(|r| r.as_array()).filter(|r| r.len() == 5).map(|r| {
      let v: Vec<f64> = r.iter().map(|n| n.as_f64().unwrap_or(0.0)).collect();
      (v[0], v[1], v[2], v[3], v[4])
    }).collect::<Vec<_>>());
    let p = holder::Place { label: label.clone(), x, y, w, h, shown, zoom, front, alpha, clip, shows, hits, top, head, head_laid, round, round_top, grow, edge, fill, laid, shadow, shade };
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

  // The foot's (the bar that shows all the cards): whether the pointer's over it, as macOS tells a
  // window that isn't key nothing of the pointer.
  define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "Openp41geFootHover"]
    struct FootWatcher;

    impl FootWatcher {
      // Entering, the arrow, and the window's page told (`foot-hover`): what it lit under it
      // (a column's divider, a card's edge) goes out, as it never hears the pointer leave it.
      #[unsafe(method(mouseEntered:))]
      fn entered(&self, _event: &NSEvent) {
        NSCursor::arrowCursor().set();
        if let Some(app) = APP.get() { let _ = app.emit_to("main", "foot-hover", serde_json::json!({ "on": true })); }
      }
      #[unsafe(method(cursorUpdate:))]
      fn cursor(&self, _event: &NSEvent) { NSCursor::arrowCursor().set(); }
      #[unsafe(method(mouseExited:))]
      fn exited(&self, _event: &NSEvent) {
        if let Some(app) = APP.get() { let _ = app.emit_to("main", "foot-hover", serde_json::json!({ "on": false })); }
      }
    }
  );

  pub fn watch_foot(app: &tauri::AppHandle, ns_window: *mut c_void) {
    let _ = APP.set(app.clone());
    let Some(mtm) = MainThreadMarker::new() else { return };
    unsafe {
      let window: &NSWindow = &*(ns_window as *const NSWindow);
      let Some(view): Option<Retained<NSView>> = window.contentView() else { return };
      let watcher: Retained<FootWatcher> = msg_send![FootWatcher::alloc(mtm), init];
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
  /// The card's page or head a web view is, by its label.
  pub fn label_of(view: usize) -> Option<String> {
    [&PAGES, &HEADS].iter().find_map(|all| all.lock().unwrap().as_ref()?.iter().find(|(_, v)| **v == view).map(|(l, _)| l.clone()))
  }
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

  pub struct Place { pub label: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub shown: bool, pub zoom: f64, pub front: bool, pub alpha: f64, pub clip: Option<(f64, f64, f64, f64)>, pub shows: Option<Vec<(f64, f64, f64, f64)>>, pub hits: Option<Vec<(f64, f64, f64, f64)>>, pub top: f64, pub head: Option<String>, pub head_laid: f64, pub round: (f64, f64), pub round_top: f64, pub grow: (f64, f64), pub edge: Option<(f64, f64, f64)>, pub fill: Option<(f64, f64, f64)>, pub laid: Option<(f64, f64)>, pub shadow: bool,
    /// The cards in front of it that are over it, each (x, y, w, h, corner radius) in the window's
    /// points from its top left: the shadow they cast on it.
    pub shade: Option<Vec<(f64, f64, f64, f64, f64)>> }

  // Each page sits in two views of ours: a holder, what of it shows (clipped, masked, placed and
  // faded), and in that a scaler, the page's card, whose bounds are the page's own size while its
  // frame is the card's: so the page is drawn scaled, as a picture is, and never told of a new size
  // (no layout again as a card shrinks or grows). By the page's address: the size it was last laid
  // out at, and the mask last set.
  struct Held { laid: (f64, f64), mask: String, head: usize, head_laid: (f64, f64), edge: usize, fill: usize, shadow: usize, shade: usize }
  /// How far a card's shadow reaches past it.
  const SHADOW: f64 = 28.0;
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
        // Its shadow, on the cards behind it where it's over them (the user's ask, 2026-12-28): a
        // view of its own just under the holder, which clips, moved with it as the cards restack.
        // Takes no clicks.
        let shadow: Retained<Edge> = msg_send![Edge::alloc(mtm), initWithFrame: frame];
        let shadow: Retained<NSView> = Retained::into_super(shadow);
        shadow.setWantsLayer(true);
        shadow.setClipsToBounds(true);
        shadow.setHidden(true);
        parent.addSubview_positioned_relativeTo(&shadow, NSWindowOrderingMode::Below, Some(&holder));
        let shadow_ptr = &*shadow as *const NSView as usize;
        std::mem::forget(shadow); // (kept by the window's view, taken away with the holder)
        // The shadow the cards in front cast on it (the user's find, 2026-12-29: each card's own
        // shadow, drawn apart, stacked where they overlapped, dark): one shadow of them all, as
        // one shape, so it's never darker for there being more of them. Over the page and head, in
        // the holder, so cut as the card is. Takes no clicks.
        let shade: Retained<Edge> = msg_send![Edge::alloc(mtm), initWithFrame: frame];
        let shade: Retained<NSView> = Retained::into_super(shade);
        shade.setWantsLayer(true);
        shade.setHidden(true);
        holder.addSubview_positioned_relativeTo(&shade, NSWindowOrderingMode::Above, None);
        let shade_ptr = &*shade as *const NSView as usize;
        held.insert(page as usize, Held { laid: (p.w, p.h), mask: String::new(), head: &*head as *const NSView as usize, head_laid: (0.0, 0.0), edge: edge_ptr, fill: fill_ptr, shadow: shadow_ptr, shade: shade_ptr });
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
          // Its top corners round with the head's (which draws its own, see-through past them).
          use objc2_quartz_core::CACornerMask;
          layer.setCornerRadius(p.round_top);
          layer.setMaskedCorners(CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner);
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
      // Its bottom corners rounded (the holder isn't flipped: its bottom is min y). Its top ones are
      // the head's and the fill's: the holder reaches past the card there, for the focus line.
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
      let shadow: &NSView = &*(state.shadow as *const NSView);
      if p.front {
        let last = window_view.subviews().lastObject();
        if last.map_or(true, |v| !std::ptr::eq(&*v, &*holder)) {
          window_view.addSubview_positioned_relativeTo(shadow, NSWindowOrderingMode::Above, None);
          window_view.addSubview_positioned_relativeTo(&holder, NSWindowOrderingMode::Above, None);
        }
      }
      // The shadow cast on it, by the cards in front that are over it.
      {
        let shade: &NSView = &*(state.shade as *const NSView);
        let cast = p.shade.as_ref().filter(|r| !r.is_empty() && !holder.isHidden());
        shade.setHidden(cast.is_none());
        if let Some(cast) = cast {
          // (Kept above the head, which is added after it the first time.)
          if holder.subviews().lastObject().is_some_and(|v| !std::ptr::eq(&*v, shade)) { holder.addSubview_positioned_relativeTo(shade, NSWindowOrderingMode::Above, None); }
          // (On the card, head and page, its corners rounded as the card's are: the holder's top
          // corners aren't, as the head rounds its own.)
          let (cw, ch) = (p.w, p.h + p.top);
          shade.setFrame(NSRect::new(NSPoint::new(p.x - hx, hh - (p.y - hy) - p.h), NSSize::new(cw, ch)));
          if let Some(top) = shade.layer() {
            use objc2_quartz_core::CACornerMask;
            let mut corners = CACornerMask::empty();
            if p.round_top > 0.0 { corners |= CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner; }
            if p.round.0 > 0.0 { corners |= CACornerMask::LayerMinXMinYCorner; }
            if p.round.1 > 0.0 { corners |= CACornerMask::LayerMaxXMinYCorner; }
            objc2_quartz_core::CATransaction::begin();
            objc2_quartz_core::CATransaction::setDisableActions(true);
            top.setCornerRadius(p.round_top.max(p.round.0).max(p.round.1));
            top.setMaskedCorners(corners);
            top.setCornerCurve(objc2_quartz_core::kCACornerCurveContinuous);
            top.setMasksToBounds(true);
            objc2_quartz_core::CATransaction::commit();
          }
          let layer = shade.layer().map(|top| match top.sublayers().and_then(|l| l.firstObject()) {
            Some(l) => l,
            None => { let l = objc2_quartz_core::CALayer::new(); top.addSublayer(&l); l }
          });
          if let Some(layer) = layer {
            objc2_quartz_core::CATransaction::begin();
            objc2_quartz_core::CATransaction::setDisableActions(true);
            layer.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(cw, ch)));
            // (One path of them all: its shadow is the shape they make together. Its origin the
            // card's bottom left.)
            let path = objc2_core_graphics::CGMutablePath::new();
            for &(rx, ry, rw, rh, r) in cast {
              let rect = objc2_core_foundation::CGRect::new(objc2_core_foundation::CGPoint::new(rx - p.x, p.y + p.h - ry - rh), objc2_core_foundation::CGSize::new(rw, rh));
              let r = r.min(rw / 2.0).min(rh / 2.0).max(0.0);
              objc2_core_graphics::CGMutablePath::add_rounded_rect(Some(&path), std::ptr::null(), rect, r, r);
            }
            layer.setShadowPath(Some(&path));
            layer.setShadowColor(Some(&objc2_core_graphics::CGColor::new_generic_gray(0.0, 1.0)));
            // (Strong: black on a dark card barely shows.)
            layer.setShadowOpacity(0.7);
            layer.setShadowRadius(16.0);
            layer.setShadowOffset(NSSize::new(0.0, -6.0));
            objc2_quartz_core::CATransaction::commit();
          }
        }
      }
      // (Its own shadow, cast round it, isn't drawn: the cards behind draw what it casts on them.)
      if !p.shadow { let shadow: &NSView = &*(state.shadow as *const NSView); shadow.setHidden(true); }
      // The shadow: round the whole card (head and page), cut to the clip as the card is.
      if p.shadow {
        let card = (p.x, p.y - p.top, p.w, p.h + p.top);
        let (mut sx, mut sy, mut sw, mut sh) = (card.0 - SHADOW, card.1 - SHADOW, card.2 + 2.0 * SHADOW, card.3 + 2.0 * SHADOW);
        if let Some((cx, cy, cw, ch)) = p.clip {
          let (x1, y1, x2, y2) = (sx.max(cx), sy.max(cy), (sx + sw).min(cx + cw), (sy + sh).min(cy + ch));
          sx = x1; sy = y1; sw = (x2 - x1).max(0.0); sh = (y2 - y1).max(0.0);
        }
        let on = p.shadow && !holder.isHidden() && sw >= 1.0 && sh >= 1.0;
        shadow.setHidden(!on);
        if on {
          shadow.setFrame(NSRect::new(NSPoint::new(sx, flip(sy, sh)), NSSize::new(sw, sh)));
          shadow.setAlphaValue(p.alpha.clamp(0.0, 1.0));
          // (On a layer of its own in the view's: a layer cut to its bounds draws no shadow.)
          let layer = shadow.layer().map(|top| match top.sublayers().and_then(|l| l.firstObject()) {
            Some(l) => l,
            None => { let l = objc2_quartz_core::CALayer::new(); top.addSublayer(&l); l }
          });
          if let Some(layer) = layer {
            objc2_quartz_core::CATransaction::begin();
            objc2_quartz_core::CATransaction::setDisableActions(true);
            layer.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(sw, sh)));
            // (The layer's origin its bottom left.)
            let r = p.round_top.max(p.round.0).max(p.round.1).min(card.2 / 2.0).min(card.3 / 2.0);
            let rect = objc2_core_foundation::CGRect::new(objc2_core_foundation::CGPoint::new(card.0 - sx, (sy + sh) - (card.1 + card.3)), objc2_core_foundation::CGSize::new(card.2, card.3));
            let path = objc2_core_graphics::CGPath::with_rounded_rect(rect, r, r, std::ptr::null());
            layer.setShadowPath(Some(&path));
            layer.setShadowColor(Some(&objc2_core_graphics::CGColor::new_generic_gray(0.0, 1.0)));
            // (Strong: black on a dark card behind barely shows.)
            layer.setShadowOpacity(0.85);
            layer.setShadowRadius(16.0);
            layer.setShadowOffset(NSSize::new(0.0, -6.0));
            objc2_quartz_core::CATransaction::commit();
          }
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
  /// A card's menu closed by a press anywhere outside it, or by leaving the app (2026-12-18: it
  /// closed only as it lost the keys, which it hadn't always been given, so it stayed open).
  pub fn close_menu_outside(app: &tauri::AppHandle, menu: *mut c_void) {
    use block2::RcBlock;
    use objc2_app_kit::{NSEvent, NSEventMask, NSWindow};
    use std::ptr::NonNull;
    let menu = menu as usize;
    let close = { let app = app.clone(); move || {
      // SAFETY: the menu's window lasts as long as the app; both are called on the main thread.
      if unsafe { (*(menu as *const NSWindow)).isVisible() } { let _ = app.emit_to("main", "menu-close", ()); }
    } };
    let leaving = close.clone();
    let press = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
      let window: Option<Retained<NSWindow>> = unsafe { msg_send![event.as_ref(), window] };
      if window.map(|w| Retained::as_ptr(&w) as usize) != Some(menu) { close(); }
      event.as_ptr()
    });
    let left = RcBlock::new(move |_: NonNull<objc2_foundation::NSNotification>| leaving());
    unsafe {
      let monitor = NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown, &press);
      let watch = objc2_foundation::NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(objc2_app_kit::NSApplicationDidResignActiveNotification), None, None, &left);
      // Kept for the app's life.
      std::mem::forget((monitor, watch));
    }
  }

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
    // A web view told to ignore the pointer ignores the keys too (`_ignoresNonWheelEvents` is all
    // but scrolling), so what was typed in a card went nowhere while the pointer was over anything
    // else (the user's find, 2026-12-18: Find, chosen from a PDF's menu, its caret showing). So the
    // one with the keys takes them as they come; the pointer's next move sorts out the pointer again.
    let keys = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
      unsafe {
        let window: Option<Retained<NSWindow>> = msg_send![event.as_ref(), window];
        let Some(window) = window.filter(|w| Retained::as_ptr(w) as usize == main) else { return event.as_ptr() };
        let Some(web) = AnyClass::get(c"WKWebView") else { return event.as_ptr() };
        let mut view: Option<Retained<NSView>> = window.firstResponder().and_then(|r| r.downcast::<NSView>().ok());
        while let Some(v) = view {
          let is_web: bool = msg_send![&*v, isKindOfClass: web];
          if is_web {
            let ok: bool = msg_send![&*v, respondsToSelector: Sel::register(c"_setIgnoresNonWheelEvents:")];
            if ok { let _: () = msg_send![&*v, _setIgnoresNonWheelEvents: false]; }
            *UNDER.lock().unwrap() = 0;
            break;
          }
          view = v.superview();
        }
        event.as_ptr()
      }
    });
    let typed = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown | NSEventMask::KeyUp | NSEventMask::FlagsChanged, &keys) };
    // Kept for the app's life.
    std::mem::forget((monitor, typed));
  }

  // Takes the holder away with its page, before the page closes.
  pub fn remove(page: *mut c_void) {
    let mut held = HELD.lock().unwrap();
    let Some(gone) = held.get_or_insert_with(HashMap::new).remove(&(page as usize)) else { return };
    unsafe {
      // (Its shadow too, kept by the window's view.)
      let shadow = gone.shadow as *mut NSView;
      (*shadow).removeFromSuperview();
      drop(Retained::from_raw(shadow));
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
      #[cfg(target_os = "macos")]
      keys_back(&main, &window);
      let _ = window.hide();
    }
    if overlay { clear(&window, !shown); }
  }
}

/// The main window given the keys before a window of the app's that has them (a card's menu) is
/// hidden. Left to macOS to pass on as it went, what was typed next went nowhere, though the page
/// showed its caret (the user's find, 2026-12-18: Find, from a PDF's menu).
#[cfg(target_os = "macos")]
fn keys_back(main: &tauri::Window, from: &tauri::WebviewWindow) {
  let window_app = main.app_handle().clone();
  let (Ok(main), Ok(from)) = (main.ns_window(), from.ns_window()) else { return };
  let (main, from) = (main as usize, from as usize);
  let _ = window_app.run_on_main_thread(move || unsafe {
    let (main, from) = (&*(main as *const objc2_app_kit::NSWindow), &*(from as *const objc2_app_kit::NSWindow));
    if from.isKeyWindow() { main.makeKeyWindow(); }
  });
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
          let _ = handle.emit_to("main", "foot-hover", json!({ "on": false }));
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
  extension::closed(&label);
  if let Some(view) = app.get_webview(&label) {
    let _ = view.with_webview(|page| {
      #[cfg(target_os = "macos")]
      unsafe { history::forget(page.inner()); }
      holder::remove(page.inner());
    });
    let head = label.clone();
    let _ = app.run_on_main_thread(move || holder::forget_head(&head));
    let _ = view.close();
  }
}

#[tauri::command]
fn view_focus(app: tauri::AppHandle, label: String, again: Option<bool>) {
  let Some(view) = app.get_webview(&label) else { return };
  // (`again`: let go of first, so typing is set up afresh even if macOS thinks it has it already.)
  #[cfg(target_os = "macos")]
  if again == Some(true) {
    if let Ok(ns) = view.window().ns_window() {
      let ns = ns as usize;
      let _ = app.run_on_main_thread(move || unsafe { (*(ns as *const objc2_app_kit::NSWindow)).makeFirstResponder(None); });
    }
  }
  let _ = view.set_focus();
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

/// Where the app's data is kept on this Mac (a development build's apart, so it never touches the
/// installed copy's): its own, the tabs and their pages' snapshots, and its spaces' (`space_dir`).
fn store_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
  let dir = app.path().app_data_dir().ok()?;
  Some(if cfg!(debug_assertions) { dir.join("Development") } else { dir })
}
/// The space's folder, where everything the user keeps is: the Local space's, the only one yet
/// (space.rs).
fn space_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> { store_dir(app).map(|d| space::local_dir(&d)) }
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
/// A tab's right-click menu, on its tab (but a topic's): Save as, a submenu of the types it can be
/// made one of (the user's choice, 2026-12-29: a Playground saved as a tab of a type the user made;
/// Convert to before, 2026-12-19), its own (`kind`) left out; and Delete Tab…, which asks first.
/// `x`, `y`: where, in the window's points.
#[tauri::command]
fn tab_menu(app: tauri::AppHandle, tab: String, x: f64, y: f64, kind: Option<String>) -> Result<(), String> {
  use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
  if !plain_key(&tab) { return Err("bad tab".into()); }
  let kind = kind.unwrap_or_else(|| tabs::PLAYGROUND.into());
  let mut items = Vec::new();
  for t in tabs::tab_types(app.clone()).into_iter().filter(|t| t["id"] != tabs::PLAYGROUND && t["id"] != kind.as_str()) {
    let (id, name) = (t["id"].as_str().unwrap_or(""), t["name"].as_str().unwrap_or("Tab"));
    // (A topic's tab is known by its key, so one's made as it was: topic.rs.)
    let menu_id = if id == "topic" { format!("convert-topic:{tab}") } else { format!("tab-type:{tab}:{id}") };
    items.push(MenuItem::with_id(&app, menu_id, name, true, None::<&str>).map_err(|e| e.to_string())?);
  }
  if items.is_empty() { items.push(MenuItem::with_id(&app, "tab-type-none", "No other types yet: make one in Settings", false, None::<&str>).map_err(|e| e.to_string())?); }
  let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>).collect();
  let to = Submenu::with_items(&app, "Save as", true, &refs).map_err(|e| e.to_string())?;
  let gap = PredefinedMenuItem::separator(&app).map_err(|e| e.to_string())?;
  let delete = MenuItem::with_id(&app, format!("tab-delete:{tab}"), "Delete Tab…", true, None::<&str>).map_err(|e| e.to_string())?;
  let link = MenuItem::with_id(&app, format!("tab-link:{tab}"), "Copy Link", true, None::<&str>).map_err(|e| e.to_string())?;
  // (A topic's: its link alone. It's known by its key, so it stays a topic; it's deleted from Home.)
  if kind == "topic" { let menu = Menu::with_items(&app, &[&link]).map_err(|e| e.to_string())?; return app.get_window("main").ok_or("no window")?.popup_menu_at(&menu, LogicalPosition::new(x, y)).map_err(|e| e.to_string()); }
  let menu = Menu::with_items(&app, &[&to, &link, &gap, &delete]).map_err(|e| e.to_string())?;
  let window = app.get_window("main").ok_or("no window")?;
  window.popup_menu_at(&menu, LogicalPosition::new(x, y)).map_err(|e| e.to_string())
}
/// New Tab's menu (Home's, and the tab bar's + right-clicked): a tab of each type there is, the
/// Playground first (the user's choice, 2026-12-29). `x`, `y`: where, in the window's points.
#[tauri::command]
fn new_tab_menu(app: tauri::AppHandle, x: f64, y: f64) -> Result<(), String> {
  use tauri::menu::{Menu, MenuItem};
  let mut items = Vec::new();
  for t in tabs::tab_types(app.clone()) {
    items.push(MenuItem::with_id(&app, format!("new-tab:{}", t["id"].as_str().unwrap_or("")), t["name"].as_str().unwrap_or("Tab"), true, None::<&str>).map_err(|e| e.to_string())?);
  }
  let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>).collect();
  let menu = Menu::with_items(&app, &refs).map_err(|e| e.to_string())?;
  let window = app.get_window("main").ok_or("no window")?;
  window.popup_menu_at(&menu, LogicalPosition::new(x, y)).map_err(|e| e.to_string())
}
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
// the new version opens next time. The track is chosen in Settings (settings.html:
// `update_track`, `set_update_track`, `update_go_back`), kept in the app's config folder; until one
// is chosen, a copy is on its own version's track (a Dev release's on Dev). Moving
// to a track whose version is older than this one's, the user is offered it; refused, they stay
// on this one until that track passes it, and can go back later. Only a released copy updates (a
// development build has no app to replace).

const TRACKS: [&str; 3] = ["stable", "beta", "dev"];

fn track_file(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
  // (A development build's apart from the installed copy's, as its data is.)
  app.path().app_config_dir().ok().map(|d| if cfg!(debug_assertions) { d.join("Development") } else { d }.join("update-track"))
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

/// The track and this copy's version (for Settings), and with `look`, the track's version if it's
/// older than this one, to go back to.
#[tauri::command]
async fn update_track(app: tauri::AppHandle, look: bool) -> Value {
  let track = update_track_of(&app);
  let current = app.package_info().version.clone();
  let mut older = None;
  if look {
    if let Ok(updater) = updater_for(&app, &track, true) {
      let there = updater.check().await.ok().flatten().map(|u| u.version);
      older = there.filter(|v| semver::Version::parse(v).is_ok_and(|v| rank(&v) < rank(&current)));
    }
  }
  json!({ "track": track, "version": current.to_string(), "older": older, "development": cfg!(debug_assertions), "ready": UPDATE_READY.lock().unwrap().clone() })
}

/// Check for Updates… (Settings).
#[tauri::command]
fn update_check(app: tauri::AppHandle) { check_for_updates(&app); }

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
  let urls: Vec<String> = urls.into_iter().filter(|u| u.starts_with("http://") || u.starts_with("https://") || is_card_link(u)).collect();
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

/// A link to one of the user's own cards, `openp41ge://card/<id>` (plans/2026-12-19-cards-schemas-topics.md):
/// opened by the bar's page, never loaded in a view.
fn is_card_link(url: &str) -> bool { url.get(..10).is_some_and(|s| s.eq_ignore_ascii_case("openp41ge:")) }
/// Where each card's page is, for whose a link is as it's followed.
static PAGES_AT: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
/// One followed in a card's page. From a page of ours it opens; a site could follow one by itself,
/// so there the user's asked (`site`), once, and if they say no that page isn't heard again.
static ASKED: Mutex<Option<(String, String)>> = Mutex::new(None); // (the card and page asked for, or refused, last)
fn card_link(app: &tauri::AppHandle, label: &str, url: String) {
  let at = PAGES_AT.lock().unwrap().as_ref().and_then(|all| all.get(label).cloned()).unwrap_or_default();
  if at.starts_with("tauri://") { let _ = app.emit_to("main", "card-link", json!({ "url": url })); return; }
  let site = Url::parse(&at).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| "This page".into());
  let this = Some((label.to_string(), at));
  let mut asked = ASKED.lock().unwrap();
  if *asked == this { return; }
  *asked = this;
  let _ = app.emit_to("main", "card-link", json!({ "url": url, "site": site }));
}
/// Asks whether a site may open one.
#[tauri::command]
fn card_link_ask(site: String) -> bool {
  use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn};
  use objc2_foundation::{MainThreadMarker, NSString};
  let Some(mtm) = MainThreadMarker::new() else { return false };
  let alert = NSAlert::new(mtm);
  alert.setMessageText(&NSString::from_str(&format!("{site} wants to open one of your cards")));
  alert.setInformativeText(&NSString::from_str("It can’t see what’s in it."));
  alert.addButtonWithTitle(&NSString::from_str("Open"));
  alert.addButtonWithTitle(&NSString::from_str("Don’t Open"));
  let yes = alert.runModal() == NSAlertFirstButtonReturn;
  if yes { *ASKED.lock().unwrap() = None; }
  yes
}
/// A link to a card that isn't there any more, or to nothing.
#[tauri::command]
fn card_link_gone(app: tauri::AppHandle) { tell(&app, "That card isn’t here any more".into(), "It may have been deleted, or the link may be from another Mac: links to cards only work on the one they were made on.".into()); }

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

/// The kinds of new card, as the menus name them.
/// (Every installed extension's, by its name, among the app's own.)
fn new_cards() -> Vec<(String, String)> {
  let own = |k: &str, n: &str| (k.to_string(), n.to_string());
  let mut all = vec![own("web", "Web"), own("pdf", "PDF"), own("note", "Markdown"), own("table", "Table")];
  // (Not the maker's, made in the Extensions tab, never a card of its own: maker.rs.)
  all.extend(extension::installed().iter().filter(|e| e.id != maker::ID).filter_map(|e| Some((e.manifest["data"]["kind"].as_str()?.to_string(), e.manifest["name"].as_str()?.to_string()))));
  all.extend([own("code", "Code"), own("thread", "Thread")]);
  all
}

/// The app's menu: its own Close Card (⌘W), which the bar's page does (a card, then its tab, then
/// asking to quit), and Quit (⌘Q), which asks first; the standard Edit items, for typing in pages.
/// The app's menu made again, on the main thread.
pub fn menu_again(app: &tauri::AppHandle) { let a = app.clone(); let _ = app.run_on_main_thread(move || { let _ = make_menu(&a, false); }); }
/// (Made again as an extension's installed or removed, its New … Card with it: `menu_again`.)
fn make_menu(app: &tauri::AppHandle, first: bool) -> tauri::Result<()> {
  use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
  let new_tab = MenuItem::with_id(app, "new-tab", "New Tab", true, Some("CmdOrCtrl+T"))?;
  let close = MenuItem::with_id(app, "close-card", "Close Card", true, Some("CmdOrCtrl+W"))?;
  let quit = MenuItem::with_id(app, "quit", format!("Quit {NAME}"), true, Some("CmdOrCtrl+Q"))?;
  let settings = MenuItem::with_id(app, "settings", "Settings…", true, Some("CmdOrCtrl+,"))?;
  // (The store's tab, named by its storefront: extension.rs.)
  // (The Stores tab, each storefront opened from it in a tab of its own: bar.html.)
  let store = MenuItem::with_id(app, "store", "Stores", true, None::<&str>)?;
  // (The Extensions tab, where the person's AI makes them: maker.rs.)
  let made = MenuItem::with_id(app, "extensions", "Extensions", true, None::<&str>)?;
  let updates = MenuItem::with_id(app, "check-updates", "Check for Updates…", true, None::<&str>)?;
  let sep = || PredefinedMenuItem::separator(app);
  let about = tauri::menu::AboutMetadata { name: Some(NAME.into()), ..Default::default() };
  let app_menu = Submenu::with_items(app, NAME, true, &[
    &PredefinedMenuItem::about(app, Some(&format!("About {NAME}")), Some(about))?, &updates, &sep()?, &settings, &store, &made, &sep()?,
    &PredefinedMenuItem::hide(app, Some(&format!("Hide {NAME}")))?, &PredefinedMenuItem::hide_others(app, None)?, &PredefinedMenuItem::show_all(app, None)?, &sep()?,
    &quit,
  ])?;
  // (New Card… brings up the three, to drag one out; the others open one: the user's choice, 2026-12-19.)
  let new_card = MenuItem::with_id(app, "new-card", "New Card…", true, Some("CmdOrCtrl+N"))?;
  let kinds: Vec<MenuItem<tauri::Wry>> = new_cards().iter().map(|(kind, name)| MenuItem::with_id(app, format!("new-card-{kind}"), format!("New {name} Card"), true, None::<&str>)).collect::<Result<_, _>>()?;
  let (top, bottom) = (sep()?, sep()?);
  let mut items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = vec![&new_tab, &top, &new_card];
  items.extend(kinds.iter().map(|k| k as &dyn tauri::menu::IsMenuItem<tauri::Wry>));
  items.extend([&bottom as &dyn tauri::menu::IsMenuItem<tauri::Wry>, &close]);
  let file = Submenu::with_items(app, "File", true, &items)?;
  let edit = Submenu::with_items(app, "Edit", true, &[
    &PredefinedMenuItem::undo(app, None)?, &PredefinedMenuItem::redo(app, None)?, &sep()?,
    &PredefinedMenuItem::cut(app, None)?, &PredefinedMenuItem::copy(app, None)?, &PredefinedMenuItem::paste(app, None)?, &PredefinedMenuItem::select_all(app, None)?,
  ])?;
  // (The shortcut as Safari's Show Tab Overview: the user's choice, 2026-12-19.)
  let spread = MenuItem::with_id(app, "spread", "Show All Cards", true, Some("CmdOrCtrl+Shift+Backslash"))?;
  let window = Submenu::with_items(app, "Window", true, &[&PredefinedMenuItem::minimize(app, None)?, &sep()?, &spread])?;
  app.set_menu(Menu::with_items(app, &[&app_menu, &file, &edit, &window])?)?;
  if !first { return Ok(()); }
  app.on_menu_event(|app, event| match event.id().as_ref() {
    "close-card" => { let _ = app.emit_to("main", "close-card", ()); }
    "new-tab" => { let _ = app.emit_to("main", "new-tab", ()); }
    "spread" => { let _ = app.emit_to("main", "spread-toggle", ()); }
    "new-card" => { let _ = app.emit_to("main", "new-card", ()); }
    id if id.starts_with("new-card-") => { let _ = app.emit_to("main", "new-card", json!({ "type": &id["new-card-".len()..] })); }
    "quit" => ask_quit(app.clone()),
    "settings" => { let _ = app.emit_to("main", "settings-open", ()); }
    "store" => { let _ = app.emit_to("main", "stores-open", ()); }
    "extensions" => { let _ = app.emit_to("main", "extensions-open", ()); }
    "check-updates" => check_for_updates(app),
    id if id.starts_with("convert-topic:") => { let _ = app.emit_to("main", "tab-convert", json!({ "tab": &id["convert-topic:".len()..], "to": "topic" })); }
    id if id.starts_with("tab-type:") => { if let Some((tab, to)) = id["tab-type:".len()..].split_once(':') { let _ = app.emit_to("main", "tab-convert", json!({ "tab": tab, "to": to })); } }
    id if id.starts_with("new-tab:") => { let _ = app.emit_to("main", "new-tab-of", json!({ "type": &id["new-tab:".len()..] })); }
    id if id.starts_with("tab-link:") => { let _ = app.emit_to("main", "tab-link-copy", json!({ "tab": &id["tab-link:".len()..] })); }
    id if id.starts_with("tab-delete:") => { let _ = app.emit_to("main", "tab-delete-ask", json!({ "tab": &id["tab-delete:".len()..] })); }
    _ => {}
  });
  Ok(())
}

fn main() {
  // `openp41ge mcp`: a relay for an agent outside the app, to the app running (agent.rs).
  if std::env::args().nth(1).as_deref() == Some("mcp") { return agent::relay(); }
  tauri::Builder::default()
    .plugin(tauri_plugin_updater::Builder::new().build())
    // Extensions' pages (extension.rs), each from an address of its own.
    .register_uri_scheme_protocol(extension::SCHEME, |ctx, request| extension::serve(ctx.app_handle(), &request))
    .invoke_handler(tauri::generate_handler![threads::ais, threads::threads_list, threads::thread_title, card_link_ask, card_link_gone, tabs::tabs_kept, tabs::tab_keep, tabs::tab_retype, tabs::tab_rename, tabs::tab_delete, tabs::tab_types, tabs::tab_type_save, tabs::tab_type_delete, tabs::tab_type_counts, tabs::ask_sure, tabs::ask_choice, tabs::card_move, tabs::thread_home, tabs::card_copy, new_tab_menu, extension::extensions, storefront::storefront, storefront::storefronts, storefront::storefront_add, storefront::storefront_refresh, storefront::storefront_remove, storefront::storefront_readdress, maker::extension_share, maker::extension_builds, maker::extension_build_restore, maker::extension_build_remove, storefront::store_page, storefront::extension_install, storefront::extension_remove, extension::store_welcome, extension::store_welcomed, extension::extension_call, extension::extension_listen, extension_tell, manager::thread_cards, manager::thread_tab, manager::thread_tab_ai, manager::thread_get, manager::thread_send, manager::thread_retry, manager::thread_stop, manager::thread_cancel, manager::thread_delete, manager::threads_about, manager::thread_offer_take, manager::thread_repo_decide, manager::thread_record, reading::card_answer, agent::agent_answer, connect::agents_list, connect::agent_connect, suggest::suggestions, suggest::suggestions_with, suggest::suggestions_open, suggest::threads_stand, suggest::suggestion_decide, links_ready, open_link, update_restart, update_track, set_update_track, update_go_back, update_check, ask_quit, doc_bytes, doc_info, library::library, library::library_change, library::note_read, library::table_read, code::code_read, code::code_draft, code::code_levels, code::code_cards, repo::repos, repo::repo_again, repo::repo_branches, repo::repo_commits, repo::repo_latest, tidy::tidy_state, tidy::tidy_forget, tidy::tidy_history, library::table_by_hand, topic::topics, topic::topic_make, topic::topic_take, topic::topic_keep, topic::topic_delete, tab_menu, web_cards, log, demo, handles_place, view_open, views_place, view_close, view_focus, view_go, view_history, head_attach, window_radius, window_zoom_info, window_minimize, site_icon, pointer_at, session_save, session_load, snapshot_take, snapshot_read, snapshots_drop, view_zoom, window_focus])
    // openp41ge has one window: closing it (its close button) quits, rather than leaving it running
    // unseen. (⌘W closes a card: see make_menu.)
    .on_window_event(|window, event| {
      if window.label() == "main" && matches!(event, tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed) { window.app_handle().exit(0); }
    })
    .setup(|app| {
      extension::ready(app.handle());
      let main = app.get_webview_window("main").expect("the main window, before it holds other views");
      let _ = holder::APP.set(app.handle().clone());
      let _ = main.set_title(NAME);
      #[cfg(target_os = "macos")]
      if cfg!(debug_assertions) {
        // The menu bar's bold name and the Dock's are the process's (an unbundled build has no
        // bundle to name it).
        objc2_foundation::NSProcessInfo::processInfo().setProcessName(&objc2_foundation::NSString::from_str(NAME));
      }
      make_menu(app.handle(), true)?;
      #[cfg(target_os = "macos")]
      if let Some(view) = app.get_webview("main") {
        let app = app.handle().clone();
        let _ = view.with_webview(move |page| unsafe { files::take(&app, page.inner()) });
      }
      // The fonts that stand in for a document's own: the reader's, among the interface's files.
      let assets = app.asset_resolver();
      openp41ge_convert::use_bundled(move |file| assets.get(format!("reader/fonts/{file}")).map(|a| a.bytes));
      watch_updates(app.handle());
      { let app = app.handle().clone(); std::thread::spawn(move || threads::end_left_behind(&app)); }
      // (Housekeeping: what nothing kept needs, cleared, the user's choice, 2026-12-23.)
      tidy::start(app.handle().clone());
      watch_spaces(app.handle());
      // (Agents outside the app, such as a Claude Code session, the user allowing each: agent.rs.)
      agent::listen(app.handle());
      // (And the agents connected to it, following it if it's moved: connect.rs.)
      connect::follow(app.handle());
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
      #[cfg(target_os = "macos")]
      swipe::watch();
      // The foot: a thin bar in the gap under the cards, centred, showing them all at once, and the new cards (foot.html).
      tauri::WebviewWindowBuilder::new(app, "foot", WebviewUrl::App("foot.html".into()))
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
        .inner_size(150.0, 14.0)
        .build()?;
      let foot = app.get_webview_window("foot").expect("the foot just made");
      transient(&foot);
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
      if let Some(menu) = app.get_webview_window("menu") {
        transient(&menu);
        #[cfg(target_os = "macos")]
        if let Ok(ns) = menu.ns_window() {
          holder::close_menu_outside(app.handle(), ns);
          // Let go of by the main window until it's opened (`handles_place` attaches it then): macOS
          // shows a window's attached ones with it, and this one, clear, then lay over the cards in
          // the middle of the screen, taking every press there (the user's find, 2026-12-19). It was
          // hidden once its page was ready, but the bar's page could miss being told.
          if let Ok(main) = main.ns_window() {
            let (main, menu) = unsafe { (&*(main as *const objc2_app_kit::NSWindow), &*(ns as *const objc2_app_kit::NSWindow)) };
            main.removeChildWindow(menu);
            menu.orderOut(None);
          }
        }
      }
      if let Ok(ns_window) = foot.ns_window() { hover::watch_foot(app.handle(), ns_window); }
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
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(what) = js.strip_prefix("menu ").map(String::from) {
            if let Some(ns) = handle.get_window("main").and_then(|w| w.ns_window().ok()).map(|ns| ns as usize) {
              let _ = handle.run_on_main_thread(move || unsafe { menus::probe(ns, &what) });
            }
            continue;
          }
          // (`answer <n>`: the box that's up says what it says, and its nth button is chosen.)
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(n) = js.strip_prefix("answer ").and_then(|n| n.trim().parse::<usize>().ok()) {
            // (On the main queue, which a box's own loop still runs, as it doesn't the app's.)
            dispatch2::DispatchQueue::main().exec_async(move || unsafe {
              let app = objc2_app_kit::NSApplication::sharedApplication(objc2_foundation::MainThreadMarker::new_unchecked());
              let Some(window) = app.modalWindow() else { eprintln!("eval drag: no box"); return };
              fn all(view: &objc2_app_kit::NSView, into: &mut Vec<objc2::rc::Retained<objc2_app_kit::NSView>>) { for v in view.subviews() { into.push(v.clone()); all(&v, into); } }
              let mut views = Vec::new();
              if let Some(v) = window.contentView() { all(&v, &mut views); }
              let words: Vec<String> = views.iter().filter_map(|v| v.downcast_ref::<objc2_app_kit::NSTextField>()).map(|t| t.stringValue().to_string()).collect();
              let buttons: Vec<_> = views.iter().filter_map(|v| v.downcast_ref::<objc2_app_kit::NSButton>()).filter(|b| !b.title().is_empty()).collect();
              eprintln!("eval drag: box {words:?} {:?}", buttons.iter().map(|b| b.title().to_string()).collect::<Vec<_>>());
              // (The first is the one Return chooses, whatever order they're drawn in.)
              if n >= 1 && n <= buttons.len() {
                app.stopModalWithCode(999 + n as isize);
                // (It only looks whether it's to stop as an event comes.)
                use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
                if let Some(e) = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(NSEventType::ApplicationDefined, objc2_foundation::NSPoint::new(0.0, 0.0), NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0) { app.postEvent_atStart(&e, true); }
              }
            });
            continue;
          }
          // (`tools`: every tool the AI could be told, as an agent outside is. `call <tab> <name> <JSON>`:
          // one called in a tab as the AI calls it, its answer printed.)
          if js.trim() == "tools" {
            let app = handle.clone();
            std::thread::spawn(move || { reading::Desk::new(&app, "", reading::Who { thread: String::new(), ai: String::new(), run: String::new() }, None); eprintln!("eval tools: {}", serde_json::to_string(&reading::Desk::every_tool().tools()).unwrap_or_default()); });
            continue;
          }
          // (`tools <tab>`: the names of the tools a tab offers, as an agent working in it is offered them.)
          if let Some(tab) = js.strip_prefix("tools ").map(|t| t.trim().to_string()) {
            let app = handle.clone();
            std::thread::spawn(move || { let (desk, _) = reading::Desk::new(&app, &tab, reading::Who { thread: String::new(), ai: String::new(), run: String::new() }, None); eprintln!("eval tools {tab}: {}", desk.tools().iter().filter_map(|t| t["name"].as_str().map(String::from)).collect::<Vec<_>>().join(",")); });
            continue;
          }
          // (`calls <tab> [[name, {…}], …]`: several, in order, as one thread would, so a change can
          // follow its read.)
          if let Some((tab, rest)) = js.strip_prefix("calls ").and_then(|t| t.trim().split_once(' ')) {
            let (tab, rest, app) = (tab.to_string(), rest.to_string(), handle.clone());
            std::thread::spawn(move || {
              let desk = reading::Desk::new(&app, &tab, reading::Who { thread: String::new(), ai: String::new(), run: String::new() }, None).0;
              for c in serde_json::from_str::<Value>(&rest).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default() {
                let said = desk.call(&app, c[0].as_str().unwrap_or(""), &c[1]);
                eprintln!("eval calls {}: {}", c[0], match said { Ok((parts, _)) => parts.iter().map(|p| match p { threads::Part::Text(t) => t.chars().take(300).collect(), _ => "(a picture)".into() }).collect::<Vec<String>>().join(" "), Err(e) => format!("refused: {e}") });
              }
            });
            continue;
          }
          if let Some((tab, rest)) = js.strip_prefix("call ").and_then(|t| t.trim().split_once(' ')) {
            let (tab, rest, app) = (tab.to_string(), rest.to_string(), handle.clone());
            std::thread::spawn(move || {
              let (name, given) = rest.split_once(' ').unwrap_or((rest.as_str(), "{}"));
              // (`<tab>:<thread>`, as a thread of the tab calls it.)
              let (tab, thread) = tab.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((tab.clone(), String::new()));
              let desk = reading::Desk::new(&app, &tab, reading::Who { thread, ai: String::new(), run: String::new() }, None).0;
              let said = desk.call(&app, name, &serde_json::from_str(given).unwrap_or(Value::Null));
              eprintln!("eval call: {}", match said { Ok((parts, shown)) => format!("{} | {}", parts.iter().map(|p| match p { threads::Part::Text(t) => t.clone(), _ => "(a picture)".into() }).collect::<Vec<_>>().join(" "), shown.map(|v| v.to_string()).unwrap_or_default()), Err(e) => format!("refused: {e}") });
            });
            continue;
          }
          // (`tool <kind> <name> <JSON list of what it's given>`: an extension's tool run, as the AI's
          // tools run it, on a thread of its own.)
          if let Some((kind, rest)) = js.strip_prefix("tool ").and_then(|t| t.trim().split_once(' ')) {
            let (kind, rest, app) = (kind.to_string(), rest.to_string(), handle.clone());
            std::thread::spawn(move || {
              let (name, given) = rest.split_once(' ').unwrap_or((rest.as_str(), "[]"));
              let input: Vec<Value> = serde_json::from_str(given).unwrap_or_default();
              let started = std::time::Instant::now();
              eprintln!("eval tool: {} in {:?}", match extension::run_for(&app, &kind, name, input) { Ok(v) => v.to_string(), Err(e) => format!("refused: {e}") }, started.elapsed());
            });
            continue;
          }
          // (`draft <html file> <pdf file>`: a draft's HTML made into a PDF, as the AI's is.)
          if let Some((from, to)) = js.strip_prefix("draft ").and_then(|f| f.trim().split_once(' ')) {
            eprintln!("eval drag: draft {:?}", fs::read_to_string(from).map_err(|e| e.to_string()).and_then(|html| render::pdf(&handle, &html, "Draft", (595.28, 841.89))).and_then(|pdf| fs::write(to, pdf).map_err(|e| e.to_string())));
            continue;
          }
          // (`screen <file>`: the app's own window as it is on the screen, which macOS lets an app see.
          // A view's snapshot draws its page again, so it can't show one left out of date.)
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(to) = js.strip_prefix("screen ").map(|f| f.trim().to_string()) {
            if let Some(ns) = handle.get_window(label).and_then(|w| w.ns_window().ok()).map(|ns| ns as usize) {
              let _ = handle.run_on_main_thread(move || eprintln!("eval drag: screen {}", unsafe { on_screen(ns, &to) }));
            }
            continue;
          }
          // (`click <window> <x> <y> [<x> <y>]`: pressed there, dragged to the second if given, let go.)
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(what) = js.strip_prefix("click ").map(String::from) {
            let name = what.split_whitespace().next().unwrap_or("main").to_string();
            if let Some(ns) = handle.get_window(&name).and_then(|w| w.ns_window().ok()).map(|ns| ns as usize) {
              let _ = handle.run_on_main_thread(move || eprintln!("eval drag: {}", unsafe { menus::clicked(ns, &what) }));
            }
            continue;
          }
          // (`type <words>`: typed as by hand, to whichever of the app's windows has the keys.)
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(what) = js.strip_prefix("type ").map(String::from) {
            let _ = handle.run_on_main_thread(move || eprintln!("eval drag: typed, {}", unsafe { menus::typed(&what) }));
            continue;
          }
          // (`scroll <x> <y> <dy>`: two fingers moved up or down at a place in a page, in its own points
          // from its top left, as macOS gives them, so it bounces at its ends as it would.)
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(what) = js.strip_prefix("scroll ").map(String::from) {
            let n: Vec<f64> = what.split_whitespace().filter_map(|v| v.parse().ok()).collect();
            let (Some(page), &[x, y, dy]) = (holder::page_of(label), n.as_slice()) else { eprintln!("eval drag: no page"); continue };
            for i in 0..20 {
              let _ = handle.run_on_main_thread(move || unsafe { scrolled(page, x, y, dy / 20.0, match i { 0 => 1, 19 => 4, _ => 2 }) });
              std::thread::sleep(std::time::Duration::from_millis(16));
            }
            continue;
          }
          // (`swipe <dx> <dy> <selector>`: two fingers swiped over a web card's page, and let go.)
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(what) = js.strip_prefix("swipe ").map(String::from) {
            let parts: Vec<&str> = what.trim().splitn(3, ' ').collect();
            let n = |i: usize| parts.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let (dx, dy, on) = (n(0) / 20.0, n(1) / 20.0, json!(parts.get(2).copied().unwrap_or("body")).to_string());
            let (Some(view), Some(page)) = (handle.get_webview(label), holder::page_of(label)) else { eprintln!("eval drag: no page"); continue };
            for i in 0..22 {
              let _ = view.eval(format!("document.querySelector({on}).dispatchEvent(new WheelEvent('wheel', {{ deltaX: {}, deltaY: {}, bubbles: true, cancelable: true, composed: true }}))", -dx, -dy));
              let _ = handle.run_on_main_thread(move || {
                if i == 21 { eprintln!("eval drag: {}", swipe::look("/tmp/openp41ge-swipe.png")); }
                let passed = swipe::fake(page, dx, dy, if i == 0 { 0 } else if i == 21 { 2 } else { 1 });
                if i == 20 { eprintln!("eval drag: the page gets it: {passed}"); }
              });
              std::thread::sleep(std::time::Duration::from_millis(16));
            }
            continue;
          }
          #[cfg(all(target_os = "macos", debug_assertions))]
          if let Some(what) = js.strip_prefix("drag ").map(|w| w.trim().to_string()) {
            if let Some(ns) = handle.get_window("main").and_then(|w| w.ns_window().ok()).map(|ns| ns as usize) {
              let _ = handle.run_on_main_thread(move || eprintln!("eval drag: {}", unsafe { files::fake(ns, &what) }));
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
      if let tauri::RunEvent::Exit = event { threads::end_all(); }
      // A development build's Dock icon: the icon with black and yellow tape across it and a
      // traffic cone in the middle (the user's choice, 2026-12-14; icons/icon-dev.png, written by
      // scripts/make-icon.mjs), so it's told apart from the installed copy at a glance. Set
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
  use super::{address_in, address_shown, rank};
  fn v(s: &str) -> semver::Version { semver::Version::parse(s).unwrap() }
  #[test]
  fn addresses_in_highlighted_words() {
    for (text, url) in [
      ("example.com", "https://example.com/"), ("  www.Example.co.uk. ", "https://www.example.co.uk/"), ("(news.site.org/a?b=1),", "https://news.site.org/a?b=1"),
      ("http://a.com/x.pdf", "http://a.com/x.pdf"), ("a.com/letter.pdf", "https://a.com/letter.pdf"), ("example.com:8080/x", "https://example.com:8080/x"),
      ("https://a.com/one-\n  two/three", "https://a.com/one-two/three"), ("“münchen.de”", "https://xn--mnchen-3ya.de/"),
    ] { assert_eq!(address_in(text).as_deref(), Some(url), "{text}"); }
    for text in ["", "hello", "two words.com", "me@example.com", "letter.docx", "e.g.", "v1.2", "3.14", "a..com", "https://a.com\nNext", "javascript:alert(1)", "file:///etc/hosts", "https://"] {
      assert_eq!(address_in(text), None, "{text}");
    }
    assert_eq!(address_shown("https://www.example.com/"), "example.com");
  }
  #[test]
  fn tracks_rank_dev_then_beta_then_stable() {
    let order = ["0.34.0", "0.35.0-dev.1", "0.35.0-dev.3", "0.35.0-beta.1", "0.35.0-beta.2", "0.35.0", "0.35.1-dev.1", "0.36.0"];
    for pair in order.windows(2) { assert!(rank(&v(pair[0])) < rank(&v(pair[1])), "{} < {}", pair[0], pair[1]); }
    assert!(rank(&v("0.35.0-dev.10")) > rank(&v("0.35.0-dev.9")));
  }
}
