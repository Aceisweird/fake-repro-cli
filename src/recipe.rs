use crate::error::{Blocked, Result};
use crate::local::{self, safe_name, token};
use serde::Deserialize;
use std::{collections::BTreeSet, path::Path};

pub const SAMPLE: &str = include_str!("../starter/repro.toml");
pub const CHECK: &str = include_str!("../starter/check.py");
const LIMIT: usize = 64 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    command: Vec<String>,
    failure: String,
    expected: String,
    actual: String,
    #[serde(default)]
    keep_headers: Vec<String>,
    #[serde(default)]
    public_words: Vec<String>,
    delimiter: Option<char>,
    requires: Option<String>,
}

enum Argument {
    Csv(usize),
    Word(String),
}

pub struct Recipe {
    pub runtime: String,
    pub script_name: String,
    pub script: String,
    args: Vec<Argument>,
    pub count: usize,
    pub failure: String,
    pub expected: String,
    pub actual: String,
    pub requires: String,
    pub keep: BTreeSet<String>,
    pub public_words: BTreeSet<String>,
    pub delimiter: u8,
}

pub fn filenames(label: &str, count: usize) -> Vec<String> {
    (1..=count)
        .map(|i| {
            if i == 1 {
                format!("{label}.csv")
            } else {
                format!("{label}{i}.csv")
            }
        })
        .collect()
}

fn bad_command() -> Blocked {
    Blocked::input(
        "command",
        "Check the test command.",
        "Use a supported interpreter, one local script and each slot once, starting with {csv}, {csv2}.",
    )
}

fn label(value: &str) -> Result<String> {
    if value.trim().is_empty() || value.chars().count() > 300 || value.chars().any(char::is_control)
    {
        return Err(Blocked::input(
            "recipe_field",
            "Invalid recipe text.",
            "Use a nonempty line of up to 300 printable characters.",
        ));
    }
    Ok(value.trim().to_owned())
}

impl Recipe {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let bytes = match path {
            Some(p) => local::read(p, "recipe", LIMIT)?,
            None => SAMPLE.as_bytes().to_vec(),
        };
        let settings: Settings = toml::from_slice(
            bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes),
        )
        .map_err(|_| {
            Blocked::input(
                "recipe",
                "Invalid recipe or unknown field.",
                "Compare it with a fresh 'fake-repro init' recipe. Use UTF-8 TOML.",
            )
        })?;
        let [runtime, script, args @ ..] = settings.command.as_slice() else {
            return Err(bad_command());
        };
        let ext = match runtime.as_str() {
            "python" | "python3" => ".py",
            "node" => ".js",
            "ruby" => ".rb",
            "perl" => ".pl",
            _ => return Err(bad_command()),
        };
        if !safe_name(script) || !script.ends_with(ext) {
            return Err(bad_command());
        }
        let mut slots = BTreeSet::new();
        let mut parsed = Vec::new();
        for arg in args {
            if token(arg) {
                parsed.push(Argument::Word(arg.clone()));
                continue;
            }
            let slot = if arg == "{csv}" {
                1
            } else {
                let n = arg
                    .strip_prefix("{csv")
                    .and_then(|a| a.strip_suffix('}'))
                    .and_then(|a| a.parse::<usize>().ok())
                    .ok_or_else(bad_command)?;
                if !(2..=64).contains(&n) || *arg != format!("{{csv{n}}}") {
                    return Err(bad_command());
                }
                n
            };
            if !slots.insert(slot) {
                return Err(bad_command());
            }
            parsed.push(Argument::Csv(slot - 1));
        }
        if slots.last().copied() != Some(slots.len()) {
            return Err(bad_command());
        }
        let failure = label(&settings.failure)?;
        if !token(&failure) {
            return Err(Blocked::input(
                "failure",
                "Invalid failure ID.",
                "Use a short ID like customer-merge.",
            ));
        }
        let expected = label(&settings.expected)?;
        let actual = label(&settings.actual)?;
        if expected == actual {
            return Err(Blocked::input(
                "behavior",
                "Expected and observed behavior are identical.",
                "Describe the specific difference.",
            ));
        }
        if settings.keep_headers.iter().any(|h| {
            h.trim().is_empty() || h.chars().count() > 128 || h.chars().any(char::is_control)
        }) {
            return Err(Blocked::input(
                "keep_headers",
                "Check 'keep_headers'.",
                "List only shareable column names.",
            ));
        }
        if settings
            .public_words
            .iter()
            .any(|word| word.trim().is_empty() || word.chars().any(char::is_control))
        {
            return Err(Blocked::input(
                "public_words",
                "Invalid public word.",
                "List only nonempty, printable words that are safe to share.",
            ));
        }
        let delimiter = settings.delimiter.unwrap_or(',');
        if !matches!(delimiter, ',' | ';' | '|' | '\t') {
            return Err(Blocked::input(
                "delimiter",
                "Unsupported delimiter.",
                "Use comma, semicolon, pipe or tab.",
            ));
        }
        let source = match path {
            Some(p) => local::read(&p.with_file_name(script), "test script", LIMIT)?,
            None => CHECK.as_bytes().to_vec(),
        };
        let script = String::from_utf8(source).map_err(|_| {
            Blocked::input(
                "script_encoding",
                "The check is not UTF-8.",
                "Save a UTF-8 copy.",
            )
        })?;
        Ok(Self {
            runtime: runtime.clone(),
            script_name: format!("check{ext}"),
            script,
            args: parsed,
            count: slots.len(),
            failure,
            expected,
            actual,
            requires: settings
                .requires
                .as_deref()
                .map(label)
                .transpose()?
                .unwrap_or_default(),
            keep: settings.keep_headers.into_iter().collect(),
            public_words: settings.public_words.into_iter().collect(),
            delimiter: delimiter as u8,
        })
    }

    pub fn marker(&self) -> String {
        format!("FAIL {}", self.failure)
    }
    pub fn python(&self) -> bool {
        self.script_name.ends_with(".py")
    }
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.args.iter().filter_map(|a| match a {
            Argument::Word(w) => Some(w.as_str()),
            _ => None,
        })
    }
    pub fn arguments(&self, names: &[String]) -> Vec<String> {
        let mut args = Vec::new();
        if self.python() {
            args.extend(["-I".to_owned(), "-B".to_owned()]);
        }
        args.push(self.script_name.clone());
        args.extend(self.args.iter().map(|arg| match arg {
            Argument::Word(word) => word.clone(),
            Argument::Csv(index) => names[*index].clone(),
        }));
        args
    }

    pub fn replay_command(&self, names: &[String], mark: &str) -> String {
        let program = if self.runtime == "py" {
            "py -3"
        } else {
            &self.runtime
        };
        let mut args = self.arguments(names);
        // Only the trailing arguments correspond to slots and recipe words.
        for (arg, source) in args.iter_mut().rev().zip(self.args.iter().rev()) {
            if matches!(source, Argument::Word(_)) {
                *arg = format!("{mark}{arg}{mark}");
            }
        }
        format!("{mark}{program}{mark} {}", args.join(" "))
    }
}
