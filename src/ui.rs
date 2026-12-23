use crate::{
    engine::Review,
    error::{Blocked, Result},
};
use serde_json::json;
use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

pub fn print(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

pub fn error(error: &Blocked, machine: bool) {
    if machine {
        let _ = print(&format!(
            "{}\n",
            json!({
                "status":"blocked","code":error.code,"message":error.message,"hint":error.hint
            })
        ));
    } else {
        let _ = writeln!(
            io::stderr(),
            "  Stopped  [{}]  {}\n  {}",
            error.code,
            error.message,
            error.hint
        );
    }
}

pub fn json_review(review: &Review, exported: bool) -> String {
    let files: BTreeMap<_, _> = review
        .files
        .iter()
        .map(|(n, b)| (n, std::str::from_utf8(b).expect("UTF-8 bundle")))
        .collect();
    format!(
        "{}\n",
        json!({
            "status": if exported {"exported"} else {"review"},
            "review_id":review.id, "tests":review.calls,
            "before":{"rows":review.before.0,"columns":review.before.1},
            "after":{"rows":review.after.0,"columns":review.after.1},
            "failure":review.marker,"control":"PASS","kept_headers":review.headers,
            "public_words":review.public_words,
            "edit":review.change, "files":files
        })
    )
}

fn visible(text: &str) -> String {
    let body = text.trim_end_matches(' ');
    let mut out = String::new();
    for ch in body.chars() {
        match ch {
            '\\' => out.push_str(r"\\"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            ' '..='~' => out.push(ch),
            c => {
                write!(out, "\\u{{{:04x}}}", c as u32).unwrap();
            }
        }
    }
    out.push_str(&r"\u0020".repeat(text.len() - body.len()));
    out
}

fn size((r, c): (usize, usize)) -> String {
    let mut digits = r.to_string();
    let width = digits.len();
    for offset in (3..width).step_by(3) {
        digits.insert(width - offset, ',');
    }
    format!(
        "{digits} row{} x {c} column{}",
        if r == 1 { "" } else { "s" },
        if c == 1 { "" } else { "s" }
    )
}

pub struct Terminal {
    progress: bool,
    color: bool,
    last: Option<Instant>,
    stage: String,
}

impl Terminal {
    pub fn new(plain: bool, json: bool) -> Self {
        let progress = !plain
            && !json
            && io::stderr().is_terminal()
            && env::var("TERM").as_deref() != Ok("dumb");
        let color = progress && io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none();
        Self {
            progress,
            color,
            last: None,
            stage: String::new(),
        }
    }
    fn accent(&self, text: &str) -> String {
        if self.color {
            format!("\x1b[1;36m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }
    pub fn progress(&mut self, stage: &str, tests: u32) {
        if self.progress
            && (self.stage != stage
                || self
                    .last
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(200)))
        {
            self.last = Some(Instant::now());
            self.stage = stage.to_owned();
            let _ = write!(
                io::stderr(),
                "\r\x1b[2K  {}  /  {tests} tests",
                self.accent(stage)
            );
        }
    }
    pub fn finish(&self) {
        if self.last.is_some() {
            let _ = write!(io::stderr(), "\r\x1b[2K");
        }
    }
    pub fn review(&self, result: &Review) -> Result<()> {
        let mut view = format!(
            "\n  {}  {}   /   Review before sharing\n\n",
            self.accent("Fake Repro"),
            env!("CARGO_PKG_VERSION")
        );
        writeln!(
            view,
            "  {}  ->  {}    {} tests",
            size(result.before),
            self.accent(&size(result.after)),
            result.calls
        )
        .unwrap();
        writeln!(
            view,
            "  Reproduced   {}    Control   {}",
            self.accent(&result.marker),
            self.accent("PASS")
        )
        .unwrap();
        for (label, values) in [
            ("Original headers kept", &result.headers),
            ("Public words", &result.public_words),
        ] {
            let list = values
                .iter()
                .map(|s| format!("\"{}\"", visible(s).replace('"', "\\\"")))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                view,
                "  {label}   {}",
                if list.is_empty() { "none" } else { &list }
            )
            .unwrap();
        }
        let edit = &result.change;
        writeln!(
            view,
            "  Control edit   {} -> {}",
            json!(edit.old).to_string().replace(' ', r"\u0020"),
            json!(edit.new).to_string().replace(' ', r"\u0020")
        )
        .unwrap();
        if edit.old.ends_with(' ') && !edit.new.ends_with(' ') {
            writeln!(
                view,
                "  The failing value ends with a space. The control does not."
            )
            .unwrap();
        }
        writeln!(
            view,
            "\n  {} files    Escaped view  /  end spaces appear as \\u0020",
            result.files.len()
        )
        .unwrap();
        for (name, bytes) in &result.files {
            let text = std::str::from_utf8(bytes).expect("UTF-8 bundle");
            let end = if text.ends_with("\r\n") {
                "CRLF"
            } else if text.ends_with('\n') {
                "LF"
            } else if text.ends_with('\r') {
                "CR"
            } else {
                "no final LF"
            };
            writeln!(
                view,
                "\n  {}    {} bytes    {end}",
                self.accent(name),
                bytes.len()
            )
            .unwrap();
            for line in text.split_terminator('\n') {
                let (body, ending) = line.strip_suffix('\r').map_or((line, ""), |s| (s, r"\r"));
                writeln!(view, "  | {}{ending}", visible(body)).unwrap();
            }
        }
        writeln!(view, "\n  {}  {}", self.accent("Review ID"), result.id).unwrap();
        view.push_str("  Check the test, data and descriptions before sharing.\n  Reproduction alone cannot establish privacy or a common root cause.\n\n");
        print(&view)?;
        Ok(())
    }
}
