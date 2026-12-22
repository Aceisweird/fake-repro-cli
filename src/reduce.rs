use crate::{
    error::Result,
    privacy::normalize,
    runner::{Runner, Verdict},
    table::Table,
};
use std::collections::HashMap;

fn collision(table: &Table) -> Option<(usize, usize, usize)> {
    for col in 0..table.header.len() {
        let mut seen = HashMap::new();
        for (i, row) in table.rows.iter().enumerate() {
            let key = normalize(&row[col]);
            if key.is_empty() {
                continue;
            }
            let first = *seen.entry(key).or_insert(i);
            if table.rows[first][col] != row[col] {
                return Some((first, i, col));
            }
        }
    }
    None
}

pub(crate) fn ddmin(
    size: usize,
    keep_one: bool,
    mut test: impl FnMut(&[usize]) -> Result<bool>,
) -> Result<Vec<usize>> {
    if size > 0 && !keep_one && test(&[])? {
        return Ok(Vec::new());
    }
    let mut live: Vec<_> = (0..size).collect();
    let mut parts = 2;
    'shrink: while live.len() >= 2 {
        let n = live.len();
        let chunks = (0..parts).map(|i| i * n / parts..(i + 1) * n / parts);
        for chunk in chunks.clone() {
            let mut kept = Vec::with_capacity(n - chunk.len());
            kept.extend_from_slice(&live[..chunk.start]);
            kept.extend_from_slice(&live[chunk.end..]);
            if test(&kept)? {
                live = kept;
                parts = (parts - 1).max(2);
                continue 'shrink;
            }
        }
        if parts > 2 {
            for chunk in chunks {
                if test(&live[chunk.clone()])? {
                    live = live[chunk].to_vec();
                    parts = 2;
                    continue 'shrink;
                }
            }
        }
        if parts == n {
            break;
        }
        parts = (parts * 2).min(n);
    }
    Ok(live)
}

pub fn minimize(
    tables: &mut [Table],
    serialized: &mut [Vec<u8>],
    runner: &mut Runner,
) -> Result<()> {
    runner.stage = "Reduce rows and columns";
    for (i, table) in tables.iter_mut().enumerate() {
        if table.rows.len() > 16
            && let Some((first, second, col)) = collision(table)
        {
            let pair = table.select(&[first, second], false);
            let small = (pair.header.len() > 1).then(|| pair.select(&[col], true));
            for proposal in small.into_iter().chain([pair]) {
                serialized[i] = proposal.encode();
                if runner.test(serialized, Verdict::Fail)? == Verdict::Fail {
                    *table = proposal;
                    break;
                }
            }
            serialized[i] = table.encode();
        }
    }
    loop {
        let mut changed = false;
        for columns in [false, true] {
            for (i, table) in tables.iter_mut().enumerate() {
                let count = if columns {
                    table.header.len()
                } else {
                    table.rows.len()
                };
                let kept = ddmin(count, columns, |indices| {
                    serialized[i] = if columns {
                        table.project(None, Some(indices))
                    } else {
                        table.project(Some(indices), None)
                    };
                    Ok(runner.test(serialized, Verdict::Fail)? == Verdict::Fail)
                })?;
                if kept.len() < count {
                    *table = table.select(&kept, columns);
                    changed = true;
                }
                serialized[i] = table.encode();
            }
        }
        if !changed {
            return Ok(());
        }
    }
}
