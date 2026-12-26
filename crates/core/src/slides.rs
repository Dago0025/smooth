//! The slides of a PowerPoint document (`.pptx`), as far as a look at them needs: what lies where, in which colours, with
//! which words. Numbers are pixels at 96 dpi. What this does not know it leaves out or shows as a box; it never fails
//! because of it.
use crate::charts::{self, Paint};
use crate::color::{rgb, Color};
use crate::geom::Rect;
use crate::rect;
use crate::zip::Zip;
use roxmltree::{Document, Node};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deck {
    pub size: (f32, f32),
    pub slides: Vec<Slide>,
    /// How many there are, if not all of them are here.
    pub all: usize,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slide {
    pub ground: Fill,
    pub shapes: Vec<Shape>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Fill {
    #[default]
    None,
    Flat(Color),
    /// From one side to the other; `true`: from left to right, not from top to bottom.
    Blend(Vec<(f32, Color)>, bool),
    /// The name of a file in the archive, and what is cut off left, top, right and bottom, as parts of it.
    Picture(String, [f32; 4]),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    To(f32, f32),
    Line(f32, f32),
    Curve([f32; 6]),
    Close,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Form {
    #[default]
    Rect,
    /// With this much of the shorter side as radius.
    Round(f32),
    Ellipse,
    /// Lines within a square of 1, stretched to the size of the shape.
    Path(Vec<Seg>),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub r: Rect,
    /// Degrees, clockwise.
    pub turn: f32,
    pub form: Form,
    pub fill: Fill,
    pub line: Option<(Color, f32)>,
    pub text: Option<Text>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Start,
    Middle,
    End,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub paras: Vec<Para>,
    /// Where it sits, from top to bottom.
    pub at: Side,
    /// Room kept free: left, top, right, bottom.
    pub inset: [f32; 4],
    pub wrap: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Para {
    pub runs: Vec<Run>,
    pub side: Side,
    /// How far in the text is, and how much further left its first line begins.
    pub left: f32,
    pub hang: f32,
    pub bullet: Option<Run>,
    pub before: f32,
    pub after: f32,
    /// Of the height of a line.
    pub spacing: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Color,
    pub font: String,
}

/// More slides than this nobody looks through in a preview.
const SLIDES: usize = 300;
const EMU: f32 = 9525.0;

type N<'a> = Node<'a, 'a>;

/// The first child of that name, whatever its namespace is called.
fn child<'a>(n: N<'a>, name: &str) -> Option<N<'a>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}
fn all<'a>(n: N<'a>, name: &'static str) -> impl Iterator<Item = N<'a>> {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == name)
}
fn path<'a>(n: N<'a>, names: &[&str]) -> Option<N<'a>> {
    names.iter().try_fold(n, |n, name| child(n, name))
}
fn num(n: N, name: &str) -> Option<f32> {
    n.attribute(name)?.parse::<f32>().ok().filter(|v| v.is_finite())
}
fn yes(v: &str) -> bool {
    matches!(v, "1" | "true")
}
/// An attribute of the namespace of relations: `r:embed`.
fn link<'a>(n: N<'a>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name && a.namespace().is_some_and(|s| s.ends_with("/relationships"))).map(|a| a.value())
}

/// A file of the archive with the files it points to.
struct Part {
    text: String,
    /// By their id: the kind, and the name in the archive.
    links: HashMap<String, (String, String)>,
}
impl Part {
    fn read(z: &Zip, name: &str) -> Option<Part> {
        let (dir, file) = name.rsplit_once('/').unwrap_or(("", name));
        let mut links = HashMap::new();
        if let Some(t) = z.text(&format!("{dir}/_rels/{file}.rels")) {
            if let Ok(d) = Document::parse(&t) {
                for r in d.root_element().children().filter(|r| r.is_element() && r.attribute("TargetMode") != Some("External")) {
                    if let (Some(id), Some(kind), Some(to)) = (r.attribute("Id"), r.attribute("Type"), r.attribute("Target")) {
                        links.insert(id.to_string(), (kind.rsplit('/').next().unwrap_or("").to_string(), join(dir, to)));
                    }
                }
            }
        }
        Some(Part { text: z.text(name)?, links })
    }
    fn of(&self, kind: &str) -> Option<&str> {
        self.links.values().find(|l| l.0 == kind).map(|l| l.1.as_str())
    }
    fn at(&self, id: &str) -> Option<&str> {
        self.links.get(id).map(|l| l.1.as_str())
    }
}
/// `../media/a.png` seen from `ppt/slides`.
fn join(dir: &str, to: &str) -> String {
    if let Some(t) = to.strip_prefix('/') {
        return t.into();
    }
    let mut p: Vec<&str> = dir.split('/').filter(|d| !d.is_empty()).collect();
    for s in to.split('/') {
        match s {
            ".." => {
                p.pop();
            }
            "." | "" => {}
            s => p.push(s),
        }
    }
    p.join("/")
}

/// Colours and typefaces of a design.
#[derive(Clone, Default)]
struct Theme {
    colors: HashMap<String, Color>,
    major: String,
    minor: String,
}
impl Theme {
    fn read(d: &Document) -> Theme {
        let mut t = Theme::default();
        let Some(e) = child(d.root_element(), "themeElements") else { return t };
        if let Some(s) = child(e, "clrScheme") {
            for c in s.children().filter(Node::is_element) {
                if let Some(v) = plain(c) {
                    t.colors.insert(c.tag_name().name().to_string(), v);
                }
            }
        }
        let font = |k| path(e, &["fontScheme", k, "latin"]).and_then(|l| l.attribute("typeface")).unwrap_or("").to_string();
        (t.major, t.minor) = (font("majorFont"), font("minorFont"));
        t
    }
    fn font(&self, name: &str) -> String {
        match name {
            "+mj-lt" => self.major.clone(),
            "+mn-lt" => self.minor.clone(),
            n if n.starts_with('+') => String::new(),
            n => n.into(),
        }
    }
}
fn hex(s: &str) -> Option<Color> {
    u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6).map(rgb)
}
/// A colour that needs no design: `srgbClr`, `sysClr`, `prstClr` in `n`.
fn plain(n: N) -> Option<Color> {
    n.children().filter(Node::is_element).find_map(|c| match c.tag_name().name() {
        "srgbClr" => hex(c.attribute("val")?),
        "sysClr" => hex(c.attribute("lastClr")?),
        "prstClr" => Some(match c.attribute("val")? {
            "white" => rgb(0xffffff),
            "black" => rgb(0),
            "red" => rgb(0xff0000),
            "green" => rgb(0x008000),
            "blue" => rgb(0x0000ff),
            "yellow" => rgb(0xffff00),
            "orange" => rgb(0xffa500),
            _ => rgb(0x808080),
        }),
        _ => None,
    })
}

/// Office mixes these two by the amount of light, not by the numbers of the colour.
fn by_light(c: Color, f: impl Fn(f32) -> f32) -> Color {
    let one = |v: f32| {
        let l = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        let l = f(l).clamp(0.0, 1.0);
        if l <= 0.003_130_8 {
            l * 12.92
        } else {
            1.055 * l.powf(1.0 / 2.4) - 0.055
        }
    };
    Color { r: one(c.r), g: one(c.g), b: one(c.b), a: c.a }
}

/// Everything a slide takes its looks from, the nearest first.
struct Look<'a> {
    theme: &'a Theme,
    /// How the design calls its colours: `bg1` is `lt1`.
    names: HashMap<String, String>,
    layout: Option<N<'a>>,
    master: Option<N<'a>>,
    /// What texts look like that say nothing about it.
    text: Option<N<'a>>,
}
impl<'a> Look<'a> {
    fn color_named(&self, n: &str) -> Option<Color> {
        let n = self.names.get(n).map_or(n, |s| s.as_str());
        let n = match n {
            "bg1" => "lt1",
            "tx1" => "dk1",
            "bg2" => "lt2",
            "tx2" => "dk2",
            n => n,
        };
        self.theme.colors.get(n).copied()
    }
    /// The colour in `n`, made lighter or darker as it says. `own` stands for the colour of the shape's style.
    fn color(&self, n: N, own: Option<Color>) -> Option<Color> {
        let e = n.children().find(|c| c.is_element() && c.tag_name().name().ends_with("Clr"))?;
        let mut c = match e.tag_name().name() {
            "schemeClr" => match e.attribute("val")? {
                "phClr" => own?,
                v => self.color_named(v)?,
            },
            _ => plain(n)?,
        };
        for m in e.children().filter(Node::is_element) {
            let Some(v) = num(m, "val").map(|v| v / 100_000.0) else { continue };
            let (h, s, l) = c.hsl();
            let a = c.a;
            c = match m.tag_name().name() {
                "lumMod" => Color::from_hsl(h, s, (l * v).clamp(0.0, 1.0)).alpha(a),
                "lumOff" => Color::from_hsl(h, s, (l + v).clamp(0.0, 1.0)).alpha(a),
                "satMod" => Color::from_hsl(h, (s * v).clamp(0.0, 1.0), l).alpha(a),
                "shade" => by_light(c, |x| x * v),
                "tint" => by_light(c, |x| 1.0 - (1.0 - x) * v),
                "alpha" => c.alpha(v.clamp(0.0, 1.0)),
                _ => c,
            };
        }
        Some(c)
    }
    /// The filling said in `n`; `None` if nothing is said.
    fn fill(&self, n: N, own: Option<Color>, part: &Part) -> Option<Fill> {
        n.children().filter(Node::is_element).find_map(|f| match f.tag_name().name() {
            "noFill" => Some(Fill::None),
            "solidFill" => Some(self.color(f, own).map_or(Fill::None, Fill::Flat)),
            "gradFill" => {
                let mut s: Vec<(f32, Color)> = child(f, "gsLst").into_iter().flat_map(|l| all(l, "gs")).filter_map(|g| Some((num(g, "pos")? / 100_000.0, self.color(g, own)?))).collect();
                s.sort_by(|a, b| a.0.total_cmp(&b.0));
                let angle = child(f, "lin").and_then(|l| num(l, "ang")).unwrap_or(5_400_000.0) / 60_000.0;
                let turned = angle.rem_euclid(360.0);
                let across = !(45.0..135.0).contains(&(turned % 180.0));
                if (135.0..315.0).contains(&turned) {
                    s = s.into_iter().rev().map(|(p, c)| (1.0 - p, c)).collect();
                }
                (!s.is_empty()).then_some(Fill::Blend(s, across))
            }
            "blipFill" => self.picture(f, part),
            "pattFill" => child(f, "bgClr").and_then(|b| self.color(b, own)).map(Fill::Flat),
            _ => None,
        })
    }
    fn picture(&self, f: N, part: &Part) -> Option<Fill> {
        let name = part.at(link(child(f, "blip")?, "embed")?)?;
        let cut = child(f, "srcRect").map_or([0.0; 4], |r| ["l", "t", "r", "b"].map(|k| num(r, k).unwrap_or(0.0) / 100_000.0));
        Some(Fill::Picture(name.into(), cut))
    }
}

/// From the units of a group to those of the slide.
#[derive(Clone, Copy)]
struct Scale {
    x: f32,
    y: f32,
    kx: f32,
    ky: f32,
}
impl Scale {
    const NONE: Scale = Scale { x: 0.0, y: 0.0, kx: 1.0 / EMU, ky: 1.0 / EMU };
    fn rect(&self, off: N, ext: N, names: [&str; 2]) -> Option<Rect> {
        let r = rect(self.x + num(off, names[0])? * self.kx, self.y + num(off, names[1])? * self.ky, num(ext, "cx")? * self.kx, num(ext, "cy")? * self.ky);
        (r.w >= 0.0 && r.h >= 0.0).then_some(r)
    }
}
fn place(x: N, s: Scale) -> Option<Rect> {
    s.rect(child(x, "off")?, child(x, "ext")?, ["x", "y"])
}

pub fn read(b: &[u8]) -> Option<Deck> {
    let z = Zip::open(b)?;
    let main = z
        .text("_rels/.rels")
        .and_then(|t| Document::parse(&t).ok()?.descendants().find(|n| n.attribute("Type").is_some_and(|t| t.ends_with("/officeDocument")))?.attribute("Target").map(|t| join("", t)));
    let main = Part::read(&z, main.as_deref().unwrap_or("ppt/presentation.xml"))?;
    let doc = Document::parse(&main.text).ok()?;
    let root = doc.root_element();
    let size = child(root, "sldSz").and_then(|s| Some((num(s, "cx")? / EMU, num(s, "cy")? / EMU))).filter(|s| s.0 > 1.0 && s.1 > 1.0).unwrap_or((960.0, 540.0));
    let names: Vec<&str> = child(root, "sldIdLst").into_iter().flat_map(|l| all(l, "sldId")).filter_map(|s| main.at(link(s, "id")?)).collect();
    if names.is_empty() {
        return None;
    }
    let mut kept = HashMap::new();
    let slides = names.iter().take(SLIDES).map(|n| slide(&z, n, child(root, "defaultTextStyle"), size, &mut kept).unwrap_or_default()).collect();
    Some(Deck { size, slides, all: names.len() })
}

/// A layout with its master and design; many slides share one.
struct Base {
    layout: Option<Part>,
    master: Option<Part>,
    theme: Theme,
}
fn slide(z: &Zip, name: &str, text: Option<N>, size: (f32, f32), kept: &mut HashMap<String, Base>) -> Option<Slide> {
    let part = Part::read(z, name)?;
    let doc = Document::parse(&part.text).ok()?;
    let key = part.of("slideLayout").unwrap_or("").to_string();
    let base = kept.entry(key.clone()).or_insert_with(|| {
        let layout = Part::read(z, &key);
        let master = layout.as_ref().and_then(|l| Part::read(z, l.of("slideMaster")?));
        let theme = master.as_ref().and_then(|m| Some(Theme::read(&Document::parse(&z.text(m.of("theme")?)?).ok()?))).unwrap_or_default();
        Base { layout, master, theme }
    });
    let ld = base.layout.as_ref().and_then(|p| Document::parse(&p.text).ok());
    let md = base.master.as_ref().and_then(|p| Document::parse(&p.text).ok());
    build(z, &part, doc.root_element(), base, ld.as_ref().map(Document::root_element), md.as_ref().map(Document::root_element), text, size)
}
#[allow(clippy::too_many_arguments)]
fn build<'a>(z: &Zip, part: &Part, s: N<'a>, base: &'a Base, layout: Option<N<'a>>, master: Option<N<'a>>, text: Option<N<'a>>, size: (f32, f32)) -> Option<Slide> {
    // The slide, or else its layout, may call the colours differently.
    let over = [Some(s), layout].into_iter().flatten().find_map(|n| path(n, &["clrMapOvr", "overrideClrMapping"]));
    let map = over.or_else(|| child(master?, "clrMap"));
    let names = map.into_iter().flat_map(|m| m.attributes()).map(|a| (a.name().to_string(), a.value().to_string())).collect();
    let look = Look { theme: &base.theme, names, layout, master, text };
    let mut out = Slide { ground: Fill::Flat(look.color_named("bg1").unwrap_or(Color::WHITE)), shapes: vec![] };
    let layers = [(Some(s), Some(part)), (layout, base.layout.as_ref()), (master, base.master.as_ref())];
    for (n, p) in layers {
        let (Some(bg), Some(p)) = (n.and_then(|n| path(n, &["cSld", "bg"])), p) else { continue };
        let own = child(bg, "bgRef").and_then(|r| look.color(r, None));
        if let Some(f) = child(bg, "bgPr").and_then(|b| look.fill(b, None, p)).or(own.map(Fill::Flat)) {
            out.ground = f;
            break;
        }
    }
    let shows = |n: Option<N>| n.is_none_or(|n| n.attribute("showMasterSp").is_none_or(yes));
    let mut draw = |n: Option<N<'a>>, p: Option<&Part>, below: bool| {
        if let (Some(t), Some(p)) = (n.and_then(|n| path(n, &["cSld", "spTree"])), p) {
            tree(z, &look, p, t, Scale::NONE, below, 0, &mut out.shapes);
        }
    };
    if shows(Some(s)) {
        if shows(layout) {
            draw(master, base.master.as_ref(), true);
        }
        draw(layout, base.layout.as_ref(), true);
    }
    draw(Some(s), Some(part), false);
    // What lies wholly outside is for the author only.
    out.shapes.retain(|s| s.turn != 0.0 || s.r.x < size.0 && s.r.y < size.1 && s.r.right() >= 0.0 && s.r.bottom() >= 0.0);
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn tree<'a>(z: &Zip, look: &Look<'a>, part: &Part, t: N<'a>, s: Scale, below: bool, depth: usize, out: &mut Vec<Shape>) {
    // Groups in groups in groups: somebody is playing.
    if depth > 20 || out.len() > 5000 {
        return;
    }
    for n in t.children().filter(Node::is_element) {
        let hidden = n.children().filter(Node::is_element).find_map(|c| child(c, "cNvPr")).is_some_and(|c| c.attribute("hidden").is_some_and(yes));
        if hidden {
            continue;
        }
        match n.tag_name().name() {
            "sp" | "cxnSp" | "pic" => out.extend(shape(look, part, n, s, below)),
            "grpSp" => {
                let inner = path(n, &["grpSpPr", "xfrm"]).and_then(|x| {
                    let to = place(x, s)?;
                    let (o, e) = (child(x, "chOff")?, child(x, "chExt")?);
                    let k = |to: f32, from: f32| if from > 0.0 { to / from } else { 0.0 };
                    let (kx, ky) = (k(to.w, num(e, "cx")?), k(to.h, num(e, "cy")?));
                    Some(Scale { x: to.x - num(o, "x")? * kx, y: to.y - num(o, "y")? * ky, kx, ky })
                });
                tree(z, look, part, n, inner.unwrap_or(s), below, depth + 1, out);
            }
            "graphicFrame" => {
                let Some(r) = child(n, "xfrm").and_then(|x| place(x, s)) else { continue };
                let data = path(n, &["graphic", "graphicData"]);
                if let Some(t) = data.and_then(|d| child(d, "tbl")) {
                    table(look, part, t, r, s, out);
                } else if !diagram(z, look, part, r, data, depth, out) && !chart(z, look, part, r, data, out) {
                    // Something with a program of its own.
                    let line = look.color_named("tx1").unwrap_or(Color::BLACK).alpha(0.25);
                    out.push(Shape { r, line: Some((line, 1.0)), fill: Fill::Flat(line.alpha(0.05)), ..Default::default() });
                }
            }
            // Something new, and next to it the same for programs that do not know it.
            "AlternateContent" => {
                let known = |c: N| c.descendants().any(|d| matches!(d.tag_name().name(), "sp" | "pic" | "grpSp" | "tbl"));
                let one = child(n, "Fallback").filter(|c| known(*c)).or(child(n, "Choice"));
                if let Some(c) = one {
                    tree(z, look, part, c, s, below, depth + 1, out);
                }
            }
            _ => {}
        }
    }
}
fn chart(z: &Zip, look: &Look, part: &Part, r: Rect, data: Option<N>, out: &mut Vec<Shape>) -> bool {
    let name = data.and_then(|d| part.at(link(child(d, "chart")?, "id")?));
    let Some(text) = name.and_then(|n| z.text(n)) else { return false };
    let Ok(d) = Document::parse(&text) else { return false };
    let color = |n: N| look.fill_color(n);
    let accents = [1, 2, 3, 4, 5, 6].map(|i| look.color_named(&format!("accent{i}")).unwrap_or(rgb(0x4472c4)));
    let paint = Paint { color: &color, accents, text: look.color_named("tx1").unwrap_or(Color::BLACK), font: look.theme.minor.clone() };
    let v = charts::draw(d.root_element(), r, &paint);
    let some = !v.is_empty();
    out.extend(v);
    some
}
/// SmartArt comes with a drawing of itself.
fn diagram(z: &Zip, look: &Look, part: &Part, r: Rect, data: Option<N>, depth: usize, out: &mut Vec<Shape>) -> bool {
    if data.is_none_or(|d| child(d, "relIds").is_none()) {
        return false;
    }
    // Which of several drawings it is says only the number at the end of the name of its data.
    let number = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let id = data.and_then(|d| part.at(link(child(d, "relIds")?, "dm")?)).map(number);
    let name = part.links.values().filter(|l| l.0 == "diagramDrawing").find(|l| Some(number(&l.1)) == id).or(part.links.values().find(|l| l.0 == "diagramDrawing"));
    let Some(p) = name.and_then(|l| Part::read(z, &l.1)) else { return false };
    let Ok(d) = Document::parse(&p.text) else { return false };
    let Some(t) = child(d.root_element(), "spTree") else { return false };
    // It has no layout, but the colours of the slide.
    let look = Look { theme: look.theme, names: look.names.clone(), layout: None, master: None, text: None };
    tree(z, &look, &p, t, Scale { x: r.x, y: r.y, ..Scale::NONE }, false, depth + 1, out);
    true
}

/// The kind and number of a place the layout has reserved.
fn holder<'a>(n: N<'a>) -> Option<(&'a str, Option<&'a str>)> {
    let p = n.children().filter(Node::is_element).find_map(|c| path(c, &["nvPr", "ph"]))?;
    Some((p.attribute("type").unwrap_or("body"), p.attribute("idx")))
}
fn same_kind(a: &str, b: &str) -> bool {
    let k = |s: &str| match s {
        "ctrTitle" => "title".to_string(),
        "subTitle" | "obj" => "body".to_string(),
        s => s.to_string(),
    };
    k(a) == k(b)
}
fn reserved<'a>(root: Option<N<'a>>, kind: &str, idx: Option<&str>) -> Option<N<'a>> {
    let t = path(root?, &["cSld", "spTree"])?;
    let those: Vec<_> = t.descendants().filter(|n| matches!(n.tag_name().name(), "sp" | "pic")).filter_map(|n| Some((n, holder(n)?))).collect();
    let by_number = those.iter().find(|(_, h)| idx.is_some() && h.1 == idx);
    by_number.or_else(|| those.iter().find(|(_, h)| same_kind(h.0, kind))).map(|t| t.0)
}

fn shape<'a>(look: &Look<'a>, part: &Part, n: N<'a>, s: Scale, below: bool) -> Option<Shape> {
    let ph = holder(n);
    // Places for text are only shown where a slide has put something in them.
    if below && ph.is_some() {
        return None;
    }
    let (on_layout, on_master) = match ph {
        Some((kind, idx)) => {
            let l = reserved(look.layout, kind, idx);
            // The master knows only the kinds, and the layout may know better which.
            let kind = l.and_then(holder).map_or(kind, |h| h.0);
            (l, reserved(look.master, kind, None))
        }
        None => (None, None),
    };
    let family: Vec<N> = [Some(n), on_layout, on_master].into_iter().flatten().collect();
    let pr = |name: &str| family.iter().filter_map(|f| child(*f, "spPr")).find_map(|p| child(p, name));
    let x = pr("xfrm")?;
    // What the slide does not say itself is in the units of the slide, not of a group.
    let own = path(n, &["spPr", "xfrm"]).is_some();
    let mut r = place(x, if own { s } else { Scale::NONE })?;
    let turn = num(x, "rot").unwrap_or(0.0) / 60_000.0;
    let (fh, fv) = (x.attribute("flipH").is_some_and(yes), x.attribute("flipV").is_some_and(yes));
    let style = child(n, "style");
    let of_style = |k: &str| style.and_then(|s| child(s, k)).filter(|r| r.attribute("idx") != Some("0")).and_then(|r| look.color(r, None));
    let own_pr = child(n, "spPr");
    let mut fill = family.iter().filter_map(|f| child(*f, "spPr")).find_map(|p| look.fill(p, of_style("fillRef"), part));
    if fill.is_none() {
        fill = of_style("fillRef").map(Fill::Flat);
    }
    if n.tag_name().name() == "pic" {
        // A film shows its picture, too.
        fill = child(n, "blipFill").and_then(|f| look.picture(f, part)).or(fill);
    }
    let ln = own_pr.and_then(|p| child(p, "ln")).or_else(|| pr("ln"));
    let width = ln.and_then(|l| num(l, "w")).unwrap_or(9525.0) / EMU;
    let color = match ln.and_then(|l| look.fill(l, of_style("lnRef"), part)) {
        Some(Fill::Flat(c)) => Some(c),
        Some(Fill::Blend(v, _)) => v.first().map(|s| s.1),
        Some(_) => None,
        None => of_style("lnRef"),
    };
    let straight = n.tag_name().name() == "cxnSp";
    let mut form = pr("custGeom").map(custom).unwrap_or_else(|| pr("prstGeom").map_or(Form::Rect, |g| preset(g, r)));
    if straight && form == Form::Rect {
        form = Form::Path(vec![Seg::To(0.0, 0.0), Seg::Line(1.0, 1.0)]);
    }
    if let (Form::Path(p), true) = (&mut form, fh || fv) {
        flip(p, fh, fv);
    }
    if straight || matches!(&form, Form::Path(p) if !p.contains(&Seg::Close)) {
        fill = None;
    }
    let color = color.map(|c| (c, width.max(0.75)));
    let text = child(n, "txBody").and_then(|t| words(look, t, &family, ph.map(|p| p.0), style.and_then(|s| child(s, "fontRef")).and_then(|f| look.color(f, None))));
    let fill = fill.unwrap_or_default();
    if fill == Fill::None && color.is_none() && text.is_none() {
        return None;
    }
    // A line has no height, but it is there.
    if r.w == 0.0 && r.h == 0.0 {
        return None;
    }
    (r.w, r.h) = (r.w.max(0.01), r.h.max(0.01));
    Some(Shape { r, turn, form, fill, line: color, text })
}
fn flip(p: &mut [Seg], h: bool, v: bool) {
    let f = |x: &mut f32, y: &mut f32| {
        if h {
            *x = 1.0 - *x;
        }
        if v {
            *y = 1.0 - *y;
        }
    };
    for s in p {
        match s {
            Seg::To(x, y) | Seg::Line(x, y) => f(x, y),
            Seg::Curve([a, b, c, d, e, g]) => {
                f(a, b);
                f(c, d);
                f(e, g);
            }
            Seg::Close => {}
        }
    }
}
fn preset(g: N, r: Rect) -> Form {
    let adj = |i: usize, or: f32| {
        let l = child(g, "avLst").and_then(|l| all(l, "gd").nth(i)).and_then(|a| a.attribute("fmla")?.strip_prefix("val ")?.trim().parse::<f32>().ok());
        l.unwrap_or(or) / 100_000.0
    };
    let poly = |v: &[(f32, f32)]| {
        let mut p: Vec<Seg> = v.iter().enumerate().map(|(i, p)| if i == 0 { Seg::To(p.0, p.1) } else { Seg::Line(p.0, p.1) }).collect();
        p.push(Seg::Close);
        Form::Path(p)
    };
    // Points of arrows are as deep as a part of the shorter side.
    let ss = r.w.min(r.h);
    let (dx, dy) = (|a: f32| (a * ss / r.w.max(1.0)).clamp(0.0, 1.0), |a: f32| (a * ss / r.h.max(1.0)).clamp(0.0, 1.0));
    match g.attribute("prst").unwrap_or("rect") {
        "roundRect" => Form::Round(adj(0, 16_667.0).clamp(0.0, 0.5)),
        "round2SameRect" | "round1Rect" | "round2DiagRect" | "flowChartAlternateProcess" => Form::Round(0.1),
        "flowChartTerminator" => Form::Round(0.5),
        "ellipse" | "flowChartConnector" => Form::Ellipse,
        "line" | "straightConnector1" => Form::Path(vec![Seg::To(0.0, 0.0), Seg::Line(1.0, 1.0)]),
        "bentConnector2" => Form::Path(vec![Seg::To(0.0, 0.0), Seg::Line(1.0, 0.0), Seg::Line(1.0, 1.0)]),
        "bentConnector3" => {
            let a = adj(0, 50_000.0);
            Form::Path(vec![Seg::To(0.0, 0.0), Seg::Line(a, 0.0), Seg::Line(a, 1.0), Seg::Line(1.0, 1.0)])
        }
        "curvedConnector3" => Form::Path(vec![Seg::To(0.0, 0.0), Seg::Curve([0.5, 0.0, 0.5, 1.0, 1.0, 1.0])]),
        "triangle" | "flowChartExtract" => poly(&[(adj(0, 50_000.0), 0.0), (1.0, 1.0), (0.0, 1.0)]),
        "rtTriangle" => poly(&[(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
        "diamond" | "flowChartDecision" => poly(&[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]),
        "parallelogram" | "flowChartInputOutput" => {
            let a = dx(adj(0, 25_000.0));
            poly(&[(a, 0.0), (1.0, 0.0), (1.0 - a, 1.0), (0.0, 1.0)])
        }
        "trapezoid" => {
            let a = dx(adj(0, 25_000.0)).min(0.5);
            poly(&[(a, 0.0), (1.0 - a, 0.0), (1.0, 1.0), (0.0, 1.0)])
        }
        "hexagon" => {
            let a = dx(adj(0, 25_000.0)).min(0.5);
            poly(&[(a, 0.0), (1.0 - a, 0.0), (1.0, 0.5), (1.0 - a, 1.0), (a, 1.0), (0.0, 0.5)])
        }
        "homePlate" => {
            let a = 1.0 - dx(adj(0, 50_000.0));
            poly(&[(0.0, 0.0), (a, 0.0), (1.0, 0.5), (a, 1.0), (0.0, 1.0)])
        }
        "chevron" => {
            let a = dx(adj(0, 50_000.0));
            poly(&[(0.0, 0.0), (1.0 - a, 0.0), (1.0, 0.5), (1.0 - a, 1.0), (0.0, 1.0), (a, 0.5)])
        }
        k @ ("rightArrow" | "leftArrow") => {
            let (t, a) = (0.5 - adj(0, 50_000.0).min(1.0) / 2.0, 1.0 - dx(adj(1, 50_000.0)));
            let mut p = [(0.0, t), (a, t), (a, 0.0), (1.0, 0.5), (a, 1.0), (a, 1.0 - t), (0.0, 1.0 - t)];
            if k == "leftArrow" {
                p.iter_mut().for_each(|p| p.0 = 1.0 - p.0);
            }
            poly(&p)
        }
        k @ ("downArrow" | "upArrow") => {
            let (t, a) = (0.5 - adj(0, 50_000.0).min(1.0) / 2.0, 1.0 - dy(adj(1, 50_000.0)));
            let mut p = [(t, 0.0), (t, a), (0.0, a), (0.5, 1.0), (1.0, a), (1.0 - t, a), (1.0 - t, 0.0)];
            if k == "upArrow" {
                p.iter_mut().for_each(|p| p.1 = 1.0 - p.1);
            }
            poly(&p)
        }
        "star5" => {
            let p: Vec<_> = (0..10)
                .map(|i| {
                    let (a, r) = (i as f32 * std::f32::consts::PI / 5.0, if i % 2 == 0 { 0.5 } else { 0.2 });
                    (0.5 + a.sin() * r, 0.5 - a.cos() * r)
                })
                .collect();
            poly(&p)
        }
        _ => Form::Rect,
    }
}
/// A shape drawn by hand. Where its points are worked out by formulas it is taken for a box.
fn custom(g: N) -> Form {
    let mut out = vec![];
    for p in child(g, "pathLst").into_iter().flat_map(|l| all(l, "path")) {
        let (Some(w), Some(h)) = (num(p, "w").filter(|w| *w > 0.0), num(p, "h").filter(|h| *h > 0.0)) else { return Form::Rect };
        let mut last = (0.0, 0.0);
        for c in p.children().filter(Node::is_element) {
            let v: Vec<(f32, f32)> = all(c, "pt").filter_map(|q| Some((num(q, "x")? / w, num(q, "y")? / h))).collect();
            match (c.tag_name().name(), &v[..]) {
                ("moveTo", [a]) => out.push(Seg::To(a.0, a.1)),
                ("lnTo", [a]) => out.push(Seg::Line(a.0, a.1)),
                ("cubicBezTo", [a, b, c]) => out.push(Seg::Curve([a.0, a.1, b.0, b.1, c.0, c.1])),
                ("quadBezTo", [a, b]) => {
                    let k = |p: f32, q: f32| p + (q - p) * 2.0 / 3.0;
                    out.push(Seg::Curve([k(last.0, a.0), k(last.1, a.1), k(b.0, a.0), k(b.1, a.1), b.0, b.1]));
                }
                ("arcTo", _) => {
                    let (Some(rw), Some(rh), Some(from), Some(by)) = (num(c, "wR"), num(c, "hR"), num(c, "stAng"), num(c, "swAng")) else { return Form::Rect };
                    let (rw, rh) = (rw / w, rh / h);
                    let (from, by) = ((from / 60_000.0).to_radians(), (by / 60_000.0).to_radians());
                    let mid = (last.0 - rw * from.cos(), last.1 - rh * from.sin());
                    let n = (by.abs() / 0.1).ceil().clamp(1.0, 80.0) as usize;
                    for i in 1..=n {
                        let a = from + by * i as f32 / n as f32;
                        last = (mid.0 + rw * a.cos(), mid.1 + rh * a.sin());
                        out.push(Seg::Line(last.0, last.1));
                    }
                }
                ("close", _) => out.push(Seg::Close),
                _ => return Form::Rect,
            }
            if let Some(l) = v.last() {
                last = *l;
            }
        }
    }
    if matches!(out.first(), Some(Seg::To(..))) {
        Form::Path(out)
    } else {
        Form::Rect
    }
}

fn table(look: &Look, part: &Part, t: N, r: Rect, s: Scale, out: &mut Vec<Shape>) {
    let cols: Vec<f32> = child(t, "tblGrid").into_iter().flat_map(|g| all(g, "gridCol")).map(|c| num(c, "w").unwrap_or(0.0) * s.kx).collect();
    let rows: Vec<N> = all(t, "tr").collect();
    let heights: Vec<f32> = rows.iter().map(|t| num(*t, "h").unwrap_or(0.0) * s.ky).collect();
    let says = |k: &str| child(t, "tblPr").and_then(|p| p.attribute(k)).is_some_and(yes);
    let (first, bands) = (says("firstRow"), says("bandRow"));
    // The styles of tables are not in the document; nearly all of them are these colours.
    let styled = path(t, &["tblPr", "tableStyleId"]).is_some_and(|i| i.text() != Some("{2D5ABB26-0587-4C30-8999-92F81FD0307C}"));
    let accent = look.color_named("accent1").unwrap_or(rgb(0x4472c4));
    let mut y = r.y;
    for (i, tr) in rows.iter().enumerate() {
        let mut x = r.x;
        for (j, tc) in all(*tr, "tc").enumerate() {
            let w = cols.get(j).copied().unwrap_or(0.0);
            let span = |k: &str| num(tc, k).map_or(1, |n| (n as usize).clamp(1, 100));
            let covered = tc.attribute("hMerge").is_some_and(yes) || tc.attribute("vMerge").is_some_and(yes);
            if !covered {
                let cell = rect(x, y, cols.iter().skip(j).take(span("gridSpan")).sum(), heights.iter().skip(i).take(span("rowSpan")).sum());
                let pr = child(tc, "tcPr");
                let head = styled && first && i == 0;
                let fill = pr.and_then(|p| look.fill(p, None, part)).unwrap_or(match () {
                    _ if head => Fill::Flat(accent),
                    _ if styled && bands && (i + first as usize).is_multiple_of(2) => Fill::Flat(accent.mix(Color::WHITE, 0.75)),
                    _ if styled => Fill::Flat(accent.mix(Color::WHITE, 0.88)),
                    _ => Fill::None,
                });
                let edge = if styled { Color::WHITE } else { look.color_named("tx1").unwrap_or(Color::BLACK) };
                let mut text = child(tc, "txBody").and_then(|b| words(look, b, &[], None, Some(if head { Color::WHITE } else { look.color_named("tx1").unwrap_or(Color::BLACK) })));
                if let Some(t) = &mut text {
                    let m = |k: &str, or: f32| pr.and_then(|p| num(p, k)).unwrap_or(or) / EMU;
                    t.inset = [m("marL", 91_440.0), m("marT", 45_720.0), m("marR", 91_440.0), m("marB", 45_720.0)];
                    t.at = pr.and_then(|p| p.attribute("anchor")).map_or(Side::Start, anchor);
                    if head {
                        t.paras.iter_mut().flat_map(|p| &mut p.runs).for_each(|r| r.bold = true);
                    }
                }
                out.push(Shape { r: cell, fill, line: Some((edge, 1.0)), text, ..Default::default() });
            }
            x += w;
        }
        y += heights[i];
    }
}

fn anchor(a: &str) -> Side {
    match a {
        "ctr" => Side::Middle,
        "b" => Side::End,
        _ => Side::Start,
    }
}
fn words<'a>(look: &Look<'a>, body: N<'a>, family: &[N<'a>], ph: Option<&str>, of_style: Option<Color>) -> Option<Text> {
    let bodies: Vec<N> = std::iter::once(body).chain(family.iter().skip(1).filter_map(|f| child(*f, "txBody"))).collect();
    let prs: Vec<N> = bodies.iter().filter_map(|b| child(*b, "bodyPr")).collect();
    let said = |k: &str| prs.iter().find_map(|p| p.attribute(k));
    let inset = |k: &str, or: f32| said(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(or) / EMU;
    let shrunk = prs.iter().find_map(|p| child(*p, "normAutofit"));
    let small = shrunk.and_then(|a| num(a, "fontScale")).map_or(1.0, |v| v / 100_000.0);
    let less = shrunk.and_then(|a| num(a, "lnSpcReduction")).map_or(0.0, |v| v / 100_000.0);
    // Where to look for what a paragraph does not say, the nearest first.
    let mut lists: Vec<N> = bodies.iter().filter_map(|b| child(*b, "lstStyle")).collect();
    let general = look.master.and_then(|m| child(m, "txStyles"));
    let kind = match ph {
        Some("title" | "ctrTitle") => "titleStyle",
        Some("body" | "subTitle" | "obj") => "bodyStyle",
        _ => "otherStyle",
    };
    lists.extend(general.and_then(|g| child(g, kind)));
    lists.extend(look.text);
    let title = kind == "titleStyle";
    let mut counts = [0u32; 9];
    let mut paras = vec![];
    for p in all(body, "p") {
        let own = child(p, "pPr");
        let level = own.and_then(|o| num(o, "lvl")).map_or(0, |l| (l as usize).min(8));
        let name = format!("lvl{}pPr", level + 1);
        let chain: Vec<N> = own.into_iter().chain(lists.iter().filter_map(|l| child(*l, &name))).collect();
        let attr = |k: &str| chain.iter().find_map(|c| c.attribute(k));
        let length = |k: &str| attr(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) / EMU;
        let defaults: Vec<N> = chain.iter().filter_map(|c| child(*c, "defRPr")).collect();
        let run = |r: Option<N<'a>>, text: String| {
            let c: Vec<N> = r.into_iter().chain(defaults.iter().copied()).collect();
            let a = |k: &str| c.iter().find_map(|n| n.attribute(k));
            let color = match r.and_then(|r| look.fill_color(r)) {
                Some(c) => Some(c),
                None => of_style.or_else(|| defaults.iter().find_map(|d| look.fill_color(*d))),
            };
            let font =
                c.iter().find_map(|n| child(*n, "latin")?.attribute("typeface")).map(|f| look.theme.font(f)).unwrap_or_else(|| if title { look.theme.major.clone() } else { look.theme.minor.clone() });
            let linked = r.is_some_and(|r| child(r, "hlinkClick").is_some());
            let color = if linked { look.color_named("hlink").or(color) } else { color };
            Run {
                text: if matches!(a("cap"), Some("all")) { text.to_uppercase() } else { text },
                size: a("sz").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1800.0).clamp(100.0, 400_000.0) / 100.0 * 96.0 / 72.0 * small,
                bold: a("b").is_some_and(yes),
                italic: a("i").is_some_and(yes),
                underline: linked || a("u").is_some_and(|u| u != "none"),
                color: color.or_else(|| look.color_named("tx1")).unwrap_or(Color::BLACK),
                font,
            }
        };
        let mut runs = vec![];
        for r in p.children().filter(Node::is_element) {
            match r.tag_name().name() {
                "r" | "fld" => runs.push(run(child(r, "rPr"), child(r, "t").and_then(|t| t.text()).unwrap_or("").replace(['\n', '\r'], " "))),
                "br" => runs.push(run(child(r, "rPr"), "\n".into())),
                _ => {}
            }
        }
        let empty = runs.iter().all(|r| r.text.is_empty());
        if empty {
            // An empty line is as high as its writing would be.
            runs = vec![run(child(p, "endParaRPr"), " ".into())];
        }
        let first = runs[0].clone();
        let space = |k: &str| {
            let s = chain.iter().find_map(|c| child(*c, k));
            let points = s.and_then(|s| num(child(s, "spcPts")?, "val")).map(|v| v / 100.0 * 96.0 / 72.0);
            points.or_else(|| s.and_then(|s| num(child(s, "spcPct")?, "val")).map(|v| v / 100_000.0 * first.size)).unwrap_or(0.0)
        };
        let mark = chain.iter().flat_map(|c| c.children()).find(|c| matches!(c.tag_name().name(), "buNone" | "buChar" | "buAutoNum" | "buBlip"));
        let numbered = mark.is_some_and(|m| m.tag_name().name() == "buAutoNum");
        if !empty {
            counts[level] = if numbered { counts[level] + 1 } else { 0 };
            counts[level + 1..].fill(0);
        }
        let mark = match mark.map(|m| (m.tag_name().name(), m)) {
            _ if empty => None,
            Some(("buChar", m)) => m.attribute("char").map(dot),
            Some(("buBlip", _)) => Some("•".into()),
            Some(("buAutoNum", m)) => Some(numeral(m.attribute("type").unwrap_or(""), counts[level] + num(m, "startAt").map_or(0, |n| (n.max(1.0) as u32).saturating_sub(1)))),
            _ => None,
        };
        let bullet = mark.map(|text| {
            let color = chain.iter().find_map(|c| look.color(child(*c, "buClr")?, None)).unwrap_or(first.color);
            let size = chain.iter().find_map(|c| num(child(*c, "buSzPct")?, "val")).map_or(1.0, |v| (v / 100_000.0).clamp(0.25, 4.0));
            Run { text, color, size: first.size * size, underline: false, italic: false, ..first.clone() }
        });
        let spacing = chain.iter().find_map(|c| num(path(*c, &["lnSpc", "spcPct"])?, "val")).map_or(1.0, |v| v / 100_000.0);
        paras.push(Para {
            runs,
            side: match attr("algn") {
                Some("ctr") => Side::Middle,
                Some("r") => Side::End,
                _ => Side::Start,
            },
            left: length("marL"),
            hang: length("indent"),
            bullet,
            before: space("spcBef"),
            after: space("spcAft"),
            spacing: (spacing - less).clamp(0.5, 3.0),
        });
    }
    if paras.iter().all(|p| p.runs.iter().all(|r| r.text.trim().is_empty())) {
        return None;
    }
    Some(Text {
        paras,
        at: said("anchor").map_or(Side::Start, anchor),
        inset: [inset("lIns", 91_440.0), inset("tIns", 45_720.0), inset("rIns", 91_440.0), inset("bIns", 45_720.0)],
        wrap: said("wrap") != Some("none"),
    })
}
impl Look<'_> {
    fn fill_color(&self, n: N) -> Option<Color> {
        if let Some(f) = child(n, "solidFill") {
            return self.color(f, None);
        }
        path(n, &["gradFill", "gsLst", "gs"]).and_then(|g| self.color(g, None))
    }
}
/// Dots are often letters of a typeface made of signs, which mean nothing in any other.
fn dot(s: &str) -> String {
    match s {
        "§" | "\u{f0a7}" => "▪".into(),
        "Ø" | "\u{f0d8}" => "➢".into(),
        "ü" | "\u{f0fc}" => "✓".into(),
        "q" => "❑".into(),
        "v" => "❖".into(),
        "o" => "○".into(),
        s if s.chars().all(|c| ('\u{e000}'..='\u{f8ff}').contains(&c)) => "•".into(),
        s => s.into(),
    }
}
fn numeral(kind: &str, n: u32) -> String {
    let letter = |n: u32| char::from(b'a' + ((n.max(1) - 1) % 26) as u8).to_string();
    let roman = |mut n: u32| {
        let mut s = String::new();
        for (v, r) in [(100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
            while n >= v && s.len() < 20 {
                s.push_str(r);
                n -= v;
            }
        }
        s
    };
    let v = match kind {
        k if k.starts_with("alphaLc") => letter(n),
        k if k.starts_with("alphaUc") => letter(n).to_uppercase(),
        k if k.starts_with("romanLc") => roman(n),
        k if k.starts_with("romanUc") => roman(n).to_uppercase(),
        _ => n.to_string(),
    };
    match kind {
        k if k.ends_with("ParenBoth") => format!("({v})"),
        k if k.ends_with("ParenR") => format!("{v})"),
        k if k.ends_with("Plain") => v,
        _ => format!("{v}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip::tests::pack;
    const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    fn rels(v: &[(&str, &str, &str)]) -> String {
        let l: String = v.iter().map(|(i, k, t)| format!(r#"<Relationship Id="{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{k}" Target="{t}"/>"#)).collect();
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{l}</Relationships>"#)
    }
    fn deck(shapes: &str) -> Vec<u8> {
        let files = [
            ("_rels/.rels", rels(&[("rId1", "officeDocument", "ppt/presentation.xml")])),
            ("ppt/presentation.xml", format!(r#"<p:presentation {NS}><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/></p:presentation>"#)),
            ("ppt/_rels/presentation.xml.rels", rels(&[("rId2", "slide", "slides/slide1.xml")])),
            ("ppt/slides/slide1.xml", format!(r#"<p:sld {NS}><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"#)),
            ("ppt/slides/_rels/slide1.xml.rels", rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rId9", "image", "../media/a.png")])),
            (
                "ppt/slideLayouts/slideLayout1.xml",
                format!(
                    r#"<p:sldLayout {NS}><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="1"/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="952500" y="95250"/><a:ext cx="9525000" cy="952500"/></a:xfrm></p:spPr></p:sp></p:spTree></p:cSld></p:sldLayout>"#
                ),
            ),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])),
            (
                "ppt/slideMasters/slideMaster1.xml",
                format!(
                    r#"<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill></p:bgPr></p:bg><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="7"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="95250" cy="6858000"/></a:xfrm><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr></p:sp></p:spTree></p:cSld><p:clrMap bg1="dk1" tx1="lt1"/><p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4400" b="1"><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"#
                ),
            ),
            ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&[("rId1", "theme", "../theme/theme1.xml")])),
            (
                "ppt/theme/theme1.xml",
                format!(
                    r#"<a:theme {NS}><a:themeElements><a:clrScheme><a:dk1><a:sysClr val="windowText" lastClr="102030"/></a:dk1><a:lt1><a:srgbClr val="FAFAFA"/></a:lt1><a:accent1><a:srgbClr val="FF0000"/></a:accent1></a:clrScheme><a:fontScheme><a:majorFont><a:latin typeface="Georgia"/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>"#
                ),
            ),
        ];
        pack(&files.iter().map(|f| (f.0, f.1.as_bytes())).collect::<Vec<_>>())
    }
    const TITLE: &str =
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2"/><p:nvPr><p:ph type="ctrTitle"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr anchor="b"/><a:p><a:r><a:t>Ciao</a:t></a:r></a:p></p:txBody></p:sp>"#;

    #[test]
    fn what_is_said_elsewhere() {
        let d = read(&deck(TITLE)).unwrap();
        assert_eq!((d.size, d.slides.len(), d.all), ((1280.0, 720.0), 1, 1));
        let s = &d.slides[0];
        assert_eq!(s.ground, Fill::Flat(rgb(0x102030)), "the master calls its dark colour the ground");
        assert_eq!(s.shapes.len(), 2);
        assert_eq!((s.shapes[0].r, &s.shapes[0].fill), (rect(0.0, 0.0, 10.0, 720.0), &Fill::Flat(rgb(0xff0000))), "from the master");
        let t = &s.shapes[1];
        assert_eq!((t.r.x, t.r.y, t.r.w.round(), t.r.h), (100.0, 10.0, 1000.0, 100.0), "from the layout");
        let x = t.text.as_ref().unwrap();
        let r = &x.paras[0].runs[0];
        assert_eq!((x.at, x.paras[0].side, r.bold, r.font.as_str(), r.color), (Side::End, Side::Middle, true, "Georgia", rgb(0xfafafa)));
        assert!((r.size - 58.67).abs() < 0.01);
    }
    #[test]
    fn groups_pictures_and_forms() {
        let d = read(&deck(
            r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="3"/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="952500" y="952500"/><a:ext cx="1905000" cy="952500"/><a:chOff x="0" y="0"/><a:chExt cx="200" cy="100"/></a:xfrm></p:grpSpPr>
              <p:pic><p:nvPicPr><p:cNvPr id="4"/></p:nvPicPr><p:blipFill><a:blip r:embed="rId9"/><a:srcRect l="10000" b="50000"/></p:blipFill><p:spPr><a:xfrm rot="5400000"><a:off x="100" y="50"/><a:ext cx="50" cy="50"/></a:xfrm></p:spPr></p:pic></p:grpSp>
              <p:cxnSp><p:nvCxnSpPr><p:cNvPr id="5"/></p:nvCxnSpPr><p:spPr><a:xfrm flipV="1"><a:off x="0" y="0"/><a:ext cx="95250" cy="95250"/></a:xfrm><a:prstGeom prst="line"/><a:ln w="19050"><a:solidFill><a:schemeClr val="accent1"><a:lumMod val="50000"/><a:alpha val="40000"/></a:schemeClr></a:solidFill></a:ln></p:spPr></p:cxnSp>
              <p:sp><p:nvSpPr><p:cNvPr id="6" hidden="1"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="9" cy="9"/></a:xfrm><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></p:spPr></p:sp>"#,
        ))
        .unwrap();
        let s = &d.slides[0].shapes[1..];
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].r, s[0].turn, &s[0].fill), (rect(200.0, 150.0, 50.0, 50.0), 90.0, &Fill::Picture("ppt/media/a.png".into(), [0.1, 0.0, 0.0, 0.5])));
        assert_eq!(s[1].form, Form::Path(vec![Seg::To(0.0, 1.0), Seg::Line(1.0, 0.0)]));
        let (c, w) = s[1].line.unwrap();
        assert_eq!((c.hex(), c.a, w), ("#800000".into(), 0.4, 2.0));
    }
    #[test]
    fn lists_and_tables() {
        let d = read(&deck(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2"/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="952500"/></a:xfrm></p:spPr><p:txBody><a:bodyPr><a:normAutofit fontScale="50000"/></a:bodyPr><a:lstStyle/>
              <a:p><a:pPr marL="95250" indent="-95250"><a:buAutoNum type="alphaLcParenR"/></a:pPr><a:r><a:rPr sz="2400"/><a:t>uno</a:t></a:r><a:br/><a:r><a:t>x</a:t></a:r></a:p><a:p/><a:p><a:pPr><a:buAutoNum type="alphaLcParenR"/></a:pPr><a:r><a:t>due</a:t></a:r></a:p></p:txBody></p:sp>
              <p:graphicFrame><p:xfrm><a:off x="0" y="0"/><a:ext cx="1905000" cy="952500"/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr firstRow="1"><a:tableStyleId>{5C22544A}</a:tableStyleId></a:tblPr><a:tblGrid><a:gridCol w="952500"/><a:gridCol w="952500"/></a:tblGrid>
              <a:tr h="476250"><a:tc gridSpan="2"><a:txBody><a:p><a:r><a:t>testa</a:t></a:r></a:p></a:txBody></a:tc><a:tc hMerge="1"/></a:tr><a:tr h="476250"><a:tc/><a:tc/></a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
        ))
        .unwrap();
        let s = &d.slides[0].shapes[1..];
        let p = &s[0].text.as_ref().unwrap().paras;
        assert_eq!(p.iter().map(|p| p.bullet.as_ref().map(|b| b.text.as_str())).collect::<Vec<_>>(), [Some("a)"), None, Some("b)")]);
        assert_eq!((p[0].left, p[0].hang, p[0].runs.len(), p[0].runs[0].size), (10.0, -10.0, 3, 16.0));
        assert_eq!(s.len(), 4);
        assert_eq!((s[1].r, &s[1].fill), (rect(0.0, 0.0, 200.0, 50.0), &Fill::Flat(rgb(0xff0000))));
        assert_eq!(s[3].r, rect(100.0, 50.0, 100.0, 50.0));
    }
    #[test]
    fn half_the_light() {
        assert_eq!(by_light(Color::BLACK, |x| 1.0 - (1.0 - x) * 0.75).hex(), "#898989");
        assert_eq!(by_light(rgb(0x3366cc), |x| x).hex(), "#3366cc");
    }
    #[test]
    fn no_deck() {
        assert_eq!(read(b""), None);
        assert_eq!(read(&pack(&[("a", b"b")])), None);
        let b = deck(TITLE);
        for n in (0..b.len()).step_by(7) {
            let mut c = b.clone();
            c[n] ^= 0x55;
            read(&c);
        }
        assert_eq!([numeral("arabicPeriod", 3), numeral("romanUcPeriod", 14), numeral("alphaUcParenBoth", 2)], ["3.", "XIV.", "(B)"]);
        assert_eq!(join("ppt/slides", "../media/a.png"), "ppt/media/a.png");
    }
}
