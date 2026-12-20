//! A draft's HTML, written by the AI, made into a PDF by macOS's own WebKit (tried 2026-12-19, see
//! plans/2026-12-18-threads.md): printed from a web view in a window never shown. Its page runs no
//! scripts and reaches nothing, on this Mac or off it: only what's in the HTML itself is drawn.

/// A page's size, and its margins' width, left and right together: points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper { pub w: f64, pub h: f64, pub sides: f64 }
const A4: (f64, f64) = (595.28, 841.89);
const LETTER: (f64, f64) = (612.0, 792.0);

/// A length in points, if it's a plain one.
fn length(text: &str) -> Option<f64> {
  let text = text.trim();
  let at = text.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(text.len());
  let n: f64 = text[..at].parse().ok()?;
  Some(n * match &text[at..] { "" if n == 0.0 => 0.0, "pt" => 1.0, "px" => 0.75, "in" => 72.0, "cm" => 72.0 / 2.54, "mm" => 7.2 / 2.54, "pc" => 12.0, "q" => 1.8 / 2.54, _ => return None })
}
/// What the HTML's `@page` says of its paper (WebKit reads its margins, but not its size), or None
/// if it has none. Only a rule for every page counts, not `@page :first`.
fn paper(html: &str, usual: (f64, f64)) -> Option<Paper> {
  let mut low = html.to_ascii_lowercase();
  while let Some(a) = low.find("/*") { let b = low[a..].find("*/").map_or(low.len(), |b| a + b + 2); low.replace_range(a..b, " "); }
  let (mut found, mut size, mut sides) = (false, usual, [0.0, 0.0]);
  for rule in low.split("@page").skip(1) {
    let Some((before, rest)) = rule.split_once('{') else { continue };
    if !before.trim().is_empty() { continue; }
    found = true;
    // (Up to its end, or the first rule inside it, such as `@bottom-center`.)
    for one in rest.split(['}', '@']).next().unwrap_or("").split(';') {
      let Some((name, value)) = one.split_once(':') else { continue };
      let words: Vec<&str> = value.split_whitespace().filter(|w| *w != "!important").collect();
      let lengths: Vec<f64> = words.iter().filter_map(|w| length(w)).collect();
      match name.trim() {
        "size" => {
          for w in &words { match *w { "a3" => size = (841.89, 1190.55), "a4" => size = A4, "a5" => size = (419.53, 595.28), "letter" => size = LETTER, "legal" => size = (612.0, 1008.0), _ => {} } }
          match lengths[..] { [w, h, ..] => size = (w, h), [w] => size = (w, w), [] => {} }
          let (short, long) = (size.0.min(size.1), size.0.max(size.1));
          if words.contains(&"landscape") { size = (long, short); } else if words.contains(&"portrait") { size = (short, long); }
        }
        "margin" => sides = match lengths[..] { [all] => [all, all], [_, x] | [_, x, _] => [x, x], [_, r, _, l, ..] => [l, r], [] => sides },
        "margin-left" => sides[0] = lengths.first().copied().unwrap_or(sides[0]),
        "margin-right" => sides[1] = lengths.first().copied().unwrap_or(sides[1]),
        _ => {}
      }
    }
  }
  // (A size no page could be is a mistake: the usual one, rather than a page nobody can open.)
  if !(72.0..=7200.0).contains(&size.0) || !(72.0..=7200.0).contains(&size.1) { size = usual; }
  let sides = (sides[0] + sides[1]).clamp(0.0, size.0 - 36.0);
  found.then_some(Paper { w: size.0, h: size.1, sides })
}

/// The HTML as it's printed, and on what: its paper said if it wasn't; nothing from outside it let
/// in; and laid out at its true size, as WebKit prints a page with margins 6.7% too big unless it's
/// at least as wide as its paper has room for.
fn made_ready(html: &str, title: &str, usual: (f64, f64)) -> (String, Paper) {
  let (said, page) = match paper(html, usual) { Some(p) => (p, String::new()), None => (Paper { w: usual.0, h: usual.1, sides: 2.0 * 51.0 }, format!("@page{{size:{}pt {}pt;margin:51pt}}", usual.0, usual.1)) };
  let mut start = r#"<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline' data:; img-src data:; font-src data:">"#.to_string();
  let low = html.to_ascii_lowercase();
  if !low.contains("<title") { start += &format!("<title>{}</title>", title.replace('&', "&amp;").replace('<', "&lt;")); }
  start += &format!("<style>{page}</style>");
  let end = format!("<style>@media print{{html{{min-width:{:.2}px!important}}}}html{{-webkit-print-color-adjust:exact;print-color-adjust:exact}}</style>", (said.w - said.sides) / 0.75);
  // Into its head, if it has one: what's ours first, then its own, and its width last.
  let head = low.find("<head").filter(|i| matches!(low.as_bytes().get(i + 5), Some(b'>' | b' ' | b'\n' | b'\t' | b'\r'))).and_then(|i| low[i..].find('>').map(|j| i + j + 1));
  let out = match head {
    Some(at) => match low[at..].find("</head") { Some(to) => format!("{}{start}{}{end}{}", &html[..at], &html[at..at + to], &html[at + to..]), None => format!("{}{start}{end}{}", &html[..at], &html[at..]) },
    None => {
      // (After what must come first, `<!doctype>` and `<html>`.)
      let at = ["<html", "<!doctype"].iter().find_map(|t| { let i = low.find(t)?; low[i..].find('>').map(|j| i + j + 1) }).unwrap_or(0);
      format!("{}{}{start}{end}{}", &html[..at], if at == 0 { "<!doctype html>" } else { "" }, &html[at..])
    }
  };
  (out, said)
}

/// Run by us in the page (its own scripts never run) before it's printed, so the PDF has its words in
/// the order they're read. A PDF's are in the order they were drawn, and what has `position: relative`
/// is drawn after all that hasn't: a list's items, made so to place their bullets, came after every
/// heading, for whoever reads the PDF's text, a job site's system among them (2026-12-20). So every
/// block is made so, which moves nothing, but those something's placed within, as that would move.
const IN_ORDER: &str = r#"(() => {
  const placed = (style) => style.position === 'absolute' || style.position === 'fixed';
  const all = [...document.body.querySelectorAll('*')], holds = new Set();
  for (const el of all) {
    const own = ['::before', '::after'].some((which) => { const s = getComputedStyle(el, which); return s.content !== 'none' && placed(s); });
    if (own) holds.add(el);
    if (own || placed(getComputedStyle(el))) for (let up = el.parentElement; up; up = up.parentElement) holds.add(up);
  }
  for (const el of all) {
    const s = getComputedStyle(el);
    if (holds.has(el) || s.position !== 'static' || s.zIndex !== 'auto' || !/^(block|list-item|flow-root|flex|grid|table|table-cell)$/.test(s.display)) continue;
    for (const [name, value] of [['position', 'relative'], ['top', 'auto'], ['right', 'auto'], ['bottom', 'auto'], ['left', 'auto']]) el.style.setProperty(name, value, 'important');
  }
})()"#;

/// Makes the PDF, on paper of `usual` size if the HTML says nothing of its own. (Waits: never on the
/// main thread, which does the drawing.)
#[cfg(target_os = "macos")]
pub fn pdf(app: &tauri::AppHandle, html: &str, title: &str, usual: (f64, f64)) -> Result<Vec<u8>, String> {
  static ONE: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
  let mut nth = ONE.lock().unwrap_or_else(|e| e.into_inner()); // (one at a time)
  *nth += 1;
  let (html, paper) = made_ready(html, title, usual);
  let to = crate::store_dir(app).ok_or("no data folder")?.join(format!("draft-{}-{nth}.pdf.part", std::process::id()));
  if let Some(dir) = to.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
  let (say, heard) = std::sync::mpsc::channel();
  let file = to.clone();
  app.run_on_main_thread(move || printing::start(&html, paper, &file, say)).map_err(|e| e.to_string())?;
  let done = heard.recv_timeout(std::time::Duration::from_secs(45)).unwrap_or(Err("it took too long to draw".into()));
  let _ = app.run_on_main_thread(printing::end);
  let pdf = std::fs::read(&to);
  let _ = std::fs::remove_file(&to);
  done?;
  pdf.ok().filter(|b| b.starts_with(b"%PDF")).ok_or("it couldn’t be drawn".into())
}
#[cfg(not(target_os = "macos"))]
pub fn pdf(_: &tauri::AppHandle, _: &str, _: &str, _: (f64, f64)) -> Result<Vec<u8>, String> { Err("drafts can only be drawn on a Mac so far".into()) }

#[cfg(target_os = "macos")]
mod printing {
  use super::Paper;
  use objc2::{define_class, msg_send, rc::Retained, runtime::{AnyObject, ProtocolObject}, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
  use objc2_app_kit::{NSBackingStoreType, NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob, NSWindow, NSWindowStyleMask};
  use objc2_foundation::{ns_string, NSError, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};
  use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};
  use std::{cell::RefCell, path::{Path, PathBuf}, sync::mpsc::Sender};

  type Say = Sender<Result<(), String>>;
  pub struct Its { say: Say, paper: Paper, to: PathBuf }
  define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "Openp41geDraftPrinter"]
    #[ivars = Its]
    struct Printer;

    unsafe impl NSObjectProtocol for Printer {}
    unsafe impl WKNavigationDelegate for Printer {
      // Only the HTML it's given, and frames written in it: nothing it asks to go to.
      #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
      fn decide(&self, _web: &WKWebView, action: &WKNavigationAction, decide: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
        let to = unsafe { action.request() }.URL().and_then(|u| u.absoluteString()).map(|s| s.to_string()).unwrap_or_default();
        decide.call((if to == "about:blank" || to == "about:srcdoc" { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
      }
      #[unsafe(method(webView:didFinishNavigation:))]
      fn finished(&self, web: &WKWebView, _navigation: Option<&WKNavigation>) {
        unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(super::IN_ORDER), None); }
        // (A moment later, its pictures decoded and its first layout done.)
        let _: () = unsafe { msg_send![self, performSelector: sel!(print), withObject: Option::<&AnyObject>::None, afterDelay: 0.25f64] };
      }
      #[unsafe(method(webView:didFailNavigation:withError:))]
      fn failed(&self, _web: &WKWebView, _navigation: Option<&WKNavigation>, error: &NSError) { self.done(Err(error.localizedDescription().to_string())); }
      #[unsafe(method(webViewWebContentProcessDidTerminate:))]
      fn ended(&self, _web: &WKWebView) { self.done(Err("the page stopped while it was being drawn".into())); }
    }
    impl Printer {
      #[unsafe(method(print))]
      fn print(&self) { NOW.with(|now| if let Some((window, web, _)) = now.borrow().as_ref() { unsafe { self.run(window, web) } }); }
      #[unsafe(method(printed:success:context:))]
      fn printed(&self, _operation: &NSPrintOperation, success: bool, _context: *mut std::ffi::c_void) { self.done(if success { Ok(()) } else { Err("it couldn’t be drawn".into()) }); }
    }
  );
  impl Printer {
    fn done(&self, how: Result<(), String>) { let _ = self.ivars().say.send(how); }
    unsafe fn run(&self, window: &NSWindow, web: &WKWebView) {
      let Its { paper, to, .. } = self.ivars();
      let info = NSPrintInfo::new();
      info.setPaperSize(NSSize::new(paper.w, paper.h));
      for set in [NSPrintInfo::setLeftMargin, NSPrintInfo::setRightMargin, NSPrintInfo::setTopMargin, NSPrintInfo::setBottomMargin] { set(&info, 0.0); }
      info.setHorizontallyCentered(false);
      info.setVerticallyCentered(false);
      info.setJobDisposition(NSPrintSaveJob);
      let url = NSURL::fileURLWithPath(&NSString::from_str(&to.to_string_lossy()));
      let keys = info.dictionary();
      let _: () = msg_send![&*keys, setObject: &*url, forKey: NSPrintJobSavingURL];
      let operation = web.printOperationWithPrintInfo(&info);
      operation.setShowsPrintPanel(false);
      operation.setShowsProgressPanel(false);
      // (It's blank without: the view it prints starts with no size.)
      if let Some(view) = operation.view() { view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(paper.w, paper.h))); }
      operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(window, Some(self), Some(sel!(printed:success:context:)), std::ptr::null_mut());
    }
  }
  type Now = (Retained<NSWindow>, Retained<WKWebView>, Retained<Printer>);
  thread_local! { static NOW: RefCell<Option<Now>> = const { RefCell::new(None) }; }
  pub fn end() {
    let Some((window, web, _)) = NOW.with(|n| n.borrow_mut().take()) else { return };
    unsafe { web.setNavigationDelegate(None); }
    window.close();
  }

  pub fn start(html: &str, paper: Paper, to: &Path, say: Say) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    end();
    let html = html.to_string();
    let its = RefCell::new(Some(Its { say: say.clone(), paper, to: to.into() }));
    // Everything blocked but what's written in the page itself. Without the rules, nothing's drawn.
    let rules = ns_string!(r#"[{"trigger":{"url-filter":".*"},"action":{"type":"block"}},{"trigger":{"url-filter":"^data:"},"action":{"type":"ignore-previous-rules"}},{"trigger":{"url-filter":"^about:"},"action":{"type":"ignore-previous-rules"}}]"#);
    let ready = block2::RcBlock::new(move |list: *mut WKContentRuleList, _error: *mut NSError| unsafe {
      let (Some(list), Some(its)) = (list.as_ref(), its.borrow_mut().take()) else { let _ = say.send(Err("what keeps a draft off the internet couldn’t be set up".into())); return };
      let how = WKWebViewConfiguration::new(mtm);
      how.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
      how.defaultWebpagePreferences().setAllowsContentJavaScript(false);
      how.userContentController().addContentRuleList(list);
      let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(paper.w, paper.h));
      let window = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), frame, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
      window.setReleasedWhenClosed(false);
      let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &how);
      window.setContentView(Some(&web));
      let printer: Retained<Printer> = msg_send![super(Printer::alloc(mtm).set_ivars(its)), init];
      web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*printer)));
      web.loadHTMLString_baseURL(&NSString::from_str(&html), None);
      NOW.with(|n| *n.borrow_mut() = Some((window, web, printer)));
    });
    unsafe {
      match WKContentRuleListStore::defaultStore(mtm) {
        Some(store) => store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(Some(ns_string!("openp41ge-draft")), Some(rules), Some(&ready)),
        None => ready.call((std::ptr::null_mut(), std::ptr::null_mut())),
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  fn on(css: &str) -> Option<Paper> { paper(&format!("<style>{css}</style>"), A4) }
  #[test]
  fn paper_is_what_the_html_says() {
    assert_eq!(on("body{margin:0}"), None);
    assert_eq!(on("@page{size:A4;margin:0}"), Some(Paper { w: A4.0, h: A4.1, sides: 0.0 }));
    assert_eq!(on("@page { margin: 1in 0.5in; size: letter landscape }"), Some(Paper { w: 792.0, h: 612.0, sides: 72.0 }));
    assert_eq!(on("/* @page{size:A3} */@page :first{margin:9in}@page{size:100mm 200mm;margin:0 0 0 10pt; margin-right: 20px}").map(|p| (p.w.round(), p.h.round(), p.sides)), Some((283.0, 567.0, 25.0)));
    assert_eq!(on("@page{size:1px 1px}").map(|p| p.w), Some(A4.0));
  }
  #[test]
  fn whats_ours_goes_in_the_head() {
    let (html, _) = made_ready("<!DOCTYPE html><html><head><title>Mine</title></head><body>é</body></html>", "CV", LETTER);
    assert!(html.starts_with("<!DOCTYPE html><html><head><meta charset") && html.contains("size:612pt 792pt") && html.matches("<title>").count() == 1 && html.find("min-width").unwrap() < html.find("</head>").unwrap());
    let (html, p) = made_ready("<h1>Hi</h1><header>x</header>", "A & B", A4);
    assert!(html.starts_with("<!doctype html><meta") && html.contains("<title>A &amp; B</title>") && html.ends_with("</header>") && p.sides == 102.0);
  }
}
