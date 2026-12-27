//! E-mails that were saved as a file (EML), as a page to look at. A letter comes from anyone, so the page is made such that
//! nothing in it can run, and nothing in it reaches the sender: not even a picture is fetched, as that would tell him that
//! and when it was read.
use crate::i18n::tr;
use mail_parser::{Address, Message, MessageParser, MessagePart, MimeHeaders, PartType};
use std::fmt::Write;

/// Where the page seems to be. There is no such server: whoever shows it answers for it, with `Mail::answer`.
pub const HOME: &str = "https://mail.invalid/";
const BODY: &str = "https://mail.invalid/body";

#[derive(Clone, Debug, Default)]
pub struct File {
    pub name: String,
    pub size: u64,
}
#[derive(Clone, Debug, Default)]
pub struct Mail {
    pub subject: String,
    pub from: String,
    pub to: String,
    pub cc: String,
    /// When it was sent, in seconds since 1970.
    pub sent: Option<i64>,
    pub files: Vec<File>,
    /// Who sent the envelope, if this is a letter of the Italian certified mail that was in one.
    pub envelope: Option<String>,
    /// For a browser.
    html: String,
    /// The same without any shape.
    pub text: String,
    /// It wants pictures from the web.
    pub remote: bool,
    /// The pictures it brings along, with their type.
    pictures: Vec<(String, Vec<u8>)>,
}

/// How the page looks around the letter itself, as CSS colors.
#[derive(Clone, Debug, Default)]
pub struct Style {
    pub paper: String,
    pub text: String,
    pub dim: String,
    pub line: String,
    pub dark: bool,
}

pub fn read(b: &[u8]) -> Option<Mail> {
    let m = MessageParser::default().parse(b)?;
    // Any text is a letter without a head to it.
    if m.from().is_none() && m.subject().is_none() && m.date().is_none() && m.to().is_none() {
        return None;
    }
    // Certified mail puts the letter into another one, whose text only says so.
    let inner = m.attachments().find(|p| p.attachment_name().is_some_and(|n| n.eq_ignore_ascii_case("postacert.eml")));
    if let Some(inner) = inner.and_then(|p| p.message().map(|m| m.clone().into_owned()).or_else(|| Some(MessageParser::default().parse(p.contents())?.into_owned()))) {
        let mut mail = letter(&inner);
        mail.envelope = Some(people(m.from()));
        return Some(mail);
    }
    Some(letter(&m))
}
fn people(a: Option<&Address>) -> String {
    let one = |a: &mail_parser::Addr| {
        let (name, at) = (a.name().unwrap_or_default().trim(), a.address().unwrap_or_default().trim());
        match (name, at) {
            ("", at) => at.to_string(),
            (name, "") => name.to_string(),
            (name, at) if name.eq_ignore_ascii_case(at) => at.to_string(),
            // The address as well, always: anyone can write any name.
            (name, at) => format!("{name} <{at}>"),
        }
    };
    a.map(|a| a.iter().map(one).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}
fn letter(m: &Message) -> Mail {
    let (mut html, mut text, mut pictures, mut used) = (String::new(), String::new(), vec![], vec![]);
    // Text, a picture, text again: some programs write letters like that.
    for &i in &m.html_body {
        match &m.parts[i as usize].body {
            PartType::Html(h) => html += &disarm(h),
            PartType::Text(t) => {
                let _ = write!(html, "<pre>{}</pre>", escape(t));
            }
            PartType::Binary(b) | PartType::InlineBinary(b) => {
                if let Some(kind) = picture(&m.parts[i as usize]) {
                    let _ = write!(html, "<p><img src=\"{HOME}{}\"></p>", pictures.len());
                    pictures.push((kind, b.to_vec()));
                    used.push(i);
                }
            }
            _ => {}
        }
    }
    for i in 0..m.text_body_count() {
        text += m.body_text(i).as_deref().unwrap_or_default();
        text.push('\n');
    }
    // Pictures in the letter are called by an id that they have.
    for (i, p) in m.parts.iter().enumerate() {
        let (Some(id), Some(kind)) = (p.content_id(), picture(p)) else { continue };
        let id = id.trim_matches(['<', '>', ' ']);
        if id.is_empty() {
            continue;
        }
        let there = format!("{HOME}{}", pictures.len());
        let mut found = false;
        for name in [format!("cid:{}", escape(id)), format!("cid:{id}"), format!("cid:{}", id.replace('@', "%40"))] {
            // The longer ids first is not needed: what follows an id is the end of the address.
            for end in ["\"", "'", ")", " ", ">", "&quot;"] {
                let (a, b) = (format!("{name}{end}"), format!("{there}{end}"));
                if html.contains(&a) {
                    html = html.replace(&a, &b);
                    found = true;
                }
            }
        }
        if found {
            pictures.push((kind, p.contents().to_vec()));
            used.push(i as u32);
        }
    }
    let files = m.attachments.iter().filter(|i| !used.contains(i)).map(|&i| {
        let p = &m.parts[i as usize];
        let name = p.attachment_name().map(String::from).or_else(|| p.message().and_then(|m| m.subject()).map(|s| format!("{s}.eml")));
        File { name: name.unwrap_or_else(|| tr("Without a name").into()), size: p.contents().len() as u64 }
    });
    Mail {
        subject: m.subject().unwrap_or_default().trim().into(),
        from: people(m.from()),
        to: people(m.to()),
        cc: people(m.cc()),
        sent: m.date().map(|d| d.to_timestamp()),
        files: files.collect(),
        envelope: None,
        remote: remote(&html),
        html,
        text: text.trim().into(),
        pictures,
    }
}
/// Its type, if it is a picture a browser shows.
fn picture(p: &MessagePart) -> Option<String> {
    let t = p.content_type()?;
    let sub = t.subtype()?.to_ascii_lowercase();
    (t.ctype().eq_ignore_ascii_case("image") && sub.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))).then(|| format!("image/{sub}"))
}
/// Tags that could call a server although all else is forbidden, or change what addresses mean, become unknown ones.
fn disarm(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + 64);
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out += &rest[..=i];
        rest = &rest[i + 1..];
        let name = rest.bytes().take_while(|b| b.is_ascii_alphanumeric()).count();
        if ["link", "meta", "base", "script", "iframe", "frame", "object", "embed"].iter().any(|t| rest[..name].eq_ignore_ascii_case(t)) {
            out += "x-";
        } else if ["a", "area"].iter().any(|t| rest[..name].eq_ignore_ascii_case(t)) {
            // Links open another window, which there is not. One that opens in place would leave nothing of the letter.
            let end = tag(rest);
            let lower = rest[..end].to_ascii_lowercase();
            let mut from = 0;
            for (i, _) in lower.match_indices("target") {
                out += &rest[from..i];
                out += "x-";
                from = i;
            }
            out += &rest[from..end];
            rest = &rest[end..];
        }
    }
    out + rest
}
/// How long a tag is. What is in quotes does not end it.
fn tag(s: &str) -> usize {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (None, b'>') => return i,
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), b) if b == q => quote = None,
            _ => {}
        }
    }
    s.len()
}
/// Whether a picture or a style comes from a server.
fn remote(html: &str) -> bool {
    let h = html.to_ascii_lowercase();
    ["src=", "background=", "url("].iter().any(|k| {
        h.match_indices(k).any(|(i, _)| {
            let at = h[i + k.len()..].trim_start_matches(['"', '\'', ' ']);
            at.starts_with("//") || at.starts_with("http") && !at.starts_with(HOME)
        })
    })
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// What the answers for the page must say, so that the browser asks nobody else for anything.
pub const RULES: &str = "Content-Security-Policy: default-src 'none'; img-src https://mail.invalid data:; style-src 'unsafe-inline'; font-src data:; \
                         frame-src https://mail.invalid; form-action 'none'; base-uri 'none'\r\nX-DNS-Prefetch-Control: off\r\nReferrer-Policy: no-referrer\r\n\
                         X-Content-Type-Options: nosniff";

impl Mail {
    /// What belongs to an address: its type, and the bytes. None for all that is not part of the letter.
    pub fn answer(&self, url: &str, s: &Style, sent: &str, bytes: impl Fn(u64) -> String) -> Option<(String, Vec<u8>)> {
        let page = || "text/html; charset=utf-8".to_string();
        if url == HOME {
            return Some((page(), self.head(s, sent, bytes).into_bytes()));
        }
        if url == BODY {
            // Most letters are made for white paper and nothing else. Only plain text can follow the colors of the window.
            let plain = !self.shaped();
            let (back, ink) = if plain { (s.paper.as_str(), s.text.as_str()) } else { ("#fff", "#1b1b1b") };
            let scheme = if plain && s.dark { "dark" } else { "light" };
            let css = format!(
                ":root{{color-scheme:{scheme}}}body{{background:{back};color:{ink};font:14px 'Segoe UI',sans-serif;margin:16px 22px;overflow-wrap:break-word}}\
                 pre{{font:inherit;white-space:pre-wrap;margin:0 0 1em}}img{{max-width:100%}}"
            );
            return Some((page(), format!("<!doctype html><base target=_blank><style>{css}</style>{}", self.html).into_bytes()));
        }
        let (kind, b) = self.pictures.get(url.strip_prefix(HOME)?.parse::<usize>().ok()?)?;
        Some((kind.clone(), b.clone()))
    }
    fn shaped(&self) -> bool {
        self.html.replace("<pre>", "").replace("</pre>", "").contains('<')
    }
    /// The page: what is written on the envelope, and the letter in a frame of its own, so that it cannot paint over that.
    fn head(&self, s: &Style, sent: &str, bytes: impl Fn(u64) -> String) -> String {
        let mut o = format!(
            "<!doctype html><title>.</title><style>\
             :root{{color-scheme:{};background:{};color:{};font:13px 'Segoe UI',sans-serif;height:100%}}\
             body{{margin:0;height:100%;display:flex;flex-direction:column}}\
             header{{padding:14px 22px 12px;border-bottom:1px solid {line};max-height:45%;overflow:auto;box-sizing:border-box;flex:none;overflow-wrap:anywhere}}\
             h1{{font-size:18px;font-weight:600;margin:0 0 8px}}\
             p{{margin:2px 0;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;overflow:hidden}}\
             b{{font-weight:400;color:{dim};margin-right:6px}}\
             .files{{display:flex;flex-wrap:wrap;gap:6px;margin-top:10px}}.files span{{border:1px solid {line};border-radius:7px;padding:4px 9px}}\
             i{{font-style:normal;color:{dim}}}.note{{color:{dim};margin-top:8px}}\
             iframe{{border:0;background:#fff;flex:1;min-height:0;width:100%}}</style><header>",
            if s.dark { "dark" } else { "light" },
            s.paper,
            s.text,
            line = s.line,
            dim = s.dim,
        );
        let subject = if self.subject.is_empty() { tr("No subject") } else { &self.subject };
        let _ = write!(o, "<h1>{}</h1>", escape(subject));
        for (k, v) in self.facts(sent) {
            let _ = write!(o, "<p><b>{}</b>{}</p>", escape(k), escape(v));
        }
        if !self.files.is_empty() {
            o += "<div class=files>";
            for f in &self.files {
                let _ = write!(o, "<span>{} <i>{}</i></span>", escape(&f.name), escape(&bytes(f.size)));
            }
            o += "</div>";
        }
        for note in self.notes(self.remote) {
            let _ = write!(o, "<div class=note>{}</div>", escape(&note));
        }
        // Of the same place, or the arrow keys could not scroll it. It has no scripts that could make use of that.
        let _ = write!(o, "</header><iframe src=\"{BODY}\" sandbox=\"allow-same-origin\"></iframe>");
        o
    }
    fn facts<'a>(&'a self, sent: &'a str) -> impl Iterator<Item = (&'static str, &'a str)> {
        [(tr("From"), self.from.as_str()), (tr("To"), &self.to), (tr("Copy to"), &self.cc), (tr("Sent"), sent)].into_iter().filter(|f| !f.1.is_empty())
    }
    fn notes(&self, remote: bool) -> Vec<String> {
        let mut v = vec![];
        if let Some(e) = &self.envelope {
            v.push(tr("Certified mail, delivered by {}. The signature was not checked.").replace("{}", e));
        }
        if remote {
            v.push(tr("Pictures from the web are not loaded, as the sender could see that you read this.").into());
        }
        v
    }
    /// As Markdown, where there is no browser.
    pub fn markdown(&self, sent: &str, bytes: impl Fn(u64) -> String) -> String {
        use crate::markdown::plain;
        let mut o = format!("# {}\n\n", plain(if self.subject.is_empty() { tr("No subject") } else { &self.subject }));
        o += &self.facts(sent).map(|(k, v)| format!("**{}:** {}", plain(k), plain(v))).collect::<Vec<_>>().join("\\\n");
        o += "\n\n";
        for f in &self.files {
            let _ = writeln!(o, "- {} ({})", plain(&f.name), plain(&bytes(f.size)));
        }
        for n in self.notes(false) {
            let _ = writeln!(o, "\n{}", plain(&n));
        }
        o += "\n---\n\n";
        for p in self.text.replace('\r', "").split("\n\n").filter(|p| !p.trim().is_empty()) {
            o += &p.trim().lines().map(plain).collect::<Vec<_>>().join("\\\n");
            o += "\n\n";
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn style() -> Style {
        Style { paper: "#111".into(), text: "#eee".into(), dim: "#999".into(), line: "#333".into(), dark: true }
    }
    fn get(m: &Mail, url: &str) -> String {
        String::from_utf8(m.answer(url, &style(), "oggi", |n| format!("{n} B")).unwrap().1).unwrap()
    }
    const SHAPED: &str = "From: =?utf-8?Q?Societ=C3=A0_<b>?= <info@example.com>\r\nTo: a@example.com, B <b@example.com>\r\nSubject: =?iso-8859-1?Q?Perch=E9?=\r\n\
        Date: Sun, 27 Dec 2026 17:45:00 +0100\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=X\r\n\r\n\
        --X\r\nContent-Type: multipart/related; boundary=Y\r\n\r\n\
        --Y\r\nContent-Type: text/html; charset=windows-1252\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n\
        <LINK rel=3Dpreconnect href=3D\"https://spy.example\"><p>costa 5 =80</p><img src=3D\"cid:logo@x\"><img src=3D'https://spy.example/1.gif'><script>alert(1)</script>\r\n\
        --Y\r\nContent-Type: image/png\r\nContent-ID: <logo@x>\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw==\r\n--Y--\r\n\
        --X\r\nContent-Type: application/pdf; name=\"conto.pdf\"\r\nContent-Disposition: attachment; filename=\"conto <1>.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nAAAA\r\n--X--\r\n";
    #[test]
    fn a_shaped_letter() {
        let m = read(SHAPED.as_bytes()).unwrap();
        assert_eq!((m.subject.as_str(), m.from.as_str()), ("Perché", "Società <b> <info@example.com>"));
        assert_eq!((m.to.as_str(), m.sent), ("a@example.com, B <b@example.com>", Some(1798389900)));
        assert_eq!(m.files.iter().map(|f| (f.name.as_str(), f.size)).collect::<Vec<_>>(), [("conto <1>.pdf", 3)]);
        let body = get(&m, BODY);
        assert!(body.contains("costa 5 €") && body.contains("src=\"https://mail.invalid/0\""), "{body}");
        assert!(!body.to_lowercase().contains("<link") && !body.contains("<script"), "{body}");
        assert!(m.remote);
        assert_eq!(m.answer("https://mail.invalid/0", &style(), "", |_| String::new()).unwrap(), ("image/png".into(), b"\x89PNG".to_vec()));
        let head = get(&m, HOME);
        assert!(head.contains("Società &lt;b&gt; &lt;info@example.com&gt;") && head.contains("conto &lt;1&gt;.pdf <i>3 B</i>"), "{head}");
        for no in ["https://mail.invalid/1", "https://mail.invalid/x", "https://spy.example/1.gif", "https://mail.invalid.example/0"] {
            assert!(m.answer(no, &style(), "", |_| String::new()).is_none(), "{no}");
        }
    }
    #[test]
    fn links_lead_nowhere() {
        assert_eq!(disarm("<a href='a>b' TARGET=_self>x</a> target <abbr target=1><AREA target=_top>"), "<a href='a>b' x-TARGET=_self>x</a> target <abbr target=1><AREA x-target=_top>");
        // Never closed.
        assert_eq!(disarm("<a href=\"è target"), "<a href=\"è x-target");
    }
    #[test]
    fn a_plain_letter() {
        let m = read(b"From: a@example.com\nSubject: Ciao\n\nuno <due>\ntre\n").unwrap();
        assert!(get(&m, BODY).contains("<pre>uno &lt;due&gt;\ntre") && get(&m, BODY).contains("background:#111"));
        assert!(!m.remote && m.files.is_empty());
        let md = m.markdown("oggi", |_| String::new());
        assert!(md.starts_with("# Ciao\n") && md.contains("uno \\<due\\>\\\ntre"), "{md}");
    }
    #[test]
    fn certified_mail() {
        let outer = "From: posta-certificata@pec.example\r\nSubject: POSTA CERTIFICATA: Fattura\r\nContent-Type: multipart/mixed; boundary=X\r\n\r\n--X\r\nContent-Type: text/plain\r\n\r\nMessaggio di posta certificata\r\n\
            --X\r\nContent-Type: message/rfc822; name=\"postacert.eml\"\r\nContent-Disposition: attachment; filename=\"postacert.eml\"\r\n\r\nFrom: ditta@pec.example\r\nSubject: Fattura\r\n\r\nIn allegato.\r\n--X--\r\n";
        let m = read(outer.as_bytes()).unwrap();
        assert_eq!((m.subject.as_str(), m.from.as_str(), m.envelope.as_deref()), ("Fattura", "ditta@pec.example", Some("posta-certificata@pec.example")));
        assert_eq!(m.text, "In allegato.");
    }
    #[test]
    fn what_is_none() {
        assert!(read(b"").is_none() && read(b"solo testo").is_none());
        // Cut off anywhere, it is still read without trouble.
        for n in 0..SHAPED.len() {
            read(&SHAPED.as_bytes()[..n]);
        }
    }
}
