//! Painting a slide: what `core/slides.rs` has read, in the units of the slide.
use smooth_compose::{Align, Bitmap, Line, Painter, Span};
use smooth_core::color::Color;
use smooth_core::slides::{Fill, Form, Para, Run, Seg, Shape, Side, Slide, Text};
use smooth_core::{rect, Rect};
use std::collections::HashMap;
use std::rc::Rc;

pub type Pictures = HashMap<String, Rc<Bitmap>>;

/// The names of the pictures on a slide.
pub fn pictures(s: &Slide) -> Vec<&str> {
    let all = std::iter::once(&s.ground).chain(s.shapes.iter().map(|s| &s.fill));
    let mut v: Vec<&str> = all.filter_map(|f| if let Fill::Picture(n, _) = f { Some(n.as_str()) } else { None }).collect();
    v.sort_unstable();
    v.dedup();
    v
}

pub fn draw(p: &mut Painter, s: &Slide, pics: &Pictures) {
    let a = p.area();
    p.fill(a, 0.0, Color::WHITE);
    fill(p, &Form::Rect, a, &s.ground, None, pics);
    for x in &s.shapes {
        if x.turn.rem_euclid(360.0) == 0.0 {
            shape(p, x, pics);
        } else {
            p.turned(x.turn, x.r.cx(), x.r.cy(), |p| shape(p, x, pics));
        }
    }
}

fn shape(p: &mut Painter, s: &Shape, pics: &Pictures) {
    fill(p, &s.form, s.r, &s.fill, s.line, pics);
    if let Some(t) = &s.text {
        // Words in a circle keep away from its corners.
        let r = if s.form == Form::Ellipse { s.r.inset(s.r.w * 0.146, s.r.h * 0.146) } else { s.r };
        text(p, t, r);
    }
}
fn fill(p: &mut Painter, form: &Form, r: Rect, f: &Fill, line: Option<(Color, f32)>, pics: &Pictures) {
    // Where a blend does not fit the form, its middle stands for it.
    let flat = match f {
        Fill::Flat(c) => Some(*c),
        Fill::Blend(v, _) => v.get(v.len() / 2).map(|s| s.1),
        _ => None,
    };
    match form {
        Form::Rect | Form::Round(_) => {
            let q = if let Form::Round(k) = form { r.w.min(r.h) * k } else { 0.0 };
            match f {
                Fill::Flat(c) => p.fill(r, q, *c),
                Fill::Blend(v, across) => p.fill_gradient(r, q, v, *across),
                Fill::Picture(n, cut) => picture(p, n, *cut, r, pics),
                Fill::None => {}
            }
            if let Some((c, w)) = line {
                // The line lies on the edge, half of it outside.
                p.stroke(r.inset(-w / 2.0, -w / 2.0), if q > 0.0 { q + w / 2.0 } else { 0.0 }, w, c);
            }
        }
        Form::Ellipse => {
            if let Fill::Picture(n, cut) = f {
                match pics.get(n) {
                    Some(b) if *cut == [0.0; 4] => p.image(b, r, r.w.min(r.h) / 2.0, 1.0),
                    _ => picture(p, n, *cut, r, pics),
                }
            }
            p.ellipse(r, flat, line);
        }
        Form::Path(v) => {
            if let Fill::Picture(n, cut) = f {
                picture(p, n, *cut, r, pics);
            }
            let l: Vec<Line> = v
                .iter()
                .map(|s| match *s {
                    Seg::To(x, y) => Line::From(x, y),
                    Seg::Line(x, y) => Line::To(x, y),
                    Seg::Curve(c) => Line::Curve(c),
                    Seg::Close => Line::Close,
                })
                .collect();
            p.outline(&l, r, flat, line);
        }
    }
}
fn picture(p: &Painter, name: &str, cut: [f32; 4], r: Rect, pics: &Pictures) {
    match pics.get(name) {
        Some(b) => p.image_part(b, r, cut),
        // A drawing in a format of old Windows, for example.
        None => p.fill(r, 0.0, Color::BLACK.alpha(0.08)),
    }
}

fn span(r: &Run) -> Span<'_> {
    Span { text: &r.text, size: r.size, bold: r.bold, italic: r.italic, underline: r.underline, color: r.color, family: &r.font }
}
fn para(p: &Painter, x: &Para, a: Rect, wrap: bool, paint: bool) -> f32 {
    let spans: Vec<Span> = x.runs.iter().map(span).collect();
    let align = match x.side {
        Side::Start => Align::Left,
        Side::Middle => Align::Center,
        Side::End => Align::Right,
    };
    let mut left = x.left;
    if let Some(b) = &x.bullet {
        let at = (x.left + x.hang).max(0.0);
        let w = p.measure(&b.text, b.size, 400) + b.size * 0.3;
        left = left.max(at + w);
        if paint && align == Align::Left {
            // On the line of the text, also when it is smaller.
            let down = (x.runs[0].size - b.size).max(0.0);
            p.rich(&[span(b)], rect(a.x + at, a.y + down, w * 2.0, 1e4), Align::Left, false, x.spacing, true);
        }
    }
    p.rich(&spans, rect(a.x + left, a.y, a.w - left, a.h), align, wrap, x.spacing, paint)
}
fn text(p: &Painter, t: &Text, r: Rect) {
    let a = rect(r.x + t.inset[0], r.y + t.inset[1], (r.w - t.inset[0] - t.inset[2]).max(1.0), r.h - t.inset[1] - t.inset[3]);
    let heights: Vec<f32> = t.paras.iter().map(|x| para(p, x, a, t.wrap, false)).collect();
    let gap = |i: usize| if i == 0 { 0.0 } else { t.paras[i].before + t.paras[i - 1].after };
    let all: f32 = heights.iter().enumerate().map(|(i, h)| h + gap(i)).sum();
    let mut y = match t.at {
        Side::Start => a.y,
        Side::Middle => a.y + (a.h - all) / 2.0,
        Side::End => a.y + a.h - all,
    };
    for (i, x) in t.paras.iter().enumerate() {
        y += gap(i);
        para(p, x, rect(a.x, y, a.w, a.h), t.wrap, true);
        y += heights[i];
    }
}
