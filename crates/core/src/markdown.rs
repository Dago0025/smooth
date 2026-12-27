//! Markdown as the rich text the text boxes of Windows understand (RTF), so that it can be read, selected and copied.
use crate::color::Color;
use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::fmt::Write;

pub struct Colors {
    pub text: Color,
    pub dim: Color,
    pub accent: Color,
    /// Behind code and the heads of tables.
    pub well: Color,
    pub line: Color,
}

/// The width of a table, in twentieths of a point.
const WIDE: usize = 11_600;

struct Out {
    s: String,
    /// Lists that are open: the number of the next item, or none for a dot.
    lists: Vec<Option<u64>>,
    quotes: usize,
    /// Nothing is written into the paragraph yet.
    fresh: bool,
}
impl Out {
    fn text(&mut self, t: &str) {
        self.fresh = false;
        for c in t.chars() {
            match c {
                '\\' | '{' | '}' => {
                    self.s.push('\\');
                    self.s.push(c);
                }
                '\n' => self.s.push_str("\\line "),
                '\t' => self.s.push_str("\\tab "),
                '\r' => {}
                ' '..='~' => self.s.push(c),
                c => {
                    for u in c.encode_utf16(&mut [0; 2]) {
                        let _ = write!(self.s, "\\u{}?", *u as i16);
                    }
                }
            }
        }
    }
    /// Begin a paragraph. In lists and quotes it is further in.
    fn par(&mut self, before: u32, after: u32, size: u32) {
        let left = self.quotes * 360 + self.lists.len() * 420;
        let c = if self.quotes > 0 { 2 } else { 1 };
        let _ = write!(self.s, "\\pard\\plain\\f0\\fs{size}\\cf{c}\\li{left}\\sb{before}\\sa{after}\\sl276\\slmult1 ");
        self.fresh = true;
    }
    fn end(&mut self) {
        self.s.push_str("\\par\n");
    }
    /// One row of a table, whose cells end at these places. `well`: with a ground.
    fn row(&mut self, ends: &[usize], well: bool, line: bool) {
        self.s.push_str("\\trowd\\trgaph120\\trleft0");
        for e in ends {
            if line {
                self.s.push_str("\\clbrdrt\\brdrs\\brdrw10\\brdrcf5\\clbrdrb\\brdrs\\brdrw10\\brdrcf5");
            }
            if well {
                self.s.push_str("\\clcbpat4");
            }
            let _ = write!(self.s, "\\cellx{e}");
        }
        self.s.push('\n');
    }
}

pub fn rtf(source: &str, c: &Colors) -> String {
    let mut o = Out { s: String::with_capacity(source.len() * 2), lists: vec![], quotes: 0, fresh: true };
    o.s.push_str("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1{\\fonttbl{\\f0\\fswiss Segoe UI;}{\\f1\\fmodern Consolas;}}{\\colortbl;");
    for c in [c.text, c.dim, c.accent, c.well, c.line] {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let _ = write!(o.s, "\\red{}\\green{}\\blue{};", b(c.r), b(c.g), b(c.b));
    }
    o.s.push_str("}\n");
    let (front, body) = front_matter(source);
    if let Some(f) = front {
        code(&mut o, f);
    }
    let mut events = Parser::new_ext(body, Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH).peekable();
    let mut held: Option<String> = None;
    while let Some(e) = events.next() {
        match e {
            Event::Start(t) => match t {
                // The paragraph of an item has begun with its dot.
                Tag::Paragraph if o.fresh && !o.lists.is_empty() => {}
                Tag::Paragraph => o.par(0, 160, 22),
                Tag::Heading { level, .. } => {
                    let (size, before) = match level {
                        HeadingLevel::H1 => (42, 120),
                        HeadingLevel::H2 => (33, 280),
                        HeadingLevel::H3 => (27, 220),
                        _ => (23, 180),
                    };
                    o.par(before, 120, size);
                    o.s.push_str("\\b ");
                }
                Tag::BlockQuote(_) => o.quotes += 1,
                Tag::List(n) => {
                    // The text of the item above ends here.
                    if !o.lists.is_empty() && !o.s.ends_with("\\par\n") {
                        o.end();
                    }
                    o.lists.push(n);
                }
                Tag::Item => {
                    o.par(0, 60, 22);
                    o.s.push_str("\\fi-320\\tx");
                    let left = o.quotes * 360 + o.lists.len() * 420;
                    let _ = write!(o.s, "{left} ");
                    let mark = match o.lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            format!("{}.", *n - 1)
                        }
                        _ => ["•", "◦", "▪"][(o.lists.len() - 1).min(2)].into(),
                    };
                    // A box says enough by itself.
                    if !matches!(events.peek(), Some(Event::TaskListMarker(_))) {
                        o.text(&mark);
                        o.s.push_str("\\tab ");
                    }
                    o.fresh = true;
                }
                Tag::Table(align) => {
                    table(&mut o, &align, &mut events);
                }
                Tag::Emphasis => o.s.push_str("{\\i "),
                Tag::Strong => o.s.push_str("{\\b "),
                Tag::Strikethrough => o.s.push_str("{\\strike "),
                Tag::Link { .. } => o.s.push_str("{\\cf3 "),
                Tag::Image { .. } => o.s.push_str("{\\cf2\\i "),
                Tag::CodeBlock(_) | Tag::HtmlBlock => held = Some(String::new()),
                _ => {}
            },
            Event::End(t) => match t {
                TagEnd::Paragraph | TagEnd::Heading(_) => o.end(),
                TagEnd::BlockQuote(_) => o.quotes = o.quotes.saturating_sub(1),
                TagEnd::CodeBlock => code(&mut o, held.take().unwrap_or_default().trim_end()),
                TagEnd::HtmlBlock => {
                    let t = untagged(&held.take().unwrap_or_default());
                    if !t.trim().is_empty() {
                        o.par(0, 160, 22);
                        o.text(t.trim());
                        o.end();
                    }
                }
                TagEnd::List(_) => {
                    o.lists.pop();
                }
                TagEnd::Item if !o.s.ends_with("\\par\n") => o.end(),
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image => o.s.push('}'),
                _ => {}
            },
            e => match &mut held {
                Some(h) => {
                    if let Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) = e {
                        h.push_str(&t);
                    }
                }
                None => inline(&mut o, &e),
            },
        }
    }
    o.s.push('}');
    o.s
}
fn inline(o: &mut Out, e: &Event) {
    match e {
        Event::Text(t) => o.text(t),
        Event::Code(t) => {
            o.s.push_str("{\\f1\\highlight4 ");
            // Not to be broken off from the ground it lies on.
            o.text(&format!("\u{a0}{t}\u{a0}"));
            o.s.push('}');
        }
        Event::SoftBreak => o.text(" "),
        Event::HardBreak => o.text("\n"),
        Event::InlineHtml(t) if t.starts_with("<br") => o.text("\n"),
        Event::TaskListMarker(done) => {
            o.text(if *done { "☑" } else { "☐" });
            o.s.push_str("\\tab ");
        }
        Event::Rule => {
            o.par(0, 0, 8);
            o.end();
            o.row(&[WIDE], false, true);
            o.s.push_str("\\pard\\intbl\\fs4\\cell\\row\n");
            o.par(0, 80, 8);
            o.end();
        }
        _ => {}
    }
}
/// Code sits in a table of one cell, the only thing with a ground of its own.
fn code(o: &mut Out, t: &str) {
    o.row(&[WIDE], true, false);
    o.s.push_str("\\pard\\plain\\intbl\\f1\\fs19\\cf1\\sb80\\sa80 ");
    o.text(t);
    o.s.push_str("\\cell\\row\n");
    o.par(0, 80, 10);
    o.end();
}
fn table<'a>(o: &mut Out, align: &[Alignment], events: &mut impl Iterator<Item = Event<'a>>) {
    // The widths depend on all of it, so first it is only written down.
    let mut rows: Vec<Vec<(String, usize)>> = vec![];
    let mut cell = Out { s: String::new(), lists: vec![], quotes: 0, fresh: true };
    let mut len = 0;
    for e in events.by_ref() {
        match e {
            Event::End(TagEnd::Table) => break,
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(vec![]),
            Event::End(TagEnd::TableCell) => {
                if let Some(r) = rows.last_mut() {
                    r.push((std::mem::take(&mut cell.s), std::mem::take(&mut len)));
                }
            }
            Event::Start(Tag::Emphasis) => cell.s.push_str("{\\i "),
            Event::Start(Tag::Strong) => cell.s.push_str("{\\b "),
            Event::Start(Tag::Strikethrough) => cell.s.push_str("{\\strike "),
            Event::Start(Tag::Link { .. }) => cell.s.push_str("{\\cf3 "),
            Event::Start(Tag::Image { .. }) => cell.s.push_str("{\\cf2\\i "),
            Event::End(TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image) => cell.s.push('}'),
            e => {
                if let Event::Text(t) | Event::Code(t) = &e {
                    len += t.chars().count();
                }
                inline(&mut cell, &e);
            }
        }
    }
    // Some air above it.
    o.par(0, 0, 10);
    o.end();
    let n = align.len().max(1);
    // Long columns get more room, but not all of it.
    let need: Vec<usize> = (0..n).map(|i| rows.iter().filter_map(|r| r.get(i)).map(|c| c.1).max().unwrap_or(0).clamp(5, 48)).collect();
    let all: usize = need.iter().sum();
    let k = (WIDE as f32 / all as f32).min(170.0);
    let mut at = 0.0;
    let ends: Vec<usize> = need
        .iter()
        .map(|w| {
            at += *w as f32 * k;
            at.round() as usize
        })
        .collect();
    for (i, r) in rows.iter().enumerate() {
        o.row(&ends, i == 0, true);
        for (j, a) in align.iter().enumerate() {
            let q = match a {
                Alignment::Center => "\\qc",
                Alignment::Right => "\\qr",
                _ => "\\ql",
            };
            let _ = write!(o.s, "\\pard\\plain\\intbl\\f0\\fs21\\cf1\\sb50\\sa50{q}{} ", if i == 0 { "\\b" } else { "" });
            o.s.push_str(r.get(j).map_or("", |c| &c.0));
            o.s.push_str("\\cell\n");
        }
        o.s.push_str("\\row\n");
    }
    o.par(0, 80, 10);
    o.end();
}
/// The lines between two `---` at the very beginning, which are meant for programs.
fn front_matter(s: &str) -> (Option<&str>, &str) {
    let t = s.trim_start_matches('\u{feff}');
    let Some(rest) = t.strip_prefix("---\r\n").or_else(|| t.strip_prefix("---\n")) else { return (None, t) };
    let mut at = 0;
    for l in rest.split_inclusive('\n') {
        if l.trim_end() == "---" {
            return (Some(rest[..at].trim_end()).filter(|f| !f.is_empty()), &rest[at + l.len()..]);
        }
        at += l.len();
    }
    (None, t)
}
/// The words of a piece of HTML.
fn untagged(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = if rest.starts_with("<!--") { rest.find("-->").map(|e| e + 3) } else { rest.find('>').map(|e| e + 1) };
        if rest.starts_with("<br") {
            out.push('\n');
        }
        rest = end.map_or("", |e| &rest[e..]);
    }
    out.push_str(rest);
    let lines: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.join("\n").replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

/// So that nothing in a text is taken for Markdown.
pub fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.trim().chars() {
        match c {
            c if c.is_control() => o.push(' '),
            c if c.is_ascii_punctuation() => o.extend(['\\', c]),
            c => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn go(s: &str) -> String {
        let c = Color::BLACK;
        let r = rtf(s, &Colors { text: c, dim: c, accent: Color::WHITE, well: c, line: c });
        // Every bracket that opens closes again, or the box shows nothing at all.
        let (mut depth, mut esc) = (0i32, false);
        for (i, ch) in r.char_indices() {
            match ch {
                _ if esc => esc = false,
                '\\' => esc = true,
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            assert!(depth > 0 || i == r.len() - 1, "closed too early: {r}");
        }
        assert_eq!(depth, 0, "{r}");
        assert!(r.is_ascii());
        assert_eq!(r.matches("\\trowd").count(), r.matches("\\row\n").count());
        r.split_once("}\n").unwrap().1.to_string()
    }
    #[test]
    fn paragraphs() {
        let r = go("# Titolo\n\nUno **due** *tre* `a{b}` [qui](http://x)\ncosì\n");
        assert!(r.contains("\\fs42") && r.contains("\\b Titolo\\par"));
        assert!(r.contains("Uno {\\b due} {\\i tre} {\\f1\\highlight4 \\u160?a\\{b\\}\\u160?} {\\cf3 qui} cos\\u236?\\par"), "{r}");
        assert!(go("C:\\nuovo 😀").contains("C:\\\\nuovo \\u-10179?\\u-8704?"));
    }
    #[test]
    fn lists() {
        let r = go("- uno\n  - dentro\n- [x] fatto\n- [ ] no\n\n3. tre\n4. quattro\n\n   altro\n");
        for s in ["\\u8226?\\tab uno\\par", "\\u9702?\\tab dentro\\par", "\\u9745?\\tab fatto\\par", "\\u9744?\\tab no\\par", "3.\\tab tre\\par", "4.\\tab quattro\\par", "altro\\par"] {
            assert!(r.contains(s), "{s}\n{r}");
        }
        assert!(!r.contains("\\u8226?\\tab \\u9745?"));
    }
    #[test]
    fn tables_and_code() {
        let r = go("| a | b |\n|---|--:|\n| 1 | **2** |\n| 3 |\n\n```rust\nfn a() {}\n\tx\n```\n\n> citato\n\n---\n");
        assert_eq!(r.matches("\\cell\n").count(), 6, "{r}");
        assert!(r.contains("\\qr") && r.contains("{\\b 2}"));
        assert!(r.contains("fn a() \\{\\}\\line \\tab x\\cell"), "{r}");
        assert!(r.contains("\\cf2\\li360"));
    }
    #[test]
    fn what_is_not_for_reading() {
        let r = go("---\ntipo: \"x\"\n---\n<p align=\"center\"><b>Ciao</b><!-- no --></p>\n\ntesto <b>x</b>\n");
        assert!(r.contains("tipo: \"x\"\\cell") && r.contains("Ciao\\par") && r.contains("testo x\\par"), "{r}");
        assert!(!r.contains('<') && !r.contains("no\\par"));
        go("");
        go("- \n\n>\n\n| a |\n|---|\n");
        go("* a\n\n  > b\n  > ```\n  > c\n  > ```\n1. ");
    }
}
