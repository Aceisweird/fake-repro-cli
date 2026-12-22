use std::io;

pub type Result<T> = std::result::Result<T, Blocked>;

#[derive(Debug)]
pub struct Blocked {
    pub code: &'static str,
    pub message: String,
    pub hint: &'static str,
    pub status: u8,
}

impl Blocked {
    pub fn stop(code: &'static str, message: impl Into<String>, hint: &'static str) -> Self {
        Self {
            code,
            message: message.into(),
            hint,
            status: 3,
        }
    }

    pub fn input(code: &'static str, message: impl Into<String>, hint: &'static str) -> Self {
        Self {
            status: 2,
            ..Self::stop(code, message, hint)
        }
    }

    pub fn export(code: &'static str, message: impl Into<String>, hint: &'static str) -> Self {
        Self {
            status: 4,
            ..Self::stop(code, message, hint)
        }
    }

    pub fn interrupted() -> Self {
        Self {
            status: 130,
            ..Self::stop("interrupted", "Interrupted.", "Run again when ready.")
        }
    }
}

// OS errors may contain paths or text from the original input.
impl From<io::Error> for Blocked {
    fn from(_: io::Error) -> Self {
        Self::stop(
            "io",
            "Local file or process error.",
            "Check permissions, temporary storage and the interpreter.",
        )
    }
}
