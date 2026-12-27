//! The charts of a presentation, drawn from the numbers kept in them: columns, bars, lines, areas, pies. Enough to see
//! what they say.
use crate::color::{rgb, Color};
use crate::rect;
use crate::slides::{Fill, Form, Para, Run, Seg, Shape, Side, Text};
use crate::Rect;
use roxmltree::Node;

type N<'a> = Node<'a, 'a>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Ring,
}
struct Series {
    kind: Kind,
    name: String,
    values: Vec<Option<f64>>,
    color: Color,
    /// Of single points: the slices of a pie.
    points: Vec<Option<Color>>,
}

fn child<'a>(n: N<'a>, name: &str) -> Option<N<'a>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}
fn find<'a>(n: N<'a>, name: &str) -> Option<N<'a>> {
    n.descendants().find(|c| c.is_element() && c.tag_name().name() == name)
}
fn val<'a>(n: N<'a>, name: &str) -> Option<&'a str> {
    child(n, name)?.attribute("val")
}
/// The points of a `cat` or `val`, by their number.
fn points(n: N) -> Vec<Option<String>> {
    let mut out = vec![];
    // Of names in several levels the first is the nearest.
    let Some(list) = n.descendants().find(|c| c.is_element() && matches!(c.tag_name().name(), "strCache" | "numCache" | "lvl" | "strLit" | "numLit")) else { return out };
    for p in list.children().filter(|c| c.is_element() && c.tag_name().name() == "pt") {
        let (Some(i), Some(v)) = (p.attribute("idx").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < 2000), child(p, "v").and_then(|v| v.text())) else { continue };
        if out.len() <= i {
            out.resize(i + 1, None);
        }
        out[i] = Some(v.to_string());
    }
    out
}

pub struct Paint<'a> {
    /// The colour said in a node, by the design of the slide.
    pub color: &'a dyn Fn(N) -> Option<Color>,
    pub accents: [Color; 6],
    pub text: Color,
    pub font: String,
}

/// The shapes of a chart in `r`; none if there is nothing in it that can be drawn.
pub fn draw(root: N, r: Rect, p: &Paint) -> Vec<Shape> {
    let Some(plot) = find(root, "plotArea") else { return vec![] };
    let (mut all, mut names, mut stacked, mut whole) = (vec![], vec![], false, false);
    for g in plot.children().filter(Node::is_element) {
        let kind = match g.tag_name().name() {
            "barChart" | "bar3DChart" if val(g, "barDir") == Some("bar") => Kind::Bar,
            "barChart" | "bar3DChart" => Kind::Column,
            "lineChart" | "line3DChart" | "scatterChart" | "radarChart" => Kind::Line,
            "areaChart" | "area3DChart" => Kind::Area,
            "pieChart" | "pie3DChart" | "ofPieChart" => Kind::Pie,
            "doughnutChart" => Kind::Ring,
            _ => continue,
        };
        if kind != Kind::Line {
            stacked |= matches!(val(g, "grouping"), Some("stacked" | "percentStacked"));
            whole |= val(g, "grouping") == Some("percentStacked");
        }
        for s in g.children().filter(|s| s.is_element() && s.tag_name().name() == "ser") {
            let said = |n: N| child(n, "spPr").and_then(|s| (p.color)(s).or_else(|| (p.color)(child(s, "ln")?)));
            let values = child(s, "val").or(child(s, "yVal")).map(points).unwrap_or_default();
            let mut dots = vec![];
            for d in s.children().filter(|d| d.is_element() && d.tag_name().name() == "dPt") {
                if let Some(i) = val(d, "idx").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < 2000) {
                    dots.resize(dots.len().max(i + 1), None);
                    dots[i] = said(d);
                }
            }
            if names.is_empty() {
                names = child(s, "cat").or(child(s, "xVal")).map(points).unwrap_or_default().into_iter().map(Option::unwrap_or_default).collect();
            }
            all.push(Series {
                kind,
                name: child(s, "tx").map(points).and_then(|v| v.into_iter().flatten().next()).unwrap_or_default(),
                values: values.into_iter().map(|v| v?.trim().parse::<f64>().ok().filter(|v| v.is_finite())).collect(),
                color: said(s).unwrap_or(p.accents[all.len() % 6]),
                points: dots,
            });
        }
    }
    if all.iter().all(|s| s.values.iter().all(Option::is_none)) || r.w < 20.0 || r.h < 20.0 {
        return vec![];
    }
    let mut out = vec![];
    let size = (r.h / 24.0).clamp(9.0, 18.0);
    let mut a = r.inset(r.w * 0.02, r.h * 0.02);
    let title = child(root, "chart").and_then(|c| child(c, "title"));
    let words: String = title.into_iter().flat_map(|t| t.descendants()).filter(|n| n.is_element() && n.tag_name().name() == "t").filter_map(|n| n.text()).collect();
    if !words.is_empty() {
        let t = a.cut_top(size * 2.2);
        out.push(label(p, &words, t, size * 1.35, Side::Middle));
    }
    let round = all.iter().find(|s| matches!(s.kind, Kind::Pie | Kind::Ring));
    // Who is who.
    let mut legend: Vec<(String, Color)> = match round {
        Some(s) => (0..s.values.len()).map(|i| (names.get(i).cloned().unwrap_or_default(), slice(s, i, p))).collect(),
        None => all.iter().map(|s| (s.name.clone(), s.color)).collect(),
    };
    legend.retain(|l| !l.0.is_empty());
    if legend.len() > 1 || round.is_some() && !legend.is_empty() {
        let mut row = a.cut_bottom(size * 1.8);
        let wide = |s: &str| s.chars().count() as f32 * size * 0.55 + size * 2.0;
        let mut need: f32 = legend.iter().map(|l| wide(&l.0)).sum();
        while need > row.w && legend.len() > 1 {
            need -= legend.pop().map_or(0.0, |l| wide(&l.0));
        }
        row.x += (row.w - need).max(0.0) / 2.0;
        for (name, c) in &legend {
            let mut q = row.cut_left(wide(name));
            out.push(block(q.cut_left(size).center(size * 0.7, size * 0.7), *c));
            q.w += size;
            out.push(label(p, name, q, size * 0.9, Side::Start));
        }
    }
    if let Some(s) = round {
        pie(s, a, p, &mut out);
    } else {
        axes(&all, &names, a, stacked, whole, size, p, &mut out);
    }
    out
}

fn slice(s: &Series, i: usize, p: &Paint) -> Color {
    s.points.get(i).copied().flatten().unwrap_or_else(|| {
        // After six the same again, a bit lighter.
        p.accents[i % 6].mix(Color::WHITE, (i / 6) as f32 * 0.35 % 0.9)
    })
}
fn pie(s: &Series, a: Rect, p: &Paint, out: &mut Vec<Shape>) {
    let all: f64 = s.values.iter().flatten().map(|v| v.max(0.0)).sum();
    if all <= 0.0 {
        return;
    }
    let d = a.w.min(a.h) * 0.94;
    let r = a.center(d, d);
    let hole = if s.kind == Kind::Ring { 0.29 } else { 0.0 };
    let mut from = 0.0f64;
    for (i, v) in s.values.iter().enumerate() {
        let part = v.unwrap_or(0.0).max(0.0) / all;
        if part <= 0.0 {
            continue;
        }
        let at = |t: f64, q: f32| {
            let (s, c) = (t * std::f64::consts::TAU).sin_cos();
            (0.5 + s as f32 * q, 0.5 - c as f32 * q)
        };
        let n = (part * 90.0).ceil().max(2.0) as usize;
        let step = |k: usize| from + part * k as f64 / n as f64;
        let start = at(from, 0.5);
        let mut v = vec![Seg::To(start.0, start.1)];
        v.extend((1..=n).map(|k| at(step(k), 0.5)).map(|q| Seg::Line(q.0, q.1)));
        if hole > 0.0 {
            v.extend((0..=n).rev().map(|k| at(step(k), hole)).map(|q| Seg::Line(q.0, q.1)));
        } else {
            v.push(Seg::Line(0.5, 0.5));
        }
        v.push(Seg::Close);
        out.push(Shape { r, form: Form::Path(v), fill: Fill::Flat(slice(s, i, p)), line: Some((Color::WHITE, 1.5)), ..Default::default() });
        from += part;
    }
}

/// Round steps that reach from the lowest to the highest value: the first, the last and the step.
fn steps(low: f64, high: f64) -> (f64, f64, f64) {
    let (low, high) = (low.min(0.0), if high <= low.min(0.0) { low.min(0.0) + 1.0 } else { high.max(0.0) });
    let raw = (high - low) / 5.0;
    let ten = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().map(|k| k * ten).find(|s| *s >= raw * 0.999).unwrap_or(ten * 10.0);
    ((low / step).floor() * step, (high / step).ceil() * step, step)
}
fn figure(v: f64, step: f64, whole: bool) -> String {
    let places = if step >= 1.0 { 0 } else { (-step.log10()).ceil().clamp(0.0, 6.0) as usize };
    let s = match v.abs() {
        _ if whole => return format!("{:.0}%", v * 100.0),
        a if a >= 1e6 && step >= 1e5 => format!("{:.1} M", v / 1e6),
        a if a >= 1e4 && step >= 1e3 => format!("{:.0} k", v / 1e3),
        _ => format!("{v:.places$}"),
    };
    if crate::i18n::decimal_comma() {
        s.replace('.', ",")
    } else {
        s
    }
}

#[allow(clippy::too_many_arguments)]
fn axes(all: &[Series], names: &[String], mut a: Rect, stacked: bool, whole: bool, size: f32, p: &Paint, out: &mut Vec<Shape>) {
    let n = all.iter().map(|s| s.values.len()).max().unwrap_or(0).max(1);
    let get = |s: &Series, i: usize| s.values.get(i).copied().flatten().unwrap_or(0.0);
    let piled = |s: &Series| stacked && s.kind != Kind::Line;
    let sum = |i: usize| all.iter().filter(|s| piled(s)).map(|s| get(s, i).abs()).sum::<f64>().max(f64::MIN_POSITIVE);
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    for i in 0..n {
        let (mut up, mut down) = (0.0, 0.0);
        for s in all {
            let v = get(s, i);
            if !piled(s) {
                (low, high) = (low.min(v), high.max(v));
            } else if v >= 0.0 {
                up += v;
            } else {
                down += v;
            }
        }
        if stacked {
            (low, high) = (low.min(down), high.max(up));
        }
    }
    let (low, high, step) = if whole { (0.0, 1.0, 0.25) } else { steps(low, high) };
    // Bars lie down, so their values go to the side.
    let lying = all.iter().any(|s| s.kind == Kind::Bar);
    let marks: Vec<f64> = (0..=((high - low) / step).round().min(20.0) as usize).map(|k| low + k as f64 * step).collect();
    let longest = |v: &mut dyn Iterator<Item = usize>| v.max().unwrap_or(0) as f32 * size * 0.55 + size;
    let left = if lying { longest(&mut names.iter().map(|n| n.chars().count())).min(a.w * 0.3) } else { longest(&mut marks.iter().map(|m| figure(*m, step, whole).chars().count())) };
    let mut side = a.cut_left(left);
    let bottom = a.cut_bottom(size * 1.6);
    side.h = a.h;
    let line = p.text.alpha(0.15);
    let to = |v: f64| ((v - low) / (high - low)) as f32;
    for m in &marks {
        let (t, s) = (to(*m), figure(*m, step, whole));
        if lying {
            let x = a.x + t * a.w;
            out.push(block(rect(x - 0.5, a.y, 1.0, a.h), line));
            out.push(label(p, &s, rect(x - 40.0, bottom.y, 80.0, bottom.h), size * 0.85, Side::Middle));
        } else {
            let y = a.bottom() - t * a.h;
            out.push(block(rect(a.x, y - 0.5, a.w, 1.0), line));
            out.push(label(p, &s, rect(side.x, y - size, side.w - size * 0.4, size * 2.0), size * 0.85, Side::End));
        }
    }
    let room = if lying { a.h } else { a.w } / n as f32;
    // As many names as have room next to each other.
    let every = if lying { size * 1.3 } else { names.iter().map(|n| n.chars().count()).max().unwrap_or(0).min(14) as f32 * size * 0.5 + size * 0.5 };
    let every = (every / room).ceil().max(1.0) as usize;
    for (i, name) in names.iter().enumerate().take(n).step_by(every) {
        let wide = room * every as f32;
        // Bars are counted from below.
        let r =
            if lying { rect(side.x, a.bottom() - (i as f32 + 0.5) * room - size, side.w - size * 0.4, size * 2.0) } else { rect(a.x + (i as f32 + 0.5) * room - wide / 2.0, bottom.y, wide, bottom.h) };
        out.push(label(p, name, r, size * 0.85, if lying { Side::End } else { Side::Middle }));
    }
    let beside = if stacked { 1 } else { all.iter().filter(|s| matches!(s.kind, Kind::Column | Kind::Bar)).count().max(1) };
    let thick = room * 0.68 / beside as f32;
    let (mut up, mut down, mut k) = (vec![0.0f64; n], vec![0.0f64; n], 0);
    // Lines are drawn last, over everything else.
    let order = all.iter().filter(|s| s.kind != Kind::Line).chain(all.iter().filter(|s| s.kind == Kind::Line));
    for s in order {
        let mut ends = vec![];
        for i in 0..n {
            let v = if whole && piled(s) { get(s, i) / sum(i) } else { get(s, i) };
            let pile = if v >= 0.0 { &mut up[i] } else { &mut down[i] };
            let from = if piled(s) { std::mem::replace(pile, *pile + v) } else { 0.0 };
            ends.push((to(from).clamp(0.0, 1.0), to(from + v).clamp(0.0, 1.0)));
        }
        match s.kind {
            Kind::Column | Kind::Bar => {
                for (i, (f, t)) in ends.iter().enumerate() {
                    let c = s.points.get(i).copied().flatten().unwrap_or(s.color);
                    let at = i as f32 * room + room * 0.16 + k as f32 * thick;
                    let (lo, hi) = (f.min(*t), f.max(*t));
                    let r = if lying { rect(a.x + lo * a.w, a.bottom() - at - thick, (hi - lo) * a.w, thick) } else { rect(a.x + at, a.bottom() - hi * a.h, thick, (hi - lo) * a.h) };
                    if hi > lo {
                        out.push(block(r, c));
                    }
                }
                k += usize::from(!stacked);
            }
            _ => {
                let x = |i: usize| (i as f32 + 0.5) / n as f32;
                // A gap in the numbers is a gap in the line.
                let mut v = vec![];
                let mut open = false;
                for (i, e) in ends.iter().enumerate() {
                    if s.kind == Kind::Line && s.values.get(i).copied().flatten().is_none() {
                        open = false;
                        continue;
                    }
                    v.push(if open { Seg::Line(x(i), 1.0 - e.1) } else { Seg::To(x(i), 1.0 - e.1) });
                    open = true;
                }
                let area = s.kind == Kind::Area;
                if area {
                    v.extend(ends.iter().enumerate().rev().map(|(i, e)| Seg::Line(x(i), 1.0 - e.0)));
                    v.push(Seg::Close);
                }
                let line = if area { None } else { Some((s.color, (size * 0.18).max(1.5))) };
                out.push(Shape { r: a, form: Form::Path(v), fill: if area { Fill::Flat(s.color.alpha(0.8)) } else { Fill::None }, line, ..Default::default() });
            }
        }
    }
}

fn block(r: Rect, c: Color) -> Shape {
    Shape { r, fill: Fill::Flat(c), ..Default::default() }
}
fn label(p: &Paint, s: &str, r: Rect, size: f32, side: Side) -> Shape {
    let run = Run { text: s.replace('\n', " "), size, bold: false, italic: false, underline: false, color: p.text.mix(rgb(0x808080), 0.25), font: p.font.clone() };
    let para = Para { runs: vec![run], side, spacing: 1.0, ..Default::default() };
    Shape { r, text: Some(Text { paras: vec![para], at: Side::Middle, inset: [0.0; 4], wrap: false }), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use roxmltree::Document;
    fn go(plot: &str) -> Vec<Shape> {
        let s = format!(r#"<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:title><a:t>Vendite</a:t></c:title><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"#);
        let d = Document::parse(&s).unwrap();
        let none = |_: N| None;
        draw(d.root_element(), rect(0.0, 0.0, 400.0, 300.0), &Paint { color: &none, accents: [1, 2, 3, 4, 5, 6].map(rgb), text: Color::BLACK, font: String::new() })
    }
    fn ser(name: &str, v: &[&str]) -> String {
        let pts = |v: &[&str]| v.iter().enumerate().filter(|p| !p.1.is_empty()).map(|(i, v)| format!(r#"<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>"#)).collect::<String>();
        format!("<c:ser><c:tx><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:tx><c:cat><c:strRef><c:strCache>{}</c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache>{}</c:numCache></c:numRef></c:val></c:ser>", pts(&[name]), pts(&["A", "B", "C"][..v.len().min(3)]), pts(v))
    }
    fn blocks(v: &[Shape], c: u32) -> Vec<Rect> {
        v.iter().filter(|s| s.fill == Fill::Flat(rgb(c)) && s.r.w.max(s.r.h) > 13.0).map(|s| s.r).collect()
    }
    fn said(v: &[Shape]) -> Vec<&str> {
        v.iter().filter_map(|s| Some(s.text.as_ref()?.paras[0].runs[0].text.as_str())).collect()
    }
    #[test]
    fn columns() {
        let v = go(&format!(r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{}{}</c:barChart>"#, ser("uno", &["10", "20", "0"]), ser("due", &["5", "", "-5"])));
        let (a, b) = (blocks(&v, 1), blocks(&v, 2));
        assert_eq!((a.len(), b.len()), (2, 2));
        assert!((a[1].h / a[0].h - 2.0).abs() < 0.01 && (a[0].h / b[0].h - 2.0).abs() < 0.01);
        assert!((b[1].y - a[0].bottom()).abs() < 0.1, "what is negative hangs from the line of nothing");
        for s in ["Vendite", "uno", "due", "A", "C", "20", "-5"] {
            assert!(said(&v).contains(&s), "{s} {:?}", said(&v));
        }
        let v = go(&format!(r#"<c:barChart><c:barDir val="bar"/><c:grouping val="percentStacked"/>{}{}</c:barChart>"#, ser("uno", &["1", "3"]), ser("due", &["1", "1"])));
        let (a, b) = (blocks(&v, 1), blocks(&v, 2));
        assert!((a[0].w - b[0].w).abs() < 0.1 && (a[1].w / b[1].w - 3.0).abs() < 0.01 && (a[0].right() - b[0].x).abs() < 0.1);
        assert!(said(&v).contains(&"100%"));
    }
    #[test]
    fn lines_and_pies() {
        let v = go(&format!("<c:lineChart>{}</c:lineChart>", ser("x", &["1", "", "3"])));
        let l = v.iter().find(|s| matches!(s.form, Form::Path(_))).unwrap();
        assert!(matches!(&l.form, Form::Path(p) if matches!(p[..], [Seg::To(..), Seg::To(..)])), "with a gap");
        let v = go(&format!("<c:pieChart>{}</c:pieChart>", ser("x", &["1", "1", "2"])));
        assert_eq!(v.iter().filter(|s| matches!(s.form, Form::Path(_))).count(), 3);
        assert!(said(&v).contains(&"C"));
        assert!(go("").is_empty() && go("<c:pieChart/>").is_empty());
        go(&format!("<c:areaChart>{}</c:areaChart>", ser("x", &["0", "0"])));
        go(&format!("<c:barChart>{}</c:barChart>", ser("x", &["-1e300", "1e300", "NaN"])));
    }
    #[test]
    fn round_steps() {
        assert_eq!(steps(0.0, 5.0), (0.0, 5.0, 1.0));
        assert_eq!(steps(3.0, 47.0), (0.0, 50.0, 10.0));
        assert_eq!(steps(-3.0, 8.0), (-5.0, 10.0, 2.5));
        assert_eq!(steps(0.0, 0.0), (0.0, 1.0, 0.2));
        assert_eq!([figure(2_500_000.0, 5e5, false), figure(0.5, 0.25, false), figure(20_000.0, 5e3, false)], ["2.5 M", "0.5", "20 k"]);
    }
}
