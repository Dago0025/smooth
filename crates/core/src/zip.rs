//! Taking single files out of a zip archive, which is what documents of Office are.
use std::collections::HashMap;

/// Where each file is in the archive.
pub struct Zip<'a> {
    b: &'a [u8],
    files: HashMap<String, Entry>,
}
#[derive(Clone, Copy)]
struct Entry {
    packed: bool,
    len: usize,
    at: usize,
}
/// Nothing unpacks to more than this; what claims to is up to no good.
const MOST: usize = 256 << 20;

fn u16_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn u32_at(b: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize)
}

impl<'a> Zip<'a> {
    pub fn open(b: &'a [u8]) -> Option<Zip<'a>> {
        // The list is at the end, before a comment of any length.
        let from = b.len().saturating_sub(66_000);
        let end = from + b[from..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (count, mut at) = (u16_at(b, end + 10)?, u32_at(b, end + 16)?);
        let mut files = HashMap::new();
        for _ in 0..count {
            if b.get(at..at + 4)? != b"PK\x01\x02" {
                break;
            }
            let (name, extra, comment) = (u16_at(b, at + 28)?, u16_at(b, at + 30)?, u16_at(b, at + 32)?);
            let n = String::from_utf8_lossy(b.get(at + 46..at + 46 + name)?).replace('\\', "/");
            files.insert(n, Entry { packed: u16_at(b, at + 10)? == 8, len: u32_at(b, at + 20)?, at: u32_at(b, at + 42)? });
            at += 46 + name + extra + comment;
        }
        Some(Zip { b, files })
    }
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let e = *self.files.get(name.trim_start_matches('/'))?;
        let start = e.at + 30 + u16_at(self.b, e.at + 26)? + u16_at(self.b, e.at + 28)?;
        let data = self.b.get(start..start.checked_add(e.len)?)?;
        if e.packed {
            miniz_oxide::inflate::decompress_to_vec_with_limit(data, MOST).ok()
        } else {
            Some(data.to_vec())
        }
    }
    pub fn text(&self, name: &str) -> Option<String> {
        String::from_utf8(self.read(name)?).ok().map(|s| s.trim_start_matches('\u{feff}').to_string())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// An archive with these files, every other one packed.
    pub fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (i, (name, data)) in files.iter().enumerate() {
            let body = if i % 2 == 0 { data.to_vec() } else { miniz_oxide::deflate::compress_to_vec(data, 6) };
            let at = out.len() as u32;
            let mut both = vec![0u8; 0];
            both.extend([20, 0, 0, 0, (i % 2 * 8) as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            both.extend((body.len() as u32).to_le_bytes());
            both.extend((data.len() as u32).to_le_bytes());
            both.extend((name.len() as u16).to_le_bytes());
            both.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&both);
            out.extend(name.as_bytes());
            out.extend(&body);
            list.extend(b"PK\x01\x02\x14\0");
            list.extend(&both);
            list.extend([0; 10]);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((list.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    #[test]
    fn there_and_back() {
        let long = "ciao ".repeat(1000);
        let b = pack(&[("a.txt", b"uno"), ("dir/b.xml", long.as_bytes())]);
        let z = Zip::open(&b).unwrap();
        assert_eq!((z.text("a.txt").as_deref(), z.text("/dir/b.xml")), (Some("uno"), Some(long)));
        assert_eq!(z.text("c"), None);
    }
    #[test]
    fn broken_ones() {
        let b = pack(&[("a.txt", b"uno"), ("b", b"due")]);
        for n in 0..b.len() {
            if let Some(z) = Zip::open(&b[..n]) {
                z.read("a.txt");
            }
            let mut c = b.clone();
            c[n] ^= 0xff;
            if let Some(z) = Zip::open(&c) {
                z.read("a.txt");
                z.read("b");
            }
        }
    }
}
