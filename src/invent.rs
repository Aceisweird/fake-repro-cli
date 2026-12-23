use crate::{
    privacy::{Guard, NUMBER, formula, normalize},
    table::Table,
};
use regex::{Captures, Regex};
use serde::Serialize;
use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap, HashSet},
    sync::LazyLock,
};
use time::{Date, Month, format_description::well_known::Iso8601};

const SPACE: &[char] = &[' ', '\t', '\r', '\n'];
static PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[^ ,;|'\t"\r\n\x00\[\].:_/-]+"#).unwrap());

fn cells(tables: &[Table]) -> impl Iterator<Item = &str> {
    tables
        .iter()
        .flat_map(|t| t.rows.iter().flatten())
        .map(String::as_str)
}

fn iso(s: &str) -> bool {
    s.len() == 10
        && s.as_bytes()[4] == b'-'
        && s.as_bytes()[7] == b'-'
        && Date::parse(s, &Iso8601::DEFAULT).is_ok()
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn numeric(s: &str) -> &str {
    let n = s.trim_start_matches('0');
    if n.is_empty() { "0" } else { n }
}

// CSV fields can exceed the formatter's width limit. Keep the rightmost
// digits of a long serial and pad shorter ones without a format width.
fn fit_digits(digits: &str, width: usize, fill: char) -> String {
    let mut out = String::with_capacity(width);
    out.extend(std::iter::repeat_n(
        fill,
        width.saturating_sub(digits.len()),
    ));
    out.push_str(&digits[digits.len().saturating_sub(width)..]);
    out
}

fn replacement(body: &str, serial: usize, style: usize) -> String {
    if style != 2 {
        if let Some(c) = NUMBER.captures(body) {
            let width = numeric(&c[2]).len();
            let mut token = format!(
                "{}{}{}",
                &c[1],
                "0".repeat(c[2].len() - width),
                fit_digits(&serial.to_string(), width, '7')
            );
            if let Some(fraction) = c.get(3) {
                token.push('.');
                token.push_str(&"3".repeat(fraction.len() - 1));
            }
            return token;
        }
        if body.contains('@') && !body.starts_with('@') {
            return format!("person{serial}@example.invalid");
        }
    }
    if style == 1
        || (style == 0
            && body.contains([',', ';', '|', '\'', '\t', '"', '\r', '\n', '\0', '[', ']']))
    {
        let shaped = PART.replace_all(body, |c: &Captures<'_>| {
            let part = &c[0];
            if digits(part) {
                fit_digits(&serial.to_string(), part.len(), '0')
            } else {
                format!(
                    "{}{serial}",
                    if part.chars().any(char::is_uppercase) {
                        "X"
                    } else {
                        "x"
                    }
                )
            }
        });
        if shaped != body && !formula(&shaped) {
            return shaped.into_owned();
        }
    }
    format!("demo-{serial}")
}

#[derive(PartialEq, Eq, Hash, Clone, Copy)]
enum Kind {
    Plain,
    Number,
    Case,
}

fn group(body: &str, style: usize) -> (Kind, Cow<'_, str>) {
    if style != 2 {
        if digits(body) {
            return (Kind::Number, Cow::Borrowed(numeric(body)));
        }
        if body.bytes().all(|b| b.is_ascii_alphabetic())
            && (body.bytes().all(|b| b.is_ascii_uppercase())
                || body.bytes().skip(1).all(|b| b.is_ascii_lowercase()))
        {
            return (Kind::Case, Cow::Owned(body.to_ascii_lowercase()));
        }
    }
    (Kind::Plain, Cow::Borrowed(body))
}

fn variant(kind: Kind, original: &str, token: &str) -> String {
    match kind {
        Kind::Number => fit_digits(token, original.len(), '0'),
        Kind::Case if original.bytes().all(|b| b.is_ascii_uppercase()) => {
            token.to_ascii_uppercase()
        }
        Kind::Case if original.as_bytes()[0].is_ascii_uppercase() => {
            let mut title = token.to_owned();
            title[..1].make_ascii_uppercase();
            title
        }
        _ => token.to_owned(),
    }
}

pub fn invent(data: &[Table], guard: &Guard, attempt: usize) -> Option<Vec<Table>> {
    let style = attempt % 3;
    let mut serial = 17 + 101 * attempt;
    let mut used = HashSet::new();
    let mut mapping = HashMap::new();
    let mut dates = BTreeSet::new();
    let mut seen = HashSet::new();
    let mut positions = HashMap::new();
    let mut groups = Vec::new();
    for cell in cells(data) {
        let body = cell.trim_matches(SPACE);
        if body.is_empty() || !seen.insert(body) {
            continue;
        }
        if iso(body) {
            dates.insert(body);
            continue;
        }
        let (kind, base) = group(body, style);
        let &mut pos = positions.entry((kind, base.clone())).or_insert_with(|| {
            groups.push((kind, base, Vec::new()));
            groups.len() - 1
        });
        groups[pos].2.push(body);
    }
    // Try each style twice in the past and once in the future. Fixed years
    // keep a reviewed bundle reproducible across calendar years.
    let year = if attempt < 6 {
        2001 + attempt as i32
    } else {
        2032 + (attempt - 6) as i32
    };
    let mut day = Date::from_calendar_date(year, Month::January, 1).ok()?;
    for body in dates {
        while guard.contains(&day.to_string()) {
            day = day.next_day()?;
        }
        mapping.insert(body, day.to_string());
        used.insert(day.to_string());
        day = day.next_day()?;
    }
    for (kind, base, members) in groups {
        let variants = (0..128).find_map(|_| {
            let token = replacement(
                if members.len() > 1 { &base } else { members[0] },
                serial,
                style,
            );
            serial += 1;
            let variants = if members.len() > 1 {
                members
                    .iter()
                    .map(|m| variant(kind, m, &token))
                    .collect::<Vec<_>>()
            } else {
                vec![token]
            };
            if members.len() > 1 && variants.iter().collect::<HashSet<_>>().len() != members.len() {
                return None;
            }
            let keys: Vec<_> = variants.iter().map(|s| normalize(s)).collect();
            if keys.iter().any(|s| guard.contains(s) || used.contains(s)) {
                return None;
            }
            used.extend(keys);
            Some(variants)
        })?;
        mapping.extend(members.into_iter().zip(variants));
    }
    let mut output = data.to_owned();
    let mut headings: HashMap<String, String> = HashMap::new();
    let mut blanks = HashMap::new();
    for t in &mut output {
        for h in &mut t.header {
            if guard.approved.contains(h) || h.is_empty() {
                continue;
            }
            let name = headings.entry(h.clone()).or_insert_with(|| {
                loop {
                    let candidate = format!("column_{serial}");
                    serial += 1;
                    if !guard.contains(&candidate)
                        && !used.contains(&candidate)
                        && !guard.approved.contains(&candidate)
                    {
                        break candidate;
                    }
                }
            });
            h.clone_from(name);
        }
        for value in t.rows.iter_mut().flatten() {
            if value.is_empty() {
                continue;
            }
            let body = value.trim_matches(SPACE);
            if body.is_empty() {
                let blank = blanks.entry(value.clone()).or_insert_with(|| {
                    let mut s = value.clone();
                    loop {
                        s.push(' ');
                        if guard.clear(&s) && used.insert(s.clone()) {
                            break s;
                        }
                    }
                });
                value.clone_from(blank);
            } else {
                let start = value.len() - value.trim_start_matches(SPACE).len();
                value.replace_range(start..start + body.len(), &mapping[body]);
            }
        }
    }
    guard.safe(&output).then_some(output)
}

#[derive(Serialize, Debug)]
pub struct Change {
    pub file: usize,
    pub row: isize,
    pub column: usize,
    pub old: String,
    pub new: String,
}

impl Change {
    pub fn cell<'a>(&self, data: &'a mut [Table]) -> &'a mut String {
        let table = &mut data[self.file];
        let row = if self.row < 0 {
            &mut table.header
        } else {
            &mut table.rows[self.row as usize]
        };
        &mut row[self.column]
    }

    pub fn apply(&self, data: &mut [Table]) {
        self.cell(data).clone_from(&self.new);
    }
}

fn alternatives(value: &str, fresh: &str) -> Vec<String> {
    let mut options = Vec::new();
    if value.trim() != value {
        options.push(value.trim().to_owned());
    }
    if value.contains('\0') {
        options.push(value.replace('\0', ""));
    }
    if value.starts_with('0') && digits(value) {
        options.push(numeric(value).to_owned());
    }
    if iso(value) {
        options.extend(["1999-01-01".to_owned(), "2099-01-01".to_owned()]);
    }
    if digits(value) {
        options.push("731".to_owned());
    }
    options.extend([fresh.to_owned(), String::new()]);
    options
}

pub fn controls<'a>(data: &'a [Table], guard: &'a Guard) -> impl Iterator<Item = Change> + 'a {
    let taken: HashSet<_> = cells(data).map(normalize).collect();
    let fresh = (18..)
        .map(|n| format!("demo-{n}"))
        .find(|v| !taken.contains(v) && !guard.contains(v))
        .unwrap();
    data.iter().enumerate().flat_map(move |(file, t)| {
        let mut seen = HashSet::new();
        let mut headers = Vec::new();
        if !t.header.contains(&fresh) {
            for (column, h) in t.header.iter().enumerate() {
                if !seen.insert(h) {
                    headers.push(Change {
                        file,
                        row: -1,
                        column,
                        old: h.clone(),
                        new: fresh.clone(),
                    });
                }
            }
        }
        let name = std::rc::Rc::<str>::from(fresh.as_str());
        let edits = [true, false].into_iter().flat_map(move |special| {
            let name = name.clone();
            t.rows.iter().enumerate().flat_map(move |(row, record)| {
                let name = name.clone();
                record.iter().enumerate().flat_map(move |(column, old)| {
                    let priority = old.trim() != old || old.contains('\0') || old.starts_with('0');
                    let options = if priority == special {
                        alternatives(old, &name)
                    } else {
                        vec![]
                    };
                    options.into_iter().filter_map(move |new| {
                        if new == *old || !guard.clear(&new) {
                            return None;
                        }
                        Some(Change {
                            file,
                            row: row as isize,
                            column,
                            old: old.clone(),
                            new,
                        })
                    })
                })
            })
        });
        headers.into_iter().chain(edits)
    })
}
