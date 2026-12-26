//! Tables written as text: which sign parts the columns, and what is in the cells.
use std::cmp::Ordering;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Columns that hold numbers.
    pub numbers: Vec<bool>,
}

/// Read a table. `cut`: the text goes on, so its last line may be half a line.
pub fn read(text: &str, tabs: bool, cut: bool) -> Table {
    let text = text.trim_start_matches('\u{feff}');
    // A first line of Excel's that says it.
    let (told, text) = match text.lines().next().and_then(|l| l.trim_end().strip_prefix("sep=")) {
        Some(s) if s.chars().count() == 1 => (s.chars().next(), text.split_once('\n').map_or("", |t| t.1)),
        _ => (None, text),
    };
    let by = told.unwrap_or_else(|| if tabs { '\t' } else { sign(text) });
    let mut rows = cells(text, by);
    if cut && rows.len() > 1 {
        rows.pop();
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    if rows.is_empty() {
        return Table::default();
    }
    let n = rows.iter().map(Vec::len).max().unwrap_or(0);
    rows.iter_mut().for_each(|r| r.resize(n, String::new()));
    let head = rows.remove(0);
    let numbers = (0..n)
        .map(|i| {
            let mut some = rows.iter().take(500).map(|r| r[i].trim()).filter(|c| !c.is_empty()).peekable();
            some.peek().is_some() && some.all(|c| number(c).is_some())
        })
        .collect();
    Table { head, rows, numbers }
}
impl Table {
    /// Put the rows in the order of a column. Empty cells come last either way.
    pub fn sort(&mut self, column: usize, down: bool) {
        let numbers = self.numbers.get(column).copied().unwrap_or(false);
        self.rows.sort_by(|a, b| {
            let (a, b) = (a[column].trim(), b[column].trim());
            let o = match (a.is_empty(), b.is_empty()) {
                (true, true) => return Ordering::Equal,
                (true, false) => return Ordering::Greater,
                (false, true) => return Ordering::Less,
                _ if numbers => number(a).partial_cmp(&number(b)).unwrap_or(Ordering::Equal),
                _ => natural(&a.to_lowercase(), &b.to_lowercase()),
            };
            if down {
                o.reverse()
            } else {
                o
            }
        });
    }
}

/// Words with numbers in them by the numbers: `n. 9` before `n. 10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    loop {
        let split = |s: &str| {
            let digit = s.starts_with(|c: char| c.is_ascii_digit());
            (digit, s.find(|c: char| c.is_ascii_digit() != digit).unwrap_or(s.len()))
        };
        if a.is_empty() || b.is_empty() {
            return a.len().cmp(&b.len());
        }
        let ((da, na), (db, nb)) = (split(a), split(b));
        let (x, y) = (&a[..na], &b[..nb]);
        let o = if da && db {
            let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            x.len().cmp(&y.len()).then(x.cmp(y))
        } else {
            x.cmp(y)
        };
        if o != Ordering::Equal {
            return o;
        }
        (a, b) = (&a[na..], &b[nb..]);
    }
}

/// The sign that parts the first lines into the same number of columns, and into the most.
fn sign(text: &str) -> char {
    let lines: String = text.split_inclusive('\n').take(20).collect();
    let score = |by: char| {
        let rows: Vec<usize> = cells(&lines, by).iter().map(Vec::len).filter(|n| *n > 0).collect();
        let first = rows.first().copied().unwrap_or(0);
        let alike = rows.iter().filter(|n| **n == first).count();
        if first < 2 {
            0
        } else {
            alike * 1000 / rows.len().max(1) * 100 + first
        }
    };
    // Of equals the first: numbers with a decimal comma are common where the semicolon is.
    [';', '\t', ',', '|'].into_iter().rev().max_by_key(|c| score(*c)).filter(|c| score(*c) > 0).unwrap_or('\0')
}
fn cells(text: &str, by: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if quoted => cell.push(c),
            c if c == by => row.push(std::mem::take(&mut cell)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// `1.234,56`, `1,234.56`, `12 %`, `€ 5`. Of a single sign with three figures after it nobody can tell; it parts thousands
/// only if there is more than one.
pub fn number(s: &str) -> Option<f64> {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && !matches!(c, '€' | '$' | '£' | '%' | '\'' | '’')).collect();
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+')) || !s.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (dots, commas) = (s.matches('.').count(), s.matches(',').count());
    let s = match (dots, commas) {
        (0, 1) => s.replace(',', "."),
        (_, 1) if s.rfind(',') > s.rfind('.') => s.replace('.', "").replace(',', "."),
        (1, _) => s.replace(',', ""),
        // Three numbers with dots between them are a date or an address, unless they are groups of three.
        (_, 0) if dots > 1 && s.split('.').skip(1).any(|g| g.len() != 3) => return None,
        (_, 0) if dots > 1 => s.replace('.', ""),
        (0, _) => s.replace(',', ""),
        _ => return None,
    };
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(s: &str) -> Table {
        read(s, false, false)
    }
    #[test]
    fn columns() {
        let a = t("nome;prezzo;nota\r\nMela;1,20;\"dolce; rossa\"\r\nPera;0,90;\"dice \"\"sì\"\"\"\r\n");
        assert_eq!(a.head, ["nome", "prezzo", "nota"]);
        assert_eq!(a.rows, [["Mela", "1,20", "dolce; rossa"], ["Pera", "0,90", "dice \"sì\""]]);
        assert_eq!(a.numbers, [false, true, false]);
        assert_eq!(t("a,b\n1,2\n").head.len(), 2);
        assert_eq!(t("a\tb\n1\t2").head.len(), 2);
        assert_eq!(t("sep=|\na|b,c\n").head, ["a", "b,c"]);
        assert_eq!(t("una sola\nuno, due\n").head, ["una sola"]);
        assert_eq!(read("a,b\n1;2\n", true, false).head, ["a,b"]);
    }
    #[test]
    fn odd_ones() {
        assert_eq!(t(""), Table::default());
        assert_eq!(t("a,b,c\n1\n\n1,2,3,4\n").rows, [["1", "", "", ""], ["1", "2", "3", "4"]]);
        assert_eq!(t("a,b\n\"zwei\nZeilen\",2").rows, [["zwei\nZeilen", "2"]]);
        assert_eq!(read("a,b\n1,2\n3", false, true).rows.len(), 1, "half a line is left out");
    }
    #[test]
    fn order() {
        let mut a = t("n;v\nb;10\na;9\n;\nC;1.000,5\nd;");
        a.sort(1, false);
        assert_eq!(a.rows.iter().map(|r| r[1].as_str()).collect::<Vec<_>>(), ["9", "10", "1.000,5", ""]);
        a.sort(1, true);
        assert_eq!(a.rows[0][1], "1.000,5");
        assert_eq!(a.rows[3][1], "");
        a.sort(0, false);
        assert_eq!(a.rows.iter().map(|r| r[0].as_str()).collect::<String>(), "abCd");
    }
    #[test]
    fn numbers_in_words() {
        let mut v = ["n 10", "n 9", "a", "n 9b", "n 09", "n"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["a", "n", "n 9", "n 09", "n 9b", "n 10"]);
    }
    #[test]
    fn figures() {
        assert_eq!(["1.234,56", "1,234.56", "12 %", "€ 5", "-3", "1.234.567", "1,234,567"].map(number), [1234.56, 1234.56, 12.0, 5.0, -3.0, 1234567.0, 1234567.0].map(Some));
        assert_eq!(["", "-", "a1", "26.12.2026", "10.0.0.1", "2026/12"].map(number), [None; 6]);
    }
}
