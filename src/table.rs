use crate::error::{Blocked, Result};
use std::fmt::Write;

pub const MAX_BYTES: usize = 128 * 1024 * 1024;
pub const MAX_CELLS: usize = 5_000_000;
const FIELD_LIMIT: usize = 128 * 1024;
pub type Row = Vec<String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub header: Row,
    pub rows: Vec<Row>,
    delimiter: u8,
    newline: &'static str,
    bom: bool,
    final_newline: bool,
}

fn malformed(index: usize) -> Blocked {
    Blocked::input(
        "csv",
        format!("Invalid CSV in record {index}."),
        "Check quoting and field lengths. Use a consistent delimiter.",
    )
}

impl Table {
    pub fn parse(bytes: &[u8], delimiter: u8, remaining: &mut usize) -> Result<Self> {
        let text = std::str::from_utf8(bytes).map_err(|_| {
            Blocked::input(
                "encoding",
                "The input is not UTF-8.",
                "Save a UTF-8 copy first.",
            )
        })?;
        let bom = text.starts_with('\u{feff}');
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let bytes = text.as_bytes();
        if matches!(bytes.first(), None | Some(b'\r' | b'\n')) {
            return Err(Blocked::input(
                "header",
                "A header row is missing.",
                "Use a CSV with column names.",
            ));
        }
        let mut t = Self {
            header: vec![],
            rows: vec![],
            delimiter,
            newline: "\n",
            bom,
            final_newline: text.ends_with(['\r', '\n']),
        };
        let mut pos = 0;
        let mut record = 1;
        while pos < bytes.len() {
            let mut row = Vec::with_capacity(t.header.len().min(128));
            let blank = matches!(bytes[pos], b'\r' | b'\n');
            loop {
                *remaining = remaining.checked_sub(1).ok_or_else(|| {
                    Blocked::input(
                        "cells",
                        "The input contains too many fields.",
                        "Use at most 5 million cells in total.",
                    )
                })?;
                let field = if bytes.get(pos) == Some(&b'"') {
                    pos += 1;
                    let mut field = String::new();
                    loop {
                        let end = text[pos..].find('"').ok_or_else(|| malformed(record))? + pos;
                        if field.len() + (end - pos) > FIELD_LIMIT {
                            return Err(malformed(record));
                        }
                        field.push_str(&text[pos..end]);
                        pos = end + 1;
                        if bytes.get(pos) != Some(&b'"') {
                            break;
                        }
                        field.push('"');
                        pos += 1;
                    }
                    field
                } else {
                    let start = pos;
                    while pos < bytes.len()
                        && bytes[pos] != delimiter
                        && !matches!(bytes[pos], b'\r' | b'\n')
                    {
                        if bytes[pos] == b'"' || pos - start == FIELD_LIMIT {
                            return Err(malformed(record));
                        }
                        pos += 1;
                    }
                    text[start..pos].to_owned()
                };
                row.push(field);
                if bytes.get(pos) != Some(&delimiter) {
                    break;
                }
                pos += 1;
            }
            let end = match bytes.get(pos) {
                Some(b'\r') if bytes.get(pos + 1) == Some(&b'\n') => "\r\n",
                Some(b'\r') => "\r",
                Some(b'\n') => "\n",
                None => "",
                _ => return Err(malformed(record)),
            };
            pos += end.len();
            if record == 1 {
                t.header = row;
                if !end.is_empty() {
                    t.newline = end;
                }
            } else if blank || row.len() != t.header.len() {
                return Err(Blocked::input(
                    "row_width",
                    format!("Record {record} has a different number of fields."),
                    "Check the delimiter, empty lines and quoting.",
                ));
            } else {
                t.rows.push(row);
            }
            record += 1;
        }
        Ok(t)
    }

    pub fn encode(&self) -> Vec<u8> {
        self.project(None, None)
    }

    pub fn project(&self, rows: Option<&[usize]>, columns: Option<&[usize]>) -> Vec<u8> {
        let count = rows.map_or(self.rows.len(), <[usize]>::len);
        let width = columns.map_or(self.header.len(), <[usize]>::len);
        let mut data = Vec::new();
        if self.bom {
            data.extend_from_slice(b"\xef\xbb\xbf");
        }
        for i in 0..=count {
            let row = if i == 0 {
                &self.header
            } else {
                &self.rows[rows.map_or(i - 1, |kept| kept[i - 1])]
            };
            for j in 0..width {
                let value = &row[columns.map_or(j, |kept| kept[j])];
                if j != 0 {
                    data.push(self.delimiter);
                }
                let quote = (width == 1 && value.is_empty())
                    || (i == 0 && j == 0 && value.starts_with('\u{feff}'))
                    || value
                        .bytes()
                        .any(|b| b == self.delimiter || matches!(b, b'\r' | b'\n' | b'"'));
                if quote {
                    data.push(b'"');
                    for b in value.bytes() {
                        if b == b'"' {
                            data.push(b'"');
                        }
                        data.push(b);
                    }
                    data.push(b'"');
                } else {
                    data.extend_from_slice(value.as_bytes());
                }
            }
            if i < count || self.final_newline {
                data.extend_from_slice(self.newline.as_bytes());
            }
        }
        data
    }

    pub fn select(&self, indices: &[usize], columns: bool) -> Self {
        let subset = |row: &Row| indices.iter().map(|&i| row[i].clone()).collect();
        let (header, rows) = if columns {
            (subset(&self.header), self.rows.iter().map(subset).collect())
        } else {
            (
                self.header.clone(),
                indices.iter().map(|&i| self.rows[i].clone()).collect(),
            )
        };
        Self {
            header,
            rows,
            ..*self
        }
    }
}

pub fn shape(data: &[Table]) -> (usize, usize) {
    data.iter()
        .fold((0, 0), |(r, c), t| (r + t.rows.len(), c + t.header.len()))
}

pub fn example(count: usize) -> Vec<u8> {
    let mut text = String::from("customer_id,email,signed_up,note\r\n");
    for i in 0..count {
        if i == count / 5 {
            text.push_str("member-unique");
        } else if i == count - 1 - count / 5 {
            text.push_str("member-unique ");
        } else {
            write!(text, "member-{i:07}").unwrap();
        }
        write!(
            text,
            ",contact{i}@example.invalid,2024-04-{:02},",
            i % 28 + 1
        )
        .unwrap();
        if i % 11 == 0 {
            text.push_str("\"Two lines,\n\"\"quoted\"\"\"");
        }
        text.push_str("\r\n");
    }
    text.into_bytes()
}
