//! PowerPoint presentations (.pptx), a page a slide: each slide's background and shapes, over its
//! layout's and master's own, with what its placeholders inherit from them (where they sit, how
//! their text looks); shapes in their preset or drawn geometry, filled and outlined, rotated and
//! flipped, in groups; text boxes laid out by the flowing engine (insets, anchoring, autofit,
//! bullets and numbering); pictures, cropped; tables. Hidden slides are left out, as PowerPoint
//! leaves them out of a PDF.
use crate::{flow::{self, *}, js, office::{self, read_theme, Package, Theme}, pdf::{fmt, Paint, Pdf, Rect, Step}, xml::{attr, child, children, descendants, elements, num, text_of, Element}, Report};
use std::{cell::RefCell, collections::HashMap, f64::consts::PI, rc::Rc};

const EMU: f64 = 1.0 / 12700.0; // EMUs → points
const DEGREE: f64 = 60000.0;

type El<'a> = Option<&'a Element>;

/// What the whole presentation shares.
struct Deck<'a> { package: &'a Package, report: &'a Report, images: RefCell<HashMap<String, Option<usize>>>, default_style: El<'a>, width: f64, height: f64 }
/// The theme, with its fill, line and background styles, for shapes that use them by number.
struct Scheme<'a> { theme: Theme, fills: Vec<&'a Element>, lines: Vec<&'a Element>, backgrounds: Vec<&'a Element> }
#[derive(Clone, Copy, Default)]
struct Part<'a> { name: &'a str, root: El<'a> }
/// What's being drawn: a slide with its layout and master, and which of them (`part`) this is from.
#[derive(Clone)]
struct Ctx<'a> { deck: &'a Deck<'a>, scheme: &'a Scheme<'a>, map: &'a HashMap<String, String>, master: Part<'a>, layout: Part<'a>, slide: Part<'a>, part: &'a str, template: bool, number: usize, group_fill: Option<Fill> }

pub fn to_pdf(bytes: &[u8], title: Option<String>, report: &Report) -> Result<(Vec<u8>, usize), String> {
  let package = Package::open(bytes)?;
  let main = package.main("ppt/presentation.xml")?;
  let presentation = package.part(&main)?.ok_or("The PowerPoint presentation is damaged: it has no presentation part.")?;
  let presentation = Some(&*presentation);
  let rels = package.rels(&main)?;
  let size = child(presentation, "p:sldSz");
  let deck = Deck { package: &package, report, images: RefCell::default(), default_style: child(presentation, "p:defaultTextStyle"), width: num(size, "cx").unwrap_or(12192000.0) * EMU, height: num(size, "cy").unwrap_or(6858000.0) * EMU };
  let mut pdf = Pdf::default();
  pdf.title = title;
  let part = |name: &Option<String>| name.as_ref().map_or(Ok(None), |n| package.part(n));
  let related = |name: &Option<String>, kind: &str| -> Result<Option<String>, String> { Ok(match name { Some(n) => package.rels(n)?.into_values().find(|r| r.kind == kind).map(|r| r.target), None => None }) };
  for (i, id) in children(child(presentation, "p:sldIdLst"), "p:sldId").into_iter().enumerate() {
    let slide_name = id.attr("r:id").and_then(|id| rels.get(id)).map(|r| r.target.clone());
    let Some(slide_root) = part(&slide_name)? else { continue };
    if matches!(slide_root.attr("show"), Some("0" | "false")) { report.note("Hidden slides are left out, as PowerPoint leaves them out of a PDF."); continue; }
    let layout_name = related(&slide_name, "slideLayout")?;
    let master_name = related(&layout_name, "slideMaster")?;
    let (layout_root, master_root) = (part(&layout_name)?, part(&master_name)?);
    let theme_root = part(&related(&master_name, "theme")?)?;
    let format = child(child(theme_root.as_deref(), "a:themeElements"), "a:fmtScheme");
    let scheme = Scheme { theme: read_theme(theme_root.as_deref()), fills: elements(child(format, "a:fillStyleLst")), lines: children(child(format, "a:lnStyleLst"), "a:ln"), backgrounds: elements(child(format, "a:bgFillStyleLst")) };
    let slide = Part { name: slide_name.as_deref().unwrap_or_default(), root: Some(&slide_root) };
    let layout = Part { name: layout_name.as_deref().unwrap_or_default(), root: layout_root.as_deref() };
    let master = Part { name: master_name.as_deref().unwrap_or_default(), root: master_root.as_deref() };
    let mut map: HashMap<String, String> = HashMap::new();
    for from in [child(master.root, "p:clrMap"), child(child(layout.root, "p:clrMapOvr"), "a:overrideClrMapping"), child(child(slide.root, "p:clrMapOvr"), "a:overrideClrMapping")] {
      map.extend(from.into_iter().flat_map(|e| e.attrs.iter().cloned()));
    }
    let ctx = Ctx { deck: &deck, scheme: &scheme, map: &map, master, layout, slide, part: slide.name, template: false, number: i + 1, group_fill: None };
    let page = pdf.add_page(deck.width, deck.height);
    let mut out = Out { pdf: &mut pdf, page };
    background(&mut out, &ctx)?;
    let shows_master = |part: Part| !matches!(attr(part.root, "showMasterSp"), Some("0" | "false"));
    if shows_master(slide) && shows_master(layout) { tree(&mut out, &Ctx { part: master.name, template: true, ..ctx.clone() }, master)?; }
    if shows_master(slide) { tree(&mut out, &Ctx { part: layout.name, template: true, ..ctx.clone() }, layout)?; }
    tree(&mut out, &ctx, slide)?;
  }
  if pdf.page_count() == 0 { pdf.add_page(deck.width, deck.height); }
  let pages = pdf.page_count();
  Ok((pdf.finish(), pages))
}

/// The page being drawn on.
struct Out<'p> { pdf: &'p mut Pdf, page: usize }

// --- Colours -------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Colour { hex: String, alpha: f64 }
#[derive(Debug, Clone)]
enum Fill { Colour(Colour), Picture { part: String, crop: [f64; 4] } }

fn to_linear(v: f64) -> f64 { if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }
fn to_srgb(v: f64) -> f64 { if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } }
/// Colours here are three channels, 0 to 1.
fn hex_of(rgb: [f64; 3]) -> String { office::hex(rgb.map(|v| v * 255.0)) }
fn rgb_of(hex: &str) -> [f64; 3] { office::rgb(hex).map(|v| v / 255.0) }
fn tinted(rgb: [f64; 3], by: f64) -> [f64; 3] { rgb.map(|c| to_srgb(to_linear(c) * by + (1.0 - by))) }

fn rgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
  let (max, min) = (r.max(g).max(b), r.min(g).min(b));
  let l = (max + min) / 2.0;
  if max == min { return [0.0, 0.0, l]; }
  let d = max - min;
  let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
  let h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
  [h / 6.0, s, l]
}
fn hsl_to_rgb([h, s, l]: [f64; 3]) -> [f64; 3] {
  if s == 0.0 { return [l; 3]; }
  let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
  let p = 2.0 * l - q;
  [h + 1.0 / 3.0, h, h - 1.0 / 3.0].map(|t| {
    let t = (t + 1.0) % 1.0;
    if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p }
  })
}

/// The colour an element holds (srgbClr, schemeClr …, with its modifiers); `own` is the one a theme's
/// style is used with (its phClr).
fn colour_in(el: El, ctx: &Ctx, own: Option<&Colour>) -> Option<Colour> {
  let el = elements(el).into_iter().find(|c| matches!(c.name.as_str(), "a:srgbClr" | "a:schemeClr" | "a:sysClr" | "a:prstClr" | "a:scrgbClr" | "a:hslClr"))?;
  let val = el.attr("val").unwrap_or_default();
  let share = |name| num(Some(el), name).unwrap_or(0.0) / 100000.0;
  let hex = match el.name.as_str() {
    "a:srgbClr" => format!("#{val}"),
    "a:sysClr" => format!("#{}", el.attr("lastClr").unwrap_or(if val == "window" { "FFFFFF" } else { "000000" })),
    "a:prstClr" => match val { "white" => "#ffffff", "red" => "#ff0000", "green" => "#008000", "blue" => "#0000ff", "yellow" => "#ffff00", "gray" | "grey" => "#808080", "dkGray" | "darkGray" => "#a9a9a9", "ltGray" | "lightGray" => "#d3d3d3", "orange" => "#ffa500", "purple" => "#800080", "navy" => "#000080", _ => "#000000" }.into(),
    "a:scrgbClr" => hex_of(["r", "g", "b"].map(|c| to_srgb(share(c)))),
    "a:hslClr" => hex_of(hsl_to_rgb([num(Some(el), "hue").unwrap_or(0.0) / 21600000.0, share("sat"), share("lum")])),
    _ if val == "phClr" => own?.hex.clone(),
    _ => {
      let usual = match val { "bg1" => "lt1", "tx1" => "dk1", "bg2" => "lt2", "tx2" => "dk2", _ => "" };
      let name = if usual.is_empty() { val } else { ctx.map.get(val).map_or(usual, String::as_str) };
      ctx.scheme.theme.colors.get(name)?.clone()
    }
  };
  let mut rgb = rgb_of(&hex);
  let mut alpha = 1.0;
  for m in el.elements() {
    let v = num(Some(m), "val").unwrap_or(0.0) / 100000.0;
    match m.name.as_str() {
      "a:tint" => rgb = tinted(rgb, v),
      "a:shade" => rgb = rgb.map(|c| to_srgb(to_linear(c) * v)),
      "a:lumMod" | "a:lumOff" | "a:satMod" => {
        let [h, s, l] = rgb_to_hsl(rgb);
        rgb = hsl_to_rgb(match m.name.as_str() { "a:lumMod" => [h, s, (l * v).min(1.0)], "a:lumOff" => [h, s, (l + v).clamp(0.0, 1.0)], _ => [h, (s * v).min(1.0), l] });
      }
      "a:alpha" => alpha = v,
      _ => {}
    }
  }
  Some(Colour { hex: hex_of(rgb), alpha })
}

/// The fill an element holds: None if it says nothing of one, Some(None) if it says there's none.
fn fill_in(el: El, ctx: &Ctx, own: Option<&Colour>) -> Result<Option<Option<Fill>>, String> {
  for c in elements(el) { if let Some(fill) = fill_of(c, ctx, own)? { return Ok(Some(fill)); } }
  Ok(None)
}
/// A fill element's look; gradients as their middle colour.
fn fill_of(el: &Element, ctx: &Ctx, own: Option<&Colour>) -> Result<Option<Option<Fill>>, String> {
  let el_ = Some(el);
  Ok(Some(match el.name.as_str() {
    "a:noFill" => None,
    "a:solidFill" => colour_in(el_, ctx, own).map(Fill::Colour),
    "a:gradFill" => {
      let stops: Vec<Colour> = children(child(el_, "a:gsLst"), "a:gs").into_iter().filter_map(|g| colour_in(Some(g), ctx, own)).collect();
      if stops.is_empty() { return Ok(Some(None)); }
      ctx.deck.report.note("Gradient fills are shown as a single colour.");
      let mut middle = [0.0; 3];
      for s in &stops { let c = rgb_of(&s.hex); for i in 0..3 { middle[i] += c[i] / stops.len() as f64; } }
      Some(Fill::Colour(Colour { hex: hex_of(middle), alpha: stops[0].alpha }))
    }
    "a:pattFill" => colour_in(child(el_, "a:fgClr"), ctx, own).map(Fill::Colour),
    "a:blipFill" | "p:blipFill" => {
      let rels = ctx.deck.package.rels(ctx.part)?;
      let crop = child(el_, "a:srcRect");
      attr(child(el_, "a:blip"), "r:embed").and_then(|id| rels.get(id)).map(|r| Fill::Picture { part: r.target.clone(), crop: ["l", "t", "r", "b"].map(|side| num(crop, side).unwrap_or(0.0) / 100000.0) })
    }
    "a:grpFill" => ctx.group_fill.clone(),
    _ => return Ok(None),
  }))
}

/// A colour with transparency, shown over white (the PDF writer has no transparency for fills).
fn blend(c: &Colour) -> String { if c.alpha >= 0.999 { c.hex.clone() } else { hex_of(rgb_of(&c.hex).map(|v| v * c.alpha + (1.0 - c.alpha))) } }

/// A style from the theme's lists, by its number (from 1; from 1001 the backgrounds').
fn themed<'a>(scheme: &Scheme<'a>, index: f64) -> El<'a> {
  let i = index as usize;
  if i >= 1001 { scheme.backgrounds.get(i - 1001) } else { scheme.fills.get(i.checked_sub(1)?) }.copied()
}

fn background(out: &mut Out, ctx: &Ctx) -> Result<(), String> {
  for part in [ctx.slide, ctx.layout, ctx.master] {
    let Some(bg) = child(child(part.root, "p:cSld"), "p:bg") else { continue };
    let fill = if let Some(own) = child(Some(bg), "p:bgPr") { fill_in(Some(own), &Ctx { part: part.name, ..ctx.clone() }, None)? } else {
      let r = child(Some(bg), "p:bgRef");
      match num(r, "idx").and_then(|i| themed(ctx.scheme, i)) { Some(style) => fill_of(style, &Ctx { part: ctx.master.name, ..ctx.clone() }, colour_in(r, ctx, None).as_ref())?, None => None }
    };
    let Some(fill) = fill else { continue };
    return paint(out, fill.as_ref(), Rect { x: 0.0, top: 0.0, w: ctx.deck.width, h: ctx.deck.height }, ctx);
  }
  Ok(())
}

/// Fills a box with a fill: a colour, or a picture stretched over it (cropped).
fn paint(out: &mut Out, fill: Option<&Fill>, at: Rect, ctx: &Ctx) -> Result<(), String> {
  match fill {
    Some(Fill::Colour(c)) if c.alpha >= 0.02 => out.pdf.rect(out.page, at.x, at.top, at.w, at.h, &Paint::fill(&blend(c))),
    Some(Fill::Picture { part, crop: [l, t, r, b] }) => {
      let known = ctx.deck.images.borrow().get(part).copied();
      let image = match known { Some(image) => image, None => {
        let data = ctx.deck.package.zip.read(part)?;
        let image = data.and_then(|d| out.pdf.add_image(&d).ok());
        if image.is_none() { ctx.deck.report.note("Some pictures are in a format that can’t be shown yet (only PNG and JPEG are)."); }
        ctx.deck.images.borrow_mut().insert(part.clone(), image);
        image
      } };
      let Some(image) = image else { return Ok(()) };
      let (w, h) = (at.w / (1.0 - l - r).max(0.01), at.h / (1.0 - t - b).max(0.01));
      out.pdf.image(out.page, image, Rect { x: at.x - l * w, top: at.top - t * h, w, h }, Some(at));
    }
    _ => {}
  }
  Ok(())
}

// --- Shapes --------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Frame { at: Rect, rot: f64, flip_h: bool, flip_v: bool }
/// A group's own space: where a point in it is outside it (and outside the group that's in).
struct Group<'g> { from: (f64, f64), to: (f64, f64), scale: (f64, f64), outer: Option<&'g Group<'g>> }
impl Group<'_> {
  fn map(&self, r: Rect) -> Rect {
    let own = Rect { x: self.to.0 + (r.x - self.from.0) * self.scale.0, top: self.to.1 + (r.top - self.from.1) * self.scale.1, w: r.w * self.scale.0, h: r.h * self.scale.1 };
    self.outer.map_or(own, |o| o.map(own))
  }
}

fn tree(out: &mut Out, ctx: &Ctx, part: Part) -> Result<(), String> { draw_children(out, child(child(part.root, "p:cSld"), "p:spTree"), ctx, None) }

fn draw_children(out: &mut Out, container: El, ctx: &Ctx, group: Option<&Group>) -> Result<(), String> {
  for el in elements(container) {
    match el.name.as_str() {
      "p:sp" | "p:cxnSp" | "dsp:sp" | "dsp:cxnSp" => draw_shape(out, el, ctx, group)?,
      "p:pic" | "dsp:pic" => draw_picture(out, el, ctx, group)?,
      "p:grpSp" | "dsp:grpSp" => draw_group(out, el, ctx, group)?,
      "p:graphicFrame" => draw_frame(out, el, ctx, group)?,
      "mc:AlternateContent" => draw_children(out, child(Some(el), "mc:Fallback").or(child(Some(el), "mc:Choice")), ctx, group)?,
      _ => {}
    }
  }
  Ok(())
}

/// Two of an element's attributes, in points.
fn pair(el: El, a: &str, b: &str) -> Option<(f64, f64)> { el.map(|_| (num(el, a).unwrap_or(0.0) * EMU, num(el, b).unwrap_or(0.0) * EMU)) }

/// A shape's box in points, mapped through the groups it's in.
fn frame(xfrm: El, group: Option<&Group>) -> Option<Frame> {
  let x = xfrm?;
  let (off, ext) = (pair(child(xfrm, "a:off"), "x", "y").unwrap_or_default(), pair(child(xfrm, "a:ext"), "cx", "cy").unwrap_or_default());
  let at = Rect { x: off.0, top: off.1, w: ext.0, h: ext.1 };
  Some(Frame { at: group.map_or(at, |g| g.map(at)), rot: num(xfrm, "rot").unwrap_or(0.0) / DEGREE, flip_h: x.attr("flipH") == Some("1"), flip_v: x.attr("flipV") == Some("1") })
}

fn draw_group(out: &mut Out, el: &Element, ctx: &Ctx, group: Option<&Group>) -> Result<(), String> {
  let pr = child(Some(el), "p:grpSpPr").or(child(Some(el), "dsp:grpSpPr"));
  let xfrm = child(pr, "a:xfrm");
  let to = pair(child(xfrm, "a:off"), "x", "y").unwrap_or_default();
  let size = pair(child(xfrm, "a:ext"), "cx", "cy").unwrap_or_default();
  let from = pair(child(xfrm, "a:chOff"), "x", "y").unwrap_or(to);
  let inner = pair(child(xfrm, "a:chExt"), "cx", "cy").unwrap_or(size);
  let scale = |a: f64, b: f64| if b != 0.0 { a / b } else { 1.0 };
  if num(xfrm, "rot").unwrap_or(0.0) != 0.0 { ctx.deck.report.note("Rotated groups are shown unrotated."); }
  let ctx = Ctx { group_fill: fill_in(pr, ctx, None)?.flatten(), ..ctx.clone() };
  draw_children(out, Some(el), &ctx, Some(&Group { from, to, scale: (scale(size.0, inner.0), scale(size.1, inner.1)), outer: group }))
}

/// The placeholder a slide's (or layout's) shape fills, on the layout and then the master.
#[derive(Debug, Clone, Copy)]
struct Placeholder<'a> { kind: &'a str, index: Option<&'a str> }
impl<'a> Placeholder<'a> {
  fn of(el: &'a Element) -> Option<Self> {
    let nv = ["p:nvSpPr", "p:nvPicPr", "p:nvGraphicFramePr", "p:nvCxnSpPr"].into_iter().find_map(|n| child(Some(el), n));
    let ph = child(child(nv, "p:nvPr"), "p:ph")?;
    Some(Placeholder { kind: ph.attr("type").unwrap_or("body"), index: ph.attr("idx") })
  }
  /// Which of the master's text styles it has.
  fn style(&self) -> &'a str { match self.kind { "title" | "ctrTitle" => "title", k @ ("dt" | "ftr" | "sldNum" | "hdr") => k, _ => "body" } }
}

fn find_placeholder<'a>(part: Part<'a>, ph: Placeholder) -> Option<(&'a Element, Placeholder<'a>)> {
  fn walk<'a>(el: El<'a>, out: &mut Vec<(&'a Element, Placeholder<'a>)>) {
    for c in elements(el) { if c.name == "p:grpSp" { walk(Some(c), out); } else if let Some(ph) = Placeholder::of(c) { out.push((c, ph)); } }
  }
  let mut shapes = Vec::new();
  walk(child(child(part.root, "p:cSld"), "p:spTree"), &mut shapes);
  let body = ph.style() == "body";
  let find = |test: &dyn Fn(&Placeholder) -> bool| shapes.iter().find(|s| test(&s.1)).copied();
  ph.index.and_then(|_| find(&|s| s.index == ph.index))
    .or_else(|| find(&|s| s.kind == ph.kind))
    .or_else(|| find(&|s| s.style() == ph.style() && (!body || ph.index.is_none() || s.index.is_none())))
    .or_else(|| if body { find(&|s| s.kind == "body") } else { None })
}

/// What a shape inherits from: the master's placeholder, then the layout's.
fn inherited<'a>(el: &'a Element, ctx: &Ctx<'a>) -> Vec<Part<'a>> {
  let Some(ph) = Placeholder::of(el) else { return Vec::new() };
  let link = |name, found: Option<(&'a Element, Placeholder)>| found.map(|f| Part { name, root: Some(f.0) });
  if ctx.part == ctx.slide.name {
    let layout = find_placeholder(ctx.layout, ph);
    let master = find_placeholder(ctx.master, layout.map_or(ph, |l| l.1)).or_else(|| find_placeholder(ctx.master, ph));
    return [link(ctx.master.name, master), link(ctx.layout.name, layout)].into_iter().flatten().collect();
  }
  if ctx.part == ctx.layout.name { return link(ctx.master.name, find_placeholder(ctx.master, ph)).into_iter().collect(); }
  Vec::new()
}

fn properties(el: El) -> El { child(el, "p:spPr").or(child(el, "dsp:spPr")) }
/// A shape's own property, or its placeholder's on the layout, then the master.
fn own_or_inherited<'a>(el: &'a Element, chain: &[Part<'a>], name: &str) -> El<'a> {
  child(properties(Some(el)), name).or_else(|| chain.iter().rev().find_map(|l| child(properties(l.root), name)))
}

fn draw_shape(out: &mut Out, el: &Element, ctx: &Ctx, group: Option<&Group>) -> Result<(), String> {
  let el_ = Some(el);
  let ph = Placeholder::of(el);
  // A master's or layout's placeholders are templates: only the slide's own show (with their text),
  // apart from the master's and layout's other shapes.
  if ctx.template && ph.is_some() { return Ok(()); }
  let chain = inherited(el, ctx);
  let pr = properties(el_);
  let Some(shape) = frame(own_or_inherited(el, &chain, "a:xfrm"), group) else { return Ok(()) };
  let style = child(el_, "p:style").or(child(el_, "dsp:style"));
  // Fill and outline: the shape's own, its placeholder's, else its style's from the theme.
  let mut fill = fill_in(pr, ctx, None)?;
  for l in chain.iter().rev() { if fill.is_none() { fill = fill_in(properties(l.root), &Ctx { part: l.name, ..ctx.clone() }, None)?; } }
  if fill.is_none() {
    let r = child(style, "a:fillRef");
    if let Some(t) = num(r, "idx").and_then(|i| themed(ctx.scheme, i)) { fill = fill_of(t, ctx, colour_in(r, ctx, None).as_ref())?; }
  }
  let fill = fill.flatten();
  let line = outline(el, style, ctx, &chain)?;
  // The geometry: drawn flipped and rotated with the shape; its text only rotated.
  if let Some(geom) = child(pr, "a:prstGeom").or(child(pr, "a:custGeom")).filter(|_| fill.is_some() || line.is_some()) {
    let turned = turn(out, &shape, true, ctx);
    let paths = geometry(geom, shape.at, ctx);
    for p in &paths {
      let line = line.as_ref().filter(|_| p.stroke);
      let fill = fill.as_ref().filter(|_| p.fill);
      let colour = if let Some(Fill::Colour(c)) = fill { Some(blend(c)) } else { None };
      if let Some(picture @ Fill::Picture { .. }) = fill {
        let a = shape.at;
        out.pdf.clip(out.page, a.x, a.top, a.w, a.h);
        paint(out, Some(picture), a, ctx)?;
        out.pdf.unclip(out.page);
        if let Some(l) = line { out.pdf.path(out.page, &p.steps, &Paint::stroke(&l.colour, l.width)); }
      } else if colour.is_some() || line.is_some() {
        out.pdf.path(out.page, &p.steps, &Paint { fill: colour.as_deref(), stroke: line.map(|l| l.colour.as_str()), line_width: line.map(|l| l.width), dash: line.and_then(|l| l.dash.clone()), even_odd: false });
      }
    }
    if let (Some(line), Some(path)) = (&line, paths.first()) { arrow_heads(out, &path.steps, line); }
    if turned { out.pdf.unclip(out.page); }
  }
  if let Some(body) = child(el_, "p:txBody").or(child(el_, "dsp:txBody")) {
    let colour = colour_in(child(style, "a:fontRef"), ctx, None).map(|c| c.hex);
    // A SmartArt shape's text has a box of its own (dsp:txXfrm).
    let shape = frame(child(el_, "dsp:txXfrm"), group).unwrap_or(shape);
    let turned = turn(out, &shape, false, ctx);
    Text { ctx, chain: &chain, ph, colour, bold: false }.draw(out, body, shape.at)?;
    if turned { out.pdf.unclip(out.page); }
  }
  Ok(())
}

struct Outline { colour: String, width: f64, dash: Option<Vec<f64>>, head: Option<f64>, tail: Option<f64> }

/// An outline: the shape's own a:ln, its placeholder's, else its style's line from the theme.
fn outline(el: &Element, style: El, ctx: &Ctx, chain: &[Part]) -> Result<Option<Outline>, String> {
  let own = own_or_inherited(el, chain, "a:ln");
  let r = child(style, "a:lnRef");
  let from_theme = num(r, "idx").and_then(|i| ctx.scheme.lines.get((i as usize).checked_sub(1)?)).copied();
  let colour = from_theme.and_then(|_| colour_in(r, ctx, None));
  let mut fill = fill_in(own, ctx, colour.as_ref())?;
  if fill.is_none() { fill = fill_in(from_theme, ctx, colour.as_ref())?; }
  let Some(Some(Fill::Colour(colour))) = fill else { return Ok(None) };
  let width = num(own, "w").or(num(from_theme, "w")).unwrap_or(12700.0) * EMU;
  let unit = width.max(0.75);
  let kind = |ln| attr(child(ln, "a:prstDash"), "val");
  let dash: Option<&[f64]> = match kind(own).or(kind(from_theme)).unwrap_or("solid") {
    "dash" => Some(&[4.0, 3.0]), "dot" | "sysDot" => Some(&[1.0, 1.0]), "dashDot" => Some(&[4.0, 3.0, 1.0, 3.0]), "lgDash" => Some(&[8.0, 3.0]), "lgDashDot" => Some(&[8.0, 3.0, 1.0, 3.0]),
    "lgDashDotDot" => Some(&[8.0, 3.0, 1.0, 3.0, 1.0, 3.0]), "sysDash" => Some(&[3.0, 1.0]), "sysDashDot" => Some(&[3.0, 1.0, 1.0, 1.0]), "sysDashDotDot" => Some(&[3.0, 1.0, 1.0, 1.0, 1.0, 1.0]), _ => None,
  };
  // An arrow head's size, against a medium one.
  let end = |name| child(own, name).filter(|e| !matches!(e.attr("type"), None | Some("" | "none"))).map(|e| match e.attr("len") { Some("sm") => 0.7, Some("lg") => 1.5, _ => 1.0 });
  Ok(Some(Outline { colour: blend(&colour), width, dash: dash.map(|d| d.iter().map(|v| v * unit).collect()), head: end("a:headEnd"), tail: end("a:tailEnd") }))
}

fn arrow_heads(out: &mut Out, steps: &[Step], line: &Outline) {
  let points: Vec<(f64, f64)> = steps.iter().filter_map(|s| match *s { Step::Move(x, y) | Step::Line(x, y) | Step::Curve(_, _, _, _, x, y) => Some((x, y)), Step::Close => None }).collect();
  let n = points.len();
  if n < 2 { return; }
  for (size, tip, from) in [(line.head, points[0], points[1]), (line.tail, points[n - 1], points[n - 2])] {
    let Some(size) = size.map(|s| (line.width * 3.0).max(4.0) * s) else { continue };
    let angle = (tip.1 - from.1).atan2(tip.0 - from.0);
    let wing = |d: f64| Step::Line(tip.0 - size * (angle + d).cos(), tip.1 - size * (angle + d).sin());
    out.pdf.path(out.page, &[Step::Move(tip.0, tip.1), wing(0.45), wing(-0.45), Step::Close], &Paint::fill(&line.colour));
  }
}

/// What's drawn until `unclip` is turned about the shape's middle (and flipped, its geometry).
/// Whether there was any need.
fn turn(out: &mut Out, shape: &Frame, flip: bool, ctx: &Ctx) -> bool {
  let rot = shape.rot.rem_euclid(360.0);
  let (h, v) = (flip && shape.flip_h, flip && shape.flip_v);
  if rot == 0.0 && !h && !v { return false; }
  let (cx, cy) = (shape.at.x + shape.at.w / 2.0, ctx.deck.height - (shape.at.top + shape.at.h / 2.0));
  let (s, c) = (rot * PI / 180.0).sin_cos();
  let f = |v: f64| { let r = js::round(v * 10000.0) / 10000.0; if r == 0.0 { "0".into() } else { r.to_string() } };
  let sign = |on| if on { -1 } else { 1 };
  out.pdf.raw(out.page, format!("q 1 0 0 1 {} {} cm {} {} {} {} 0 0 cm {} 0 0 {} 0 0 cm 1 0 0 1 {} {} cm", f(cx), f(cy), f(c), f(-s), f(s), f(c), sign(h), sign(v), f(-cx), f(-cy)));
  true
}

fn draw_picture(out: &mut Out, el: &Element, ctx: &Ctx, group: Option<&Group>) -> Result<(), String> {
  if ctx.template && Placeholder::of(el).is_some() { return Ok(()); }
  let el_ = Some(el);
  let chain = inherited(el, ctx);
  let Some(shape) = frame(own_or_inherited(el, &chain, "a:xfrm"), group) else { return Ok(()) };
  let at = shape.at;
  let fill = match child(el_, "p:blipFill") { Some(b) => fill_of(b, ctx, None)?.flatten(), None => None };
  let line = outline(el, child(el_, "p:style"), ctx, &[])?;
  let turned = turn(out, &shape, true, ctx);
  if fill.is_some() {
    let geom = child(properties(el_), "a:prstGeom").filter(|g| g.attr("prst") != Some("rect"));
    if let Some(path) = geom.and_then(|g| geometry(g, at, ctx).into_iter().next()) {
      // A picture in a shape (an ellipse, a rounded rectangle): clipped to it.
      let y = |t: f64| fmt(ctx.deck.height - t);
      let steps: Vec<String> = path.steps.iter().map(|s| match *s {
        Step::Move(a, b) => format!("{} {} m", fmt(a), y(b)),
        Step::Line(a, b) => format!("{} {} l", fmt(a), y(b)),
        Step::Curve(a, b, c, d, e, f) => format!("{} {} {} {} {} {} c", fmt(a), y(b), fmt(c), y(d), fmt(e), y(f)),
        Step::Close => "h".into(),
      }).collect();
      out.pdf.raw(out.page, "q");
      out.pdf.raw(out.page, format!("{} W n", steps.join(" ")));
      paint(out, fill.as_ref(), at, ctx)?;
      out.pdf.unclip(out.page);
    } else { paint(out, fill.as_ref(), at, ctx)?; }
  }
  if let Some(l) = line { out.pdf.rect(out.page, at.x, at.top, at.w, at.h, &Paint::stroke(&l.colour, l.width)); }
  if turned { out.pdf.unclip(out.page); }
  Ok(())
}

fn draw_frame(out: &mut Out, el: &Element, ctx: &Ctx, group: Option<&Group>) -> Result<(), String> {
  if ctx.template && Placeholder::of(el).is_some() { return Ok(()); }
  let report = ctx.deck.report;
  let data = child(child(Some(el), "a:graphic"), "a:graphicData");
  let Some(at) = frame(child(Some(el), "p:xfrm"), group).map(|f| f.at).filter(|_| data.is_some()) else { return Ok(()) };
  let uri = attr(data, "uri").unwrap_or_default();
  if uri.ends_with("/table") { return child(data, "a:tbl").map_or(Ok(()), |t| draw_table(out, t, at, ctx)); }
  if uri.ends_with("/chart") { report.note("Charts aren’t shown yet."); }
  else if uri.ends_with("/diagram") {
    // SmartArt: PowerPoint keeps a drawing of it, shapes like any other, which is what shows. Its
    // data part names the drawing (dsp:dataModelExt), among the slide's relationships.
    let package = ctx.deck.package;
    let rels = package.rels(ctx.part)?;
    let target = |id: Option<&str>| id.and_then(|id| rels.get(id)).map(|r| r.target.as_str());
    let model = match target(attr(child(data, "dgm:relIds"), "r:dm")) { Some(t) => package.part(t)?, None => None };
    let named = target(attr(descendants(model.as_deref(), "dsp:dataModelExt").into_iter().next(), "relId"));
    let name = named.or_else(|| rels.values().find(|r| r.kind == "diagramDrawing").map(|r| r.target.as_str()));
    let Some((name, drawing)) = name.and_then(|n| Some((n, package.part(n).ok()??))) else { report.note("SmartArt graphics aren’t shown yet."); return Ok(()) };
    let shift = Group { from: (0.0, 0.0), to: (at.x, at.top), scale: (1.0, 1.0), outer: None };
    draw_children(out, child(Some(&drawing), "dsp:spTree"), &Ctx { part: name, template: false, ..ctx.clone() }, Some(&shift))?;
  } else if uri.contains("/ole") || uri.contains("oleObj") { report.note("Embedded objects aren’t shown yet."); }
  Ok(())
}

// --- Geometry ------------------------------------------------------------------------------------

const K: f64 = 0.5523; // a quarter circle as a Bézier curve
struct Outlined { steps: Vec<Step>, fill: bool, stroke: bool }

fn polygon(points: &[(f64, f64)]) -> Vec<Step> { points.iter().enumerate().map(|(i, p)| if i == 0 { Step::Move(p.0, p.1) } else { Step::Line(p.0, p.1) }).chain([Step::Close]).collect() }

fn ellipse(w: f64, h: f64) -> Vec<Step> {
  let (rx, ry) = (w / 2.0, h / 2.0);
  let (cx, cy) = (rx, ry);
  vec![
    Step::Move(cx + rx, cy),
    Step::Curve(cx + rx, cy + ry * K, cx + rx * K, cy + ry, cx, cy + ry),
    Step::Curve(cx - rx * K, cy + ry, cx - rx, cy + ry * K, cx - rx, cy),
    Step::Curve(cx - rx, cy - ry * K, cx - rx * K, cy - ry, cx, cy - ry),
    Step::Curve(cx + rx * K, cy - ry, cx + rx, cy - ry * K, cx + rx, cy),
    Step::Close,
  ]
}
fn round_rect(w: f64, h: f64, r: f64) -> Vec<Step> {
  use Step::*;
  let r = r.min(w / 2.0).min(h / 2.0);
  let k = r * (1.0 - K);
  vec![Move(r, 0.0), Line(w - r, 0.0), Curve(w - k, 0.0, w, k, w, r), Line(w, h - r), Curve(w, h - k, w - k, h, w - r, h), Line(r, h), Curve(k, h, 0.0, h - k, 0.0, h - r), Line(0.0, r), Curve(0.0, k, k, 0.0, r, 0.0), Close]
}

/// A preset or drawn geometry as paths in the shape's box.
fn geometry(geom: &Element, at: Rect, ctx: &Ctx) -> Vec<Outlined> {
  let (w, h) = (at.w, at.h);
  let mut paths = if geom.name == "a:custGeom" { custom(geom, w, h) } else {
    let name = geom.attr("prst").unwrap_or_default();
    let (steps, fill) = preset(name, geom, w, h, ctx.deck.report);
    vec![Outlined { steps, fill, stroke: true }]
  };
  for step in paths.iter_mut().flat_map(|p| &mut p.steps) {
    let (x, y) = (at.x, at.top);
    *step = match *step { Step::Move(a, b) => Step::Move(a + x, b + y), Step::Line(a, b) => Step::Line(a + x, b + y), Step::Curve(a, b, c, d, e, f) => Step::Curve(a + x, b + y, c + x, d + y, e + x, f + y), Step::Close => Step::Close };
  }
  paths
}

/// A preset shape's outline, and whether it's filled (lines and connectors aren't).
fn preset(name: &str, geom: &Element, w: f64, h: f64, report: &Report) -> (Vec<Step>, bool) {
  let adjusts = children(child(Some(geom), "a:avLst"), "a:gd");
  let a = |name: &str, usual: f64| adjusts.iter().filter(|g| g.attr("name") == Some(name)).find_map(|g| g.attr("fmla")?.trim().strip_prefix("val")?.trim().parse::<f64>().ok()).unwrap_or(usual) / 100000.0;
  let ss = w.min(h);
  let rect = || polygon(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]);
  let steps = match name {
    "rect" | "flowChartProcess" | "snip1Rect" | "round1Rect" | "round2SameRect" => rect(),
    "flowChartAlternateProcess" => round_rect(w, h, ss / 6.0),
    "roundRect" => round_rect(w, h, ss * a("adj", 16667.0)),
    "flowChartTerminator" => round_rect(w, h, h / 2.0),
    "ellipse" | "flowChartConnector" => ellipse(w, h),
    "triangle" => polygon(&[(w * a("adj", 50000.0), 0.0), (w, h), (0.0, h)]),
    "rtTriangle" => polygon(&[(0.0, 0.0), (w, h), (0.0, h)]),
    "diamond" | "flowChartDecision" => polygon(&[(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)]),
    "parallelogram" | "flowChartInputOutput" => { let d = if name == "parallelogram" { ss * a("adj", 25000.0) } else { w / 5.0 }; polygon(&[(d, 0.0), (w, 0.0), (w - d, h), (0.0, h)]) }
    "trapezoid" => { let d = ss * a("adj", 25000.0); polygon(&[(d, 0.0), (w - d, 0.0), (w, h), (0.0, h)]) }
    "pentagon" => polygon(&[(w / 2.0, 0.0), (w, h * 0.38), (w * 0.81, h), (w * 0.19, h), (0.0, h * 0.38)]),
    "hexagon" => { let d = ss * a("adj", 25000.0); polygon(&[(d, 0.0), (w - d, 0.0), (w, h / 2.0), (w - d, h), (d, h), (0.0, h / 2.0)]) }
    "octagon" => { let d = ss * a("adj", 29289.0); polygon(&[(d, 0.0), (w - d, 0.0), (w, d), (w, h - d), (w - d, h), (d, h), (0.0, h - d), (0.0, d)]) }
    "homePlate" => { let d = ss * a("adj", 50000.0); polygon(&[(0.0, 0.0), (w - d, 0.0), (w, h / 2.0), (w - d, h), (0.0, h)]) }
    "chevron" => { let d = ss * a("adj", 50000.0); polygon(&[(0.0, 0.0), (w - d, 0.0), (w, h / 2.0), (w - d, h), (0.0, h), (d, h / 2.0)]) }
    "plus" => { let d = ss * a("adj", 25000.0); polygon(&[(d, 0.0), (w - d, 0.0), (w - d, d), (w, d), (w, h - d), (w - d, h - d), (w - d, h), (d, h), (d, h - d), (0.0, h - d), (0.0, d), (d, d)]) }
    "rightArrow" | "leftArrow" | "upArrow" | "downArrow" => {
      let vertical = matches!(name, "upArrow" | "downArrow");
      let (long, thick) = if vertical { (h, w) } else { (w, h) };
      let shaft = thick * a("adj1", 50000.0);
      let neck = long - long.min(ss * a("adj2", 50000.0));
      let (near, far) = ((thick - shaft) / 2.0, (thick + shaft) / 2.0);
      polygon(&[(0.0, near), (neck, near), (neck, 0.0), (long, thick / 2.0), (neck, thick), (neck, far), (0.0, far)].map(|(x, y)| {
        let x = if matches!(name, "leftArrow" | "upArrow") { long - x } else { x };
        if vertical { (y, x) } else { (x, y) }
      }))
    }
    "star5" => polygon(&std::array::from_fn::<_, 10, _>(|i| {
      let r = if i % 2 == 1 { 0.38 } else { 1.0 };
      let angle = -PI / 2.0 + i as f64 * PI / 5.0;
      (w / 2.0 + w / 2.0 * r * angle.cos(), h / 2.0 + h / 2.0 * r * angle.sin() * 1.05 + h * 0.03)
    })),
    "line" | "straightConnector1" => return (vec![Step::Move(0.0, 0.0), Step::Line(w, h)], false),
    "bentConnector2" => return (vec![Step::Move(0.0, 0.0), Step::Line(w, 0.0), Step::Line(w, h)], false),
    "bentConnector3" => { let x = w * a("adj1", 50000.0); return (vec![Step::Move(0.0, 0.0), Step::Line(x, 0.0), Step::Line(x, h), Step::Line(w, h)], false) }
    "curvedConnector3" => return (vec![Step::Move(0.0, 0.0), Step::Curve(w / 2.0, 0.0, w / 2.0, h, w, h)], false),
    _ => { report.note("Some shapes are drawn as rectangles: their outlines aren’t known yet."); rect() }
  };
  (steps, true)
}

/// A drawn (custom) geometry: its paths, scaled from their own size to the shape's.
fn custom(geom: &Element, w: f64, h: f64) -> Vec<Outlined> {
  let mut out = Vec::new();
  for path in children(child(Some(geom), "a:pathLst"), "a:path") {
    let scale = |name, size: f64| num(Some(path), name).filter(|v| *v != 0.0).map_or(EMU, |v| size / v);
    let (sx, sy) = (scale("w", w), scale("h", h));
    let mut steps = Vec::new();
    let mut cur = (0.0, 0.0);
    for c in path.elements() {
      let p: Vec<(f64, f64)> = children(Some(c), "a:pt").into_iter().map(|p| (num(Some(p), "x").unwrap_or(0.0) * sx, num(Some(p), "y").unwrap_or(0.0) * sy)).collect();
      match (c.name.as_str(), &p[..]) {
        ("a:moveTo", [a, ..]) => { steps.push(Step::Move(a.0, a.1)); cur = *a; }
        ("a:lnTo", [a, ..]) => { steps.push(Step::Line(a.0, a.1)); cur = *a; }
        ("a:cubicBezTo", [a, b, e, ..]) => { steps.push(Step::Curve(a.0, a.1, b.0, b.1, e.0, e.1)); cur = *e; }
        ("a:quadBezTo", [q, e, ..]) => {
          let near = |from: (f64, f64)| (from.0 + (2.0 / 3.0) * (q.0 - from.0), from.1 + (2.0 / 3.0) * (q.1 - from.1));
          let (a, b) = (near(cur), near(*e));
          steps.push(Step::Curve(a.0, a.1, b.0, b.1, e.0, e.1));
          cur = *e;
        }
        ("a:arcTo", _) => {
          let v = |name| num(Some(c), name).unwrap_or(0.0);
          let (rx, ry) = (v("wR") * sx, v("hR") * sy);
          let (start, sweep) = (v("stAng") / DEGREE * (PI / 180.0), v("swAng") / DEGREE * (PI / 180.0));
          let (cx, cy) = (cur.0 - rx * start.cos(), cur.1 - ry * start.sin());
          let count = (sweep.abs() / (PI / 2.0)).ceil().clamp(1.0, 64.0);
          for i in 0..count as usize {
            let (a0, a1) = (start + sweep * i as f64 / count, start + sweep * (i as f64 + 1.0) / count);
            let t = 4.0 / 3.0 * ((a1 - a0) / 4.0).tan();
            let on = |a: f64| (cx + rx * a.cos(), cy + ry * a.sin());
            let (p0, p3) = (on(a0), on(a1));
            steps.push(Step::Curve(p0.0 - t * rx * a0.sin(), p0.1 + t * ry * a0.cos(), p3.0 + t * rx * a1.sin(), p3.1 - t * ry * a1.cos(), p3.0, p3.1));
            cur = p3;
          }
        }
        ("a:close", _) => steps.push(Step::Close),
        _ => {}
      }
    }
    if !steps.is_empty() { out.push(Outlined { steps, fill: path.attr("fill") != Some("none"), stroke: !matches!(path.attr("stroke"), Some("0" | "false")) }); }
  }
  out
}

// --- Text ----------------------------------------------------------------------------------------

/// A shape's (or a table cell's) text: what it inherits, and its style's colour and weight, which go
/// over the defaults and under each run's own.
struct Text<'c, 'a> { ctx: &'c Ctx<'a>, chain: &'c [Part<'a>], ph: Option<Placeholder<'a>>, colour: Option<String>, bold: bool }

/// A level's paragraph properties, merged from the styles and the paragraph's own.
#[derive(Default)]
struct Level<'a> { attrs: HashMap<&'a str, &'a str>, children: HashMap<&'a str, &'a Element>, runs: Vec<&'a Element> }

impl<'a> Text<'_, 'a> {
  /// The text styles that apply, outermost first: the presentation's defaults, the master's title,
  /// body or other style, then the lstStyles of its placeholder on the master and layout, then its own.
  fn styles<'b>(&self, body: &'b Element) -> Vec<&'b Element> where 'a: 'b {
    let master = child(self.ctx.master.root, "p:txStyles");
    let mut out: Vec<El<'b>> = vec![self.ctx.deck.default_style];
    if let Some(ph) = &self.ph { out.push(child(master, match ph.style() { "title" => "p:titleStyle", "body" => "p:bodyStyle", _ => "p:otherStyle" })); }
    out.extend(self.chain.iter().map(|l| child(child(l.root, "p:txBody"), "a:lstStyle")));
    out.push(child(Some(body), "a:lstStyle"));
    out.into_iter().flatten().collect()
  }

  fn run(&self, defaults: &[&Element], own: El, scale: f64) -> Result<Style, String> {
    let theme = &self.ctx.scheme.theme;
    let mut s = Style { size: Some(18.0), family: Some(theme.minor.clone()), color: Some("#000000".into()), ..Default::default() };
    for r in defaults { self.apply(&mut s, r)?; }
    if let Some(c) = &self.colour { s.color = Some(c.clone()); }
    if self.bold { s.bold = true; }
    if let Some(r) = own { self.apply(&mut s, r)?; }
    s.size = s.size.map(|v| v * scale);
    s.kern = s.kern_from.is_some_and(|k| k > 0.0 && s.size.unwrap_or(18.0) >= k);
    Ok(s)
  }

  fn apply(&self, s: &mut Style, r: &Element) -> Result<(), String> {
    let hundredths = |name| num(Some(r), name).map(|v| v / 100.0);
    let flag = |name| r.attr(name).map(|v| matches!(v, "1" | "true"));
    if let Some(v) = hundredths("sz").filter(|v| *v > 0.0) { s.size = Some(v); }
    if let Some(v) = flag("b") { s.bold = v; }
    if let Some(v) = flag("i") { s.italic = v; }
    if let Some(u) = r.attr("u") { s.underline = match u { "none" => None, "dbl" => Some("double".into()), _ => Some("single".into()) }; }
    if let Some(v) = r.attr("strike") { s.strike = matches!(v, "sngStrike" | "dblStrike"); s.dstrike = v == "dblStrike"; }
    if let Some(v) = r.attr("cap") { s.caps = v == "all"; s.small_caps = v == "small"; }
    if let Some(v) = hundredths("spc") { s.spacing = v; }
    if let Some(v) = hundredths("kern") { s.kern_from = Some(v); }
    if let Some(v) = num(Some(r), "baseline") { s.script = if v > 0.0 { Some(Script::Super) } else if v < 0.0 { Some(Script::Sub) } else { None }; }
    if let Some(f) = attr(child(Some(r), "a:latin"), "typeface").filter(|f| !f.is_empty()) { s.family = Some(self.family(f)); }
    if let Some(Some(Fill::Colour(c))) = fill_in(Some(r), self.ctx, None)? { s.color = Some(blend(&c)); }
    if let Some(h) = child(Some(r), "a:highlight") { s.highlight = colour_in(Some(h), self.ctx, None).map(|c| c.hex); }
    if let Some(id) = attr(child(Some(r), "a:hlinkClick"), "r:id").filter(|id| !id.is_empty()) {
      if let Some(target) = self.ctx.deck.package.rels(self.ctx.part)?.get(id).filter(|t| t.external) { s.link = Some(target.target.clone()); }
    }
    Ok(())
  }

  fn family(&self, name: &str) -> String {
    let theme = &self.ctx.scheme.theme;
    match name { "+mj-lt" => theme.major.clone(), "+mn-lt" => theme.minor.clone(), _ => name.into() }
  }

  /// The body's paragraphs, for the flowing engine; `scale` and `tighter` are what autofit takes.
  fn paragraphs(&self, body: &Element, scale: f64, tighter: f64) -> Result<Vec<Block>, String> {
    let styles = self.styles(body);
    let mut blocks = Vec::new();
    let mut counters: Vec<Option<(String, i64)>> = Vec::new();
    for p in children(Some(body), "a:p") {
      let own = child(Some(p), "a:pPr");
      let level = num(own, "lvl").unwrap_or(0.0).clamp(0.0, 8.0) as usize;
      let lp = level_props(&styles, level, own);
      let mut content = Vec::new();
      let mut first: Option<Rc<Style>> = None; // the first run's look
      let mut first_text: Option<Rc<Style>> = None; // the first with any text
      for r in p.elements() {
        if r.name == "a:br" { content.push(Inline::Break(BreakKind::Line)); }
        if r.name != "a:r" && r.name != "a:fld" { continue; }
        let style = Rc::new(self.run(&lp.runs, child(Some(r), "a:rPr"), scale)?);
        first.get_or_insert_with(|| style.clone());
        let text = if r.name == "a:fld" && r.attr("type") == Some("slidenum") { self.ctx.number.to_string() } else { text_of(child(Some(r), "a:t")) };
        for (i, piece) in text.split('\t').enumerate() {
          if i > 0 { content.push(Inline::Tab(style.clone())); }
          if !piece.is_empty() { first_text.get_or_insert_with(|| style.clone()); content.push(Inline::Text(piece.into(), style.clone())); }
        }
      }
      let mark = self.run(&lp.runs, child(Some(p), "a:endParaRPr"), scale)?;
      let size = first.as_ref().map_or(mark.size, |s| s.size).unwrap_or(18.0);

      // Line spacing: a share of the font's line, or exactly so many points; less what autofit takes.
      enum Space { Points(f64), Share(f64) }
      let space = |name| {
        let c = lp.children.get(name).copied();
        num(child(c, "a:spcPts"), "val").map(|v| Space::Points(v / 100.0)).or(num(child(c, "a:spcPct"), "val").map(|v| Space::Share(v / 100000.0)))
      };
      let around = |name| match space(name) { Some(Space::Points(v)) => v, Some(Space::Share(v)) => v * (size * 1.2), None => 0.0 };
      let (line, rule) = match space("a:lnSpc") { Some(Space::Share(v)) => ((v - tighter).max(0.1), Rule::Auto), Some(Space::Points(v)) => (v * scale, Rule::Exact), None => (1.0 - tighter, Rule::Auto) };
      // (PowerPoint leaves out the first paragraph's space before.)
      let spacing = Spacing { before: if blocks.is_empty() { 0.0 } else { around("a:spcBef") }, after: around("a:spcAft"), line: Some(line), rule, contextual: false };

      let mut label = Vec::new();
      if let Some(text) = &first_text { label = self.bullet(&lp, level, text, scale, &mut counters); } else { counters.resize(level, None); }
      let length = |name: &str| lp.attrs.get(name).map_or(0.0, |v| js::number(v) * EMU);
      let tabs = children(lp.children.get("a:tabLst").copied(), "a:tab").into_iter().map(|t| Stop {
        pos: num(Some(t), "pos").unwrap_or(0.0) * EMU,
        align: match t.attr("algn") { Some("ctr") => TabAlign::Center, Some("r") => TabAlign::Right, Some("dec") => TabAlign::Decimal, _ => TabAlign::Left },
        leader: None, implicit: false,
      }).collect();
      let align = match lp.attrs.get("algn").copied() { Some("ctr") => Align::Center, Some("r") => Align::Right, Some("just" | "justLow") => Align::Both, Some("dist" | "thaiDist") => Align::Distribute, _ => Align::Left };
      let props = Props { align, indent: Indent { left: length("marL"), first_line: length("indent"), right: 0.0 }, spacing, tabs, powerpoint: true, ..Default::default() };
      blocks.push(Block::Paragraph(Paragraph { props, content, label, mark: Some(Rc::new(mark)), ..Default::default() }));
    }
    Ok(blocks)
  }

  /// The bullet: a character in its own font, colour and size, or a number, hanging in the indent.
  fn bullet(&self, lp: &Level, level: usize, text: &Style, scale: f64, counters: &mut Vec<Option<(String, i64)>>) -> Vec<Inline> {
    let get = |name| lp.children.get(name).copied();
    let shown = if let Some(c) = get("a:buChar") { c.attr("char").unwrap_or("•").to_string() } else if let Some(n) = get("a:buAutoNum") {
      let kind = n.attr("type").unwrap_or("arabicPeriod");
      counters.resize(level + 1, None);
      let value = match &counters[level] { Some((k, v)) if k == kind => v + 1, _ => num(Some(n), "startAt").unwrap_or(1.0) as i64 };
      counters[level] = Some((kind.into(), value));
      auto_number(kind, value)
    } else { return Vec::new() };
    let mut style = Style { underline: None, strike: false, link: None, ..text.clone() };
    if let Some(f) = attr(get("a:buFont"), "typeface") { style.family = Some(self.family(f)); }
    if let Some(c) = colour_in(get("a:buClr"), self.ctx, None) { style.color = Some(c.hex); }
    if let Some(v) = num(get("a:buSzPct"), "val") { style.size = text.size.map(|s| s * (v / 100000.0)); } else if let Some(v) = num(get("a:buSzPts"), "val") { style.size = Some(v / 100.0 * scale); }
    let style = Rc::new(style);
    vec![Inline::Text(shown, style.clone()), Inline::Tab(style)]
  }

  /// A text body laid out in the shape's box (less its insets), anchored at its top, middle or bottom.
  fn draw(&self, out: &mut Out, body: &Element, at: Rect) -> Result<(), String> {
    let report = self.ctx.deck.report;
    // The body's properties: the placeholder's on the master and layout, then its own.
    let own = child(Some(body), "a:bodyPr");
    let all: Vec<&Element> = self.chain.iter().filter_map(|l| child(child(l.root, "p:txBody"), "a:bodyPr")).chain(own).collect();
    let get = |name: &str| all.iter().rev().find_map(|e| e.attr(name));
    let inset = |name, usual: f64| get(name).map(js::number).filter(|n| n.is_finite()).unwrap_or(usual) * EMU;
    let (left, top, right, bottom) = (inset("lIns", 91440.0), inset("tIns", 45720.0), inset("rIns", 91440.0), inset("bIns", 45720.0));
    let autofit = child(own, "a:normAutofit");
    let blocks = self.paragraphs(body, num(autofit, "fontScale").map_or(1.0, |v| v / 100000.0), num(autofit, "lnSpcReduction").map_or(0.0, |v| v / 100000.0))?;
    if get("vert").is_some_and(|v| v != "horz") { report.note("Vertical text is shown level."); }
    if get("numCol").is_some_and(|n| js::number(n) > 1.0) { report.note("Text in columns is shown in one column."); }

    let opts = Opts::new(report, 72.0);
    let inner = (at.w - left - right).max(1.0);
    let mut width = inner;
    let mut x = at.x + left;
    if get("wrap") == Some("none") {
      let natural = layout_blocks(&blocks, 1e5, &opts);
      width = natural.items.iter().filter_map(|i| if let Laid::Line { line, .. } = i { Some(line.items.iter().map(|g| g.advance).sum::<f64>() + line.x) } else { None }).fold(inner, f64::max);
      // Unwrapped text wider than its box spills out on the side its alignment points away from.
      if let Some(Block::Paragraph(p)) = blocks.first() { x -= (width - inner) * match p.props.align { Align::Center => 0.5, Align::Right => 1.0, _ => 0.0 }; }
    }
    let laid = layout_blocks(&blocks, width, &opts);
    let y = anchored(get("anchor"), at.top + top, at.h - top - bottom, laid.height);
    flow::draw(out.pdf, out.page, &laid.items, x, y, &mut Pictures::default());
    Ok(())
  }
}

fn anchored(anchor: Option<&str>, top: f64, room: f64, height: f64) -> f64 { top + match anchor { Some("ctr") => (room - height) / 2.0, Some("b") => room - height, _ => 0.0 } }

fn level_props<'a>(styles: &[&'a Element], level: usize, own: El<'a>) -> Level<'a> {
  let name = format!("a:lvl{}pPr", level + 1);
  let mut out = Level::default();
  // A bullet's kind (none, a character, a number) replaces the others; its font, colour and size
  // are separate.
  const SETS: [&[&str]; 4] = [&["a:buNone", "a:buChar", "a:buAutoNum", "a:buBlip"], &["a:buFontTx", "a:buFont"], &["a:buClrTx", "a:buClr"], &["a:buSzTx", "a:buSzPct", "a:buSzPts"]];
  for el in styles.iter().map(|s| child(Some(s), &name)).chain([own]).flatten() {
    out.attrs.extend(el.attrs.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    for c in el.elements() {
      if c.name == "a:defRPr" { out.runs.push(c); continue; }
      for set in SETS { if set.contains(&c.name.as_str()) { for k in set { out.children.remove(k); } } }
      out.children.insert(&c.name, c);
    }
  }
  out
}

/// A numbered paragraph's number: "1.", "(b)", "iv)".
fn auto_number(kind: &str, n: i64) -> String {
  let number = if kind.starts_with("alpha") {
    let (mut s, mut k) = (String::new(), n);
    while k > 0 { s.insert(0, char::from(b'a' + ((k - 1) % 26) as u8)); k = (k - 1) / 26; }
    s
  } else if kind.starts_with("roman") { js::roman(n) } else { n.to_string() };
  let number = if kind.contains("Uc") { number.to_uppercase() } else { number };
  if kind.ends_with("ParenBoth") { format!("({number})") } else if kind.ends_with("ParenR") { format!("{number})") } else if kind.ends_with("Plain") { number } else { format!("{number}.") }
}

// --- Tables --------------------------------------------------------------------------------------

/// Which of the theme's colours a table style has: PowerPoint's default table style, Medium Style 2.
fn medium_style_2(id: &str) -> Option<&'static str> {
  Some(match id {
    "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}" => "accent1", "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE8}" => "accent2", "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}" => "accent3",
    "{00A15C55-8517-42AA-B614-E9B94910E393}" => "accent4", "{7DF18680-E054-41AD-8BC1-D1AEF772440D}" => "accent5", "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}" => "accent6",
    "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}" => "dk1", _ => return None,
  })
}
/// A cell's look from the table's style: its fill, its text's colour and weight, its borders (each a
/// width, all in one colour).
#[derive(Default, Clone)]
struct Look { fill: Option<String>, colour: Option<String>, bold: bool, line: Option<String>, top: f64, bottom: f64 }
struct TableCell<'t> { tc: &'t Element, x: f64, w: f64, look: Look, blocks: Vec<Block>, inset: [f64; 4], rows: usize }

fn draw_table(out: &mut Out, tbl: &Element, at: Rect, ctx: &Ctx) -> Result<(), String> {
  let report = ctx.deck.report;
  let pr = child(Some(tbl), "a:tblPr");
  let flag = |k| matches!(attr(pr, k), Some("1" | "true"));
  let id = text_of(child(pr, "a:tableStyleId"));
  let accent = medium_style_2(id.trim());
  if !id.is_empty() && accent.is_none() { report.note("Some table styles are shown plainly: only PowerPoint’s default (Medium Style 2) is drawn."); }
  let scheme = |name: &str| ctx.scheme.theme.colors.get(name).map_or("#000000", String::as_str);
  let tint = |name: &str, by: f64| hex_of(tinted(rgb_of(scheme(name)), by));
  let grid: Vec<f64> = children(child(Some(tbl), "a:tblGrid"), "a:gridCol").into_iter().map(|g| num(Some(g), "w").unwrap_or(0.0) * EMU).collect();
  let rows = children(Some(tbl), "a:tr");
  let look = |r: usize, c: usize| {
    let Some(accent) = accent else { return Look::default() };
    let white = || Some(scheme("lt1").to_string());
    let banded = flag("bandRow") && (r + usize::from(flag("firstRow"))) % 2 == 0;
    let mut l = Look { fill: Some(tint(accent, if banded { 0.4 } else { 0.2 })), colour: Some(scheme("dk1").into()), bold: false, line: white(), top: 1.0, bottom: 1.0 };
    let (first, last) = (flag("firstRow") && r == 0, flag("lastRow") && r + 1 == rows.len());
    if first || last || (flag("firstCol") && c == 0) || (flag("lastCol") && c + 1 == grid.len()) { l.fill = Some(scheme(accent).into()); l.colour = white(); l.bold = true; }
    if last { l.top = 3.0; }
    if first { l.bottom = 3.0; }
    l
  };
  // Lay out each row's cells; a row is as tall as it says, or as its tallest text needs (a cell over
  // several rows makes the last of them taller if it must).
  let opts = Opts::new(report, 72.0);
  let needs = |cell: &TableCell| layout_blocks(&cell.blocks, cell.width(), &opts).height + cell.inset[1] + cell.inset[3];
  let mut placed: Vec<(f64, Vec<TableCell>)> = Vec::new();
  for (r, tr) in rows.iter().enumerate() {
    let mut height = num(Some(tr), "h").unwrap_or(0.0) * EMU;
    let mut x = at.x;
    let mut cells = Vec::new();
    for (c, tc) in children(Some(tr), "a:tc").into_iter().enumerate() {
      let count = |name| num(Some(tc), name).unwrap_or(1.0).max(1.0) as usize;
      let merged = |name| matches!(tc.attr(name), Some("1" | "true"));
      if !merged("hMerge") && !merged("vMerge") {
        let w: f64 = grid.iter().skip(c).take(count("gridSpan")).sum();
        let look = look(r, c);
        let tc_pr = child(Some(tc), "a:tcPr");
        let inset = [("marL", 91440.0), ("marT", 45720.0), ("marR", 91440.0), ("marB", 45720.0)].map(|(k, usual)| num(tc_pr, k).unwrap_or(usual) * EMU);
        // Not a placeholder: the presentation's default text style (18pt in the Office Theme).
        let text = Text { ctx, chain: &[], ph: None, colour: look.colour.clone(), bold: look.bold };
        let blocks = match child(Some(tc), "a:txBody") { Some(b) => text.paragraphs(b, 1.0, 0.0)?, None => Vec::new() };
        let cell = TableCell { tc, x, w, look, blocks, inset, rows: count("rowSpan") };
        if cell.rows == 1 { height = height.max(needs(&cell)); }
        cells.push(cell);
      }
      x += grid.get(c).copied().unwrap_or(0.0);
    }
    placed.push((height, cells));
  }
  for r in 0..placed.len() {
    let last = |cell: &TableCell| (r + cell.rows).min(placed.len()) - 1;
    let over: Vec<(usize, f64)> = placed[r].1.iter().filter(|c| c.rows > 1).map(|c| (last(c), needs(c) - placed[r..=last(c)].iter().map(|p| p.0).sum::<f64>())).collect();
    for (last, more) in over { placed[last].0 += more.max(0.0); }
  }
  let mut y = at.top;
  for (r, (height, cells)) in placed.iter().enumerate() {
    for cell in cells {
      let pr = child(Some(cell.tc), "a:tcPr");
      let h: f64 = placed[r..].iter().take(cell.rows).map(|p| p.0).sum();
      let fill = fill_in(pr, ctx, None)?.unwrap_or_else(|| cell.look.fill.clone().map(|hex| Fill::Colour(Colour { hex, alpha: 1.0 })));
      paint(out, fill.as_ref(), Rect { x: cell.x, top: y, w: cell.w, h }, ctx)?;
      let laid = layout_blocks(&cell.blocks, cell.width(), &opts);
      let top = anchored(attr(pr, "anchor"), y + cell.inset[1], h - cell.inset[1] - cell.inset[3], laid.height);
      flow::draw(out.pdf, out.page, &laid.items, cell.x + cell.inset[0], top, &mut Pictures::default());
      // Borders: the cell's own lines, else the style's white lines between cells.
      let (x1, x2, y1, y2) = (cell.x, cell.x + cell.w, y, y + h);
      for (name, x1, y1, x2, y2, width) in [("a:lnT", x1, y1, x2, y1, cell.look.top), ("a:lnB", x1, y2, x2, y2, cell.look.bottom), ("a:lnL", x1, y1, x1, y2, 1.0), ("a:lnR", x2, y1, x2, y2, 1.0)] {
        let line = match child(pr, name) {
          Some(ln) => match fill_in(Some(ln), ctx, None)? { Some(Some(Fill::Colour(c))) => Some((blend(&c), num(Some(ln), "w").unwrap_or(12700.0) * EMU)), _ => None },
          None => cell.look.line.clone().map(|c| (c, width)),
        };
        if let Some((colour, width)) = line.filter(|l| l.1 > 0.0) { out.pdf.line(out.page, x1, y1, x2, y2, &colour, width, None); }
      }
    }
    y += height;
  }
  Ok(())
}
impl TableCell<'_> { fn width(&self) -> f64 { (self.w - self.inset[0] - self.inset[2]).max(1.0) } }
