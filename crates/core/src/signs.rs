//! Signs that are not on every keyboard, to be put where the user is writing.
use crate::search::fold;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Letters,
    Quotes,
    Money,
    Maths,
    Arrows,
    Marks,
    Code,
}
pub struct Sign {
    pub c: char,
    pub group: Group,
    /// Its name, which is also what a search finds it by. In both languages here and not among the texts of the interface,
    /// as somebody may know it by either.
    en: &'static str,
    it: &'static str,
}
impl Sign {
    pub fn name(&self) -> &'static str {
        if crate::i18n::language_code() == "it" {
            self.it
        } else {
            self.en
        }
    }
}

macro_rules! signs {
    ($($g:ident: $($c:literal $en:literal $it:literal),+;)+) => { &[$($(Sign { c: $c, group: Group::$g, en: $en, it: $it }),+),+] };
}
pub const ALL: &[Sign] = signs! {
    Letters:
        'À' "A grave" "A accento grave", 'È' "E grave" "E accento grave", 'É' "E acute" "E accento acuto", 'Ì' "I grave" "I accento grave",
        'Ò' "O grave" "O accento grave", 'Ù' "U grave" "U accento grave", 'Á' "A acute" "A accento acuto", 'á' "a acute" "a accento acuto",
        'Í' "I acute" "I accento acuto", 'í' "i acute" "i accento acuto", 'Ó' "O acute" "O accento acuto", 'ó' "o acute" "o accento acuto",
        'Ú' "U acute" "U accento acuto", 'ú' "u acute" "u accento acuto", 'Â' "A circumflex" "A circonflesso", 'â' "a circumflex" "a circonflesso",
        'Ê' "E circumflex" "E circonflesso", 'ê' "e circumflex" "e circonflesso", 'Î' "I circumflex" "I circonflesso", 'î' "i circumflex" "i circonflesso",
        'Ô' "O circumflex" "O circonflesso", 'ô' "o circumflex" "o circonflesso", 'Ä' "A umlaut" "A dieresi umlaut", 'ä' "a umlaut" "a dieresi umlaut",
        'Ë' "E diaeresis" "E dieresi", 'ë' "e diaeresis" "e dieresi", 'Ö' "O umlaut" "O dieresi umlaut", 'ö' "o umlaut" "o dieresi umlaut",
        'Ü' "U umlaut" "U dieresi umlaut", 'ü' "u umlaut" "u dieresi umlaut", 'ß' "sharp s" "s tedesca eszett", 'Ç' "C cedilla" "C cediglia",
        'ç' "c cedilla" "c cediglia", 'Ñ' "N tilde" "N tilde spagnola", 'ñ' "n tilde" "n tilde spagnola", 'Ã' "A tilde" "A tilde portoghese",
        'ã' "a tilde" "a tilde portoghese", 'Õ' "O tilde" "O tilde portoghese", 'õ' "o tilde" "o tilde portoghese", 'Å' "A ring" "A anello",
        'å' "a ring" "a anello", 'Æ' "AE ligature" "AE legatura", 'æ' "ae ligature" "ae legatura", 'Ø' "O stroke" "O barrata diametro",
        'ø' "o stroke" "o barrata diametro", 'Œ' "OE ligature" "OE legatura", 'œ' "oe ligature" "oe legatura";
    Quotes:
        '«' "left guillemet quote" "virgolette caporali aperte", '»' "right guillemet quote" "virgolette caporali chiuse", '“' "left double quote" "virgolette doppie aperte",
        '”' "right double quote" "virgolette doppie chiuse", '„' "low double quote" "virgolette basse", '‘' "left single quote" "apice aperto virgolette semplici",
        '’' "apostrophe right single quote" "apostrofo tipografico apice chiuso", '–' "en dash" "trattino medio lineetta", '—' "em dash" "trattino lungo lineetta", '…' "ellipsis dots" "puntini di sospensione",
        '•' "bullet" "punto elenco", '·' "middle dot" "punto a mezza altezza", '¡' "inverted exclamation mark" "esclamativo rovesciato", '¿' "inverted question mark" "interrogativo rovesciato",
        '\u{a0}' "no-break space" "spazio unificatore non divisibile";
    Money:
        '€' "euro" "euro", '£' "pound" "sterlina", '$' "dollar" "dollaro", '¥' "yen yuan" "yen yuan", '¢' "cent" "centesimo", '₣' "French franc" "franco", '₹' "rupee" "rupia", '₿' "bitcoin" "bitcoin";
    Maths:
        '×' "times multiplication" "per moltiplicazione", '÷' "division" "diviso divisione", '±' "plus minus" "più o meno", '−' "minus" "meno", '≈' "almost equal" "circa uguale", '≠' "not equal" "diverso",
        '≤' "less or equal" "minore o uguale", '≥' "greater or equal" "maggiore o uguale", '∞' "infinity" "infinito", '√' "square root" "radice quadrata", '∑' "sum" "sommatoria", '∆' "delta difference" "delta differenza",
        'π' "pi" "pi greco", 'µ' "micro" "micro", 'Ω' "ohm omega" "ohm omega", '°' "degree" "gradi", '‰' "per mille" "per mille", '¹' "superscript one" "apice uno", '²' "superscript two squared" "apice due quadrato",
        '³' "superscript three cubed" "apice tre cubo", '½' "one half" "mezzo un mezzo", '⅓' "one third" "terzo un terzo", '¼' "one quarter" "quarto un quarto", '¾' "three quarters" "tre quarti";
    Arrows:
        '→' "right arrow" "freccia destra", '←' "left arrow" "freccia sinistra", '↑' "up arrow" "freccia su", '↓' "down arrow" "freccia giù", '↔' "left right arrow" "freccia doppia orizzontale",
        '↕' "up down arrow" "freccia doppia verticale", '⇒' "double right arrow implies" "freccia destra implica", '⇐' "double left arrow" "freccia sinistra doppia", '↗' "up right arrow" "freccia in alto a destra",
        '↘' "down right arrow" "freccia in basso a destra", '↵' "return arrow enter" "freccia invio a capo", '↻' "clockwise arrow reload" "freccia ricarica", '▶' "right triangle play" "triangolo destra", '▼' "down triangle" "triangolo giù";
    Marks:
        '©' "copyright" "copyright", '®' "registered" "marchio registrato", '™' "trademark" "marchio trademark", '§' "section" "paragrafo sezione", '¶' "pilcrow paragraph" "a capo piede di mosca", '†' "dagger" "croce obelisco",
        'ª' "feminine ordinal" "ordinale femminile", 'º' "masculine ordinal" "ordinale maschile", '№' "numero sign" "numero", '✓' "check mark" "spunta visto", '✗' "cross mark" "croce errore", '★' "star" "stella piena",
        '☆' "white star" "stella vuota", '♥' "heart" "cuore", '☎' "telephone" "telefono", '✉' "envelope mail" "busta mail", '⚠' "warning" "attenzione avviso", '■' "black square" "quadrato pieno",
        '□' "white square" "quadrato vuoto casella", '●' "black circle" "cerchio pieno", '○' "white circle" "cerchio vuoto";
    Code:
        '`' "backtick grave accent" "accento grave apice inverso backtick", '~' "tilde" "tilde", '{' "left curly bracket brace" "graffa aperta parentesi", '}' "right curly bracket brace" "graffa chiusa parentesi",
        '[' "left square bracket" "quadra aperta parentesi", ']' "right square bracket" "quadra chiusa parentesi", '|' "vertical bar pipe" "barra verticale pipe", '\\' "backslash" "barra inversa backslash",
        '#' "hash number" "cancelletto hashtag", '@' "at sign" "chiocciola", '^' "caret circumflex" "accento circonflesso", '¬' "not sign" "negazione";
};
/// Those at hand before anything was used.
const FIRST: &str = "ÈÉÀÒÙ«»“”–—…•→€©®™°×`~{}";
/// More than anybody can see at once.
const KEPT: usize = 24;

pub fn get(c: char) -> Option<&'static Sign> {
    ALL.iter().find(|s| s.c == c)
}
/// Those with every word of the query at the beginning of a word of their name, or that sign itself. All of them without one.
pub fn find(query: &str) -> Vec<char> {
    let q = query.trim();
    if let Some(s) = q.chars().next().filter(|_| q.chars().count() == 1).and_then(get) {
        return vec![s.c];
    }
    let low = |s: &str| s.chars().map(fold).collect::<String>();
    let words: Vec<String> = q.split_whitespace().map(low).collect();
    let fits = |name: &str| {
        let name = low(name);
        words.iter().all(|w| name.split_whitespace().any(|n| n.starts_with(w.as_str())))
    };
    ALL.iter().filter(|s| fits(s.en) || fits(s.it)).map(|s| s.c).collect()
}
/// The first `n` at hand: those used last, then the usual ones.
pub fn quick(used: &[char], n: usize) -> Vec<char> {
    let mut v: Vec<char> = vec![];
    for c in used.iter().copied().chain(FIRST.chars()) {
        if v.len() < n && get(c).is_some() && !v.contains(&c) {
            v.push(c);
        }
    }
    v
}
/// This one was used.
pub fn note(used: &mut Vec<char>, c: char) {
    used.retain(|u| *u != c);
    used.insert(0, c);
    used.truncate(KEPT);
}

/// The lines they stand in, as places in `list`, each new group on a line of its own and with its name above the first.
pub fn lines(list: &[char], cols: usize, grouped: bool) -> Vec<(Option<Group>, std::ops::Range<usize>)> {
    let group = |i: usize| list.get(i).and_then(|c| get(*c)).map(|s| s.group).filter(|_| grouped);
    let mut v: Vec<(Option<Group>, std::ops::Range<usize>)> = vec![];
    for i in 0..list.len() {
        let new = i == 0 || group(i) != group(i - 1);
        match v.last_mut() {
            Some((_, r)) if !new && r.len() < cols => r.end = i + 1,
            _ => v.push((group(i).filter(|_| new), i..i + 1)),
        }
    }
    v
}
/// The one so many lines further down, or up, in the same column as far as there is one.
pub fn below(lines: &[(Option<Group>, std::ops::Range<usize>)], at: usize, by: i32) -> usize {
    let Some(y) = lines.iter().position(|l| l.1.contains(&at)) else { return 0 };
    let to = (y as i64 + by as i64).clamp(0, lines.len() as i64 - 1) as usize;
    if to == y {
        return at;
    }
    let r = &lines[to].1;
    (r.start + at - lines[y].1.start).min(r.end - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_is_there_once_and_has_names() {
        for (i, s) in ALL.iter().enumerate() {
            assert!(!ALL[..i].iter().any(|t| t.c == s.c), "{} is there twice", s.c);
            assert!(!s.en.is_empty() && !s.it.is_empty(), "{}", s.c);
        }
        assert!(FIRST.chars().all(|c| get(c).is_some()));
    }
    #[test]
    fn found_by_its_name_in_either_language() {
        assert_eq!(find("").len(), ALL.len());
        assert_eq!(find("freccia des")[..], find("arrow right")[..1].iter().copied().chain(['⇒', '↗', '↘']).collect::<Vec<_>>()[..]);
        assert_eq!(find("e acuto"), ['É']);
        assert_eq!(find("PIÙ"), ['±']);
        assert_eq!([find("~"), find("«"), find("graffa chi")], [vec!['~'], vec!['«'], vec!['}']]);
        assert!(find("uro").is_empty() && find("xyz").is_empty(), "only from the beginning of a word");
    }
    #[test]
    fn what_was_used_comes_first() {
        let mut used = vec![];
        assert_eq!(quick(&used, 3), ['È', 'É', 'À']);
        for c in ['Ω', '€', 'Ω', 'É'] {
            note(&mut used, c);
        }
        assert_eq!(used, ['É', 'Ω', '€']);
        assert_eq!(quick(&used, 5), ['É', 'Ω', '€', 'È', 'À']);
        ALL.iter().for_each(|s| note(&mut used, s.c));
        assert_eq!(used.len(), KEPT);
    }
    #[test]
    fn up_and_down_across_groups() {
        // Three letters, two quotes and one more of them on the next line, in rows of two.
        let list = ['À', 'È', 'É', '«', '»', '“'];
        let l = lines(&list, 2, true);
        assert_eq!(l, [(Some(Group::Letters), 0..2), (None, 2..3), (Some(Group::Quotes), 3..5), (None, 5..6)]);
        assert_eq!([below(&l, 1, 1), below(&l, 2, 1), below(&l, 4, -1), below(&l, 1, -1), below(&l, 4, 9), below(&l, 5, 1)], [2, 3, 2, 1, 5, 5]);
        assert_eq!(lines(&list, 4, false), [(None, 0..4), (None, 4..6)]);
        assert!(lines(&[], 4, true).is_empty());
        assert_eq!(below(&[], 3, 1), 0);
    }
}
