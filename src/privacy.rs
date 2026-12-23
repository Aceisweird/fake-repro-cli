use crate::{
    error::{Blocked, Result},
    local::Files,
    recipe::Recipe,
    table::Table,
};
use caseless::Caseless;
use regex::{Captures, Regex};
use std::{
    borrow::Borrow,
    collections::{BTreeSet, HashSet},
    ops::Range,
    sync::LazyLock,
};
use unicode_normalization::UnicodeNormalization;

static RISK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
    r"(?i)-----begin [\w ]*private key|(?:gh[pousr]_|github_pat_|sk-)[\w-]{12,}",
    r"|akia[a-z0-9]{16}|[\w.+-]+@[\w.-]+\.[a-z]{2,}",
    r#"|(?:password|api[_-]?key|secret|access[_-]?token)['"]?\s*[:=]\s*(?:['"][^'"\r\n]+|[\w./+-]{8,})"#,
    r#"|authorization['"]?\s*[:=]\s*['"]?bearer\s+\S+"#,
    r"|(?:[a-z]:[\\/]|/(?:home|users|root|private|var|tmp)/)"
)).unwrap()
});
static INVISIBLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{Cc}\p{Cf}\p{Zl}\p{Zp}&&[^\t\r\n]]").unwrap());
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w{2,}").unwrap());
static JOIN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"['"](?:[ \t]*\+[ \t]*|[ \t]+)['"]"#).unwrap());
static LITERAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"['"]([^'"\r\n]+)['"]"#).unwrap());
static ESCAPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"\\(?:x([0-9a-fA-F]{2})|u([0-9a-fA-F]{4})|U([0-9a-fA-F]{8})|([0-7]{1,3})|u\{([0-9a-fA-F]{1,6})\})").unwrap()
});
static ENCODING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*#.*?coding[:=]\s*([-\w.]+)").unwrap());
pub static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([+-]?)([0-9]+)(\.[0-9]+)?$").unwrap());

pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        s.nfkc().default_case_fold().collect()
    }
}

pub fn normalize(s: &str) -> String {
    if s.is_ascii() {
        s.trim().to_ascii_lowercase()
    } else {
        fold(s).trim().to_owned()
    }
}

pub fn formula(s: &str) -> bool {
    let value = normalize(s);
    value.starts_with(['=', '+', '-', '@']) && !NUMBER.is_match(&value)
}

fn unescape(s: &str) -> String {
    ESCAPE
        .replace_all(s, |c: &Captures<'_>| {
            for (index, radix) in [(1, 16), (2, 16), (3, 16), (4, 8), (5, 16)] {
                if let Some(part) = c.get(index)
                    && let Ok(n) = u32::from_str_radix(part.as_str(), radix)
                    && let Some(ch) = char::from_u32(n)
                {
                    return ch.to_string();
                }
            }
            c[0].to_owned()
        })
        .into_owned()
}

fn disclosure() -> Blocked {
    Blocked::stop(
        "disclosure",
        "A shareable field may contain private text.",
        "Check the script, arguments, descriptions and allowed headers for source values, paths or credentials.",
    )
}

// Only resolve an offset after a match. Parts are joined with one newline.
fn part_index<'a>(mut parts: impl Iterator<Item = &'a str>, pos: usize) -> usize {
    let mut end = 0;
    parts
        .position(|s| {
            end += fold(s).len() + 1;
            pos < end
        })
        .expect("matched text belongs to a part")
}

pub struct Guard {
    private: HashSet<String>,
    headings: HashSet<String>,
    public: HashSet<String>,
    whitespace: HashSet<String>,
    pub approved: BTreeSet<String>,
}

impl Guard {
    pub fn new(tables: &[Table], recipe: &Recipe) -> Result<Self> {
        let approved = recipe.keep.clone();
        if approved.iter().any(|h| formula(h)) {
            return Err(disclosure());
        }
        if approved
            .iter()
            .any(|h| !tables.iter().any(|t| t.header.contains(h)))
        {
            return Err(Blocked::input(
                "unknown_header",
                "An approved header is missing.",
                "Check keep_headers and the delimiter in the recipe.",
            ));
        }
        let mut private = HashSet::new();
        let mut whitespace = HashSet::new();
        for cell in tables
            .iter()
            .flat_map(|t| t.rows.iter().flatten())
            .filter(|v| !v.is_empty())
        {
            let key = normalize(cell);
            if key.is_empty() {
                whitespace.insert(cell.clone());
            } else {
                private.insert(key);
            }
        }
        let headings = tables
            .iter()
            .flat_map(|t| &t.header)
            .filter(|h| !approved.contains(*h))
            .map(|h| normalize(h))
            .filter(|v| !v.is_empty())
            .collect();
        let guard = Self {
            private,
            headings,
            public: recipe.public_words.iter().map(|s| normalize(s)).collect(),
            whitespace,
            approved,
        };
        guard.screen(recipe, tables)?;
        Ok(guard)
    }

    // A declaration affects disclosure checks only. Replacement still has to
    // avoid every original cell and unapproved heading, including public ones.
    fn restricted(&self, key: &str) -> bool {
        self.contains(key) && !self.public.contains(key)
    }

    fn matched(
        &self,
        part: &str,
        key: &str,
        tables: impl IntoIterator<Item = impl Borrow<Table>>,
    ) -> Blocked {
        for (file, table) in tables.into_iter().enumerate() {
            let table = table.borrow();
            let rows = std::iter::once(&table.header).chain(&table.rows);
            for (row, fields) in rows.enumerate() {
                if let Some(column) = fields
                    .iter()
                    .position(|s| (row != 0 || !self.approved.contains(s)) && normalize(s) == key)
                {
                    return Blocked::stop(
                        "disclosure",
                        format!(
                            "The {part} matches CSV {}, column {}, row {}.",
                            file + 1,
                            column + 1,
                            row + 1
                        ),
                        "Remove the match. Add the word to public_words only if it is truly public.",
                    );
                }
            }
        }
        disclosure()
    }

    // Index the small public text, never millions of input cells. A prefix
    // miss rules out a substring match. Every hit still needs an exact check.
    fn private_match<'a>(
        &self,
        values: impl Iterator<Item = &'a String>,
        text: &str,
        minimum: usize,
        fixed: &[Range<usize>],
    ) -> Option<(&'a str, usize)> {
        let prefixes = (values.size_hint().0 >= 1024 && text.len() <= 262_144)
            .then(|| text.as_bytes().windows(4).collect::<HashSet<_>>());
        values
            .map(String::as_str)
            .filter(|value| {
                value.len() >= minimum
                    && prefixes
                        .as_ref()
                        .is_none_or(|set| set.contains(&value.as_bytes()[..4]))
                    && value.chars().take(minimum).count() == minimum
            })
            .find_map(|value| {
                let mut start = 0;
                while let Some(relative) = text[start..].find(value) {
                    let pos = start + relative;
                    if self.public.contains(value) {
                        break;
                    }
                    if !fixed
                        .iter()
                        .any(|r| r.start <= pos && pos + value.len() <= r.end)
                    {
                        return Some((value, pos));
                    }
                    // Another occurrence may overlap a substitution or appear in a CSV.
                    start = pos + value.chars().next().unwrap().len_utf8();
                }
                None
            })
    }

    fn screen(&self, recipe: &Recipe, tables: &[Table]) -> Result<()> {
        let script = recipe.script.trim_start_matches('\u{feff}');
        if recipe.python()
            && script
                .lines()
                .take(2)
                .filter_map(|l| ENCODING.captures(l))
                .any(|c| {
                    !matches!(
                        c[1].to_ascii_lowercase().as_str(),
                        "utf-8" | "utf8" | "utf_8"
                    )
                })
        {
            return Err(Blocked::input(
                "script_encoding",
                "The check declares a different encoding.",
                "Use UTF-8.",
            ));
        }
        let mut parts = vec![
            ("failure", recipe.failure.as_str()),
            ("expected", &recipe.expected),
            ("actual", &recipe.actual),
            ("requires", &recipe.requires),
        ];
        parts.extend(self.approved.iter().map(|s| ("heading", s.as_str())));
        parts.extend(recipe.words().map(|word| ("argument", word)));
        parts.push(("script", script));
        parts.push(("argument", &recipe.runtime));
        parts.extend(
            recipe
                .public_words
                .iter()
                .map(|s| ("public_words entry", s.as_str())),
        );
        for &(part, value) in &parts {
            if INVISIBLE.is_match(value) {
                return Err(disclosure());
            }
            let key = normalize(value);
            if self.restricted(&key) {
                return Err(self.matched(part, &key, tables));
            }
        }
        // Invisible characters are forbidden in the actual source. Decoding
        // printable escapes (e.g. "\x00") is only for finding hidden matches.
        let decoded = unescape(script);
        let joined = JOIN.replace_all(&decoded, "");
        if joined != decoded {
            parts.push(("script", &joined));
        }
        if decoded != script {
            parts.push(("script", &decoded));
        }
        let text = normalize(&parts.iter().map(|&(_, s)| s).collect::<Vec<_>>().join("\n"));
        if RISK.is_match(&text) {
            return Err(disclosure());
        }
        let hit = WORD
            .find_iter(&text)
            .map(|w| (w.as_str(), w.start()))
            .chain(LITERAL.captures_iter(&text).map(|c| {
                let literal = c.get(1).unwrap();
                (literal.as_str().trim(), literal.start())
            }))
            .find(|(key, _)| self.restricted(key))
            .or_else(|| self.private_match(self.private.iter(), &text, 4, &[]))
            .or_else(|| {
                self.headings
                    .iter()
                    .map(String::as_str)
                    .filter(|v| {
                        v.chars().count() >= 2
                            && !v.chars().all(|c| c.is_alphanumeric() || c == '_')
                            && !self.public.contains(*v)
                    })
                    .find_map(|v| text.find(v).map(|pos| (v, pos)))
            });
        if let Some((key, pos)) = hit {
            let part = parts[part_index(parts.iter().map(|&(_, s)| s), pos)].0;
            return Err(self.matched(part, key, tables));
        }
        Ok(())
    }

    pub fn contains(&self, key: &str) -> bool {
        self.private.contains(key) || self.headings.contains(key)
    }

    pub fn clear(&self, value: &str) -> bool {
        !self.contains(&normalize(value)) && !self.whitespace.contains(value) && !formula(value)
    }

    pub fn safe(&self, tables: &[Table]) -> bool {
        tables.iter().all(|t| {
            t.header
                .iter()
                .all(|s| self.approved.contains(s) || self.clear(s))
                && t.rows.iter().flatten().all(|s| self.clear(s))
        })
    }

    pub fn check_output(
        &self,
        files: &Files,
        fixed: &[Range<usize>],
        inputs: &[Vec<u8>],
        delimiter: u8,
    ) -> Result<()> {
        // Put the README first so its fixed ranges have the same byte offsets.
        let parts = files
            .get("README.md")
            .into_iter()
            .chain(
                files
                    .iter()
                    .filter(|(name, _)| *name != "README.md")
                    .map(|(_, bytes)| bytes),
            )
            .map(|bytes| std::str::from_utf8(bytes).expect("UTF-8 bundle"))
            .collect::<Vec<_>>();
        let folded = fold(&parts.join("\n"));
        let originals = self.private.iter().chain(&self.headings);
        if let Some((key, pos)) = self.private_match(originals, &folded, 6, fixed) {
            // Reduction can remove the matching column or row. Reparse the
            // already validated originals one at a time, only on failure.
            let mut remaining = crate::table::MAX_CELLS;
            let tables = inputs.iter().map(|bytes| {
                Table::parse(bytes, delimiter, &mut remaining).expect("previously parsed CSV")
            });
            let file = part_index(parts.into_iter(), pos);
            let part = format!("output file {}", file + 1);
            return Err(self.matched(&part, key, tables));
        }
        Ok(())
    }
}
