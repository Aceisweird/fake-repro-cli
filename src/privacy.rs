use crate::{
    error::{Blocked, Result},
    local::Files,
    recipe::Recipe,
    table::Table,
};
use caseless::Caseless;
use regex::{Captures, Regex};
use std::{
    collections::{BTreeSet, HashSet},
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

pub fn normalize(s: &str) -> String {
    if s.is_ascii() {
        s.trim().to_ascii_lowercase()
    } else {
        s.nfkc()
            .default_case_fold()
            .collect::<String>()
            .trim()
            .to_owned()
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

pub struct Guard {
    private: HashSet<String>,
    headings: HashSet<String>,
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
            whitespace,
            approved,
        };
        guard.screen(recipe)?;
        Ok(guard)
    }

    // Index the small public text, never millions of input cells. A prefix
    // miss rules out a substring match. Every hit still needs an exact check.
    fn contains_private_text(&self, text: &str, minimum: usize) -> bool {
        let prefixes = (self.private.len() >= 1024 && text.len() <= 262_144)
            .then(|| text.as_bytes().windows(4).collect::<HashSet<_>>());
        self.private.iter().any(|value| {
            value.len() >= minimum
                && prefixes
                    .as_ref()
                    .is_none_or(|set| set.contains(&value.as_bytes()[..4]))
                && value.chars().take(minimum).count() == minimum
                && text.contains(value)
        })
    }

    fn screen(&self, recipe: &Recipe) -> Result<()> {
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
            recipe.failure.as_str(),
            &recipe.expected,
            &recipe.actual,
            &recipe.requires,
        ];
        parts.extend(self.approved.iter().map(String::as_str));
        parts.extend(recipe.words());
        let decoded = unescape(script);
        parts.push(script);
        if parts
            .iter()
            .any(|s| INVISIBLE.is_match(s) || self.contains(&normalize(s)))
        {
            return Err(disclosure());
        }
        let joined = JOIN.replace_all(&decoded, "");
        if joined != decoded {
            parts.push(&joined);
        }
        if decoded != script {
            parts.push(&decoded);
        }
        let text = normalize(&parts.join("\n"));
        if RISK.is_match(&text)
            || WORD.find_iter(&text).any(|w| self.contains(w.as_str()))
            || LITERAL
                .captures_iter(&text)
                .any(|c| self.contains(c[1].trim()))
            || self.contains_private_text(&text, 4)
            || self.headings.iter().any(|v| {
                v.chars().count() >= 2
                    && !v.chars().all(|c| c.is_alphanumeric() || c == '_')
                    && text.contains(v)
            })
        {
            return Err(disclosure());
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
                .chain(t.rows.iter().flatten())
                .all(|s| self.clear(s))
        })
    }

    pub fn check_output(&self, files: &Files) -> Result<()> {
        let text = files
            .values()
            .map(|b| String::from_utf8_lossy(b))
            .collect::<Vec<_>>()
            .join("\n");
        let folded = normalize(&text);
        if self.contains_private_text(&folded, 6) {
            return Err(disclosure());
        }
        Ok(())
    }
}
