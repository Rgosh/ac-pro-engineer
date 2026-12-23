//! iRacing's header and the table that says where each variable is.

use crate::games::page::{f32_at, f64_at, i32_at, text_at, u8_at};
use std::borrow::Cow;
use std::collections::HashMap;

/// `irsdk_header`.
pub mod header {
    pub const STATUS: usize = 4;
    pub const CONNECTED: i32 = 1;
    /// Goes up when the session text is written again.
    pub const SESSION_UPDATE: usize = 12;
    pub const SESSION_LENGTH: usize = 16;
    pub const SESSION_OFFSET: usize = 20;
    pub const NUM_VARS: usize = 24;
    pub const VARS_OFFSET: usize = 28;
    pub const NUM_ROWS: usize = 32;
    pub const ROW_LENGTH: usize = 36;
    /// `irsdk_varBuf`, sixteen bytes each: a tick count, then an offset.
    pub const ROWS: usize = 48;
    pub const ROW_SIZE: usize = 16;
    pub const MAX_ROWS: usize = 4;
}

/// `irsdk_varHeader`, 144 bytes.
pub mod var {
    pub const SIZE: usize = 144;
    pub const KIND: usize = 0;
    pub const OFFSET: usize = 4;
    pub const COUNT: usize = 8;
    pub const NAME: usize = 16;
    pub const NAME_LENGTH: usize = 32;
}

/// More than any build has had. A torn header must not size an allocation.
pub const MOST_VARS: usize = 4096;

#[derive(Debug, Clone, Copy)]
struct Var {
    kind: i32,
    offset: usize,
    count: usize,
}

/// Every variable the sim publishes, by name.
#[derive(Debug, Default)]
pub struct Table {
    vars: HashMap<String, Var>,
}

impl Table {
    pub fn read(page: &[u8]) -> Self {
        let count = size_at(page, header::NUM_VARS).min(MOST_VARS);
        let start = size_at(page, header::VARS_OFFSET);
        let end = start.saturating_add(count * var::SIZE).min(page.len());
        Self::from_entries(page.get(start..end).unwrap_or_default())
    }

    /// The table out of its entries alone, laid one after another: what a
    /// page and a recording on disk have in common.
    pub fn from_entries(entries: &[u8]) -> Self {
        let vars = entries
            .chunks_exact(var::SIZE)
            .take(MOST_VARS)
            .map(|entry| {
                (
                    text_at(entry, var::NAME, var::NAME_LENGTH),
                    Var {
                        kind: i32_at(entry, var::KIND),
                        offset: size_at(entry, var::OFFSET),
                        count: size_at(entry, var::COUNT),
                    },
                )
            })
            .collect();
        Self { vars }
    }

    /// The newest row, copied while its tick held still.
    ///
    /// The sim writes the rows in turn, so the newest is safe until it comes
    /// round again. One it has started on already is taken from the top.
    pub fn latest(&self, page: &[u8]) -> Option<Row<'_>> {
        let length = size_at(page, header::ROW_LENGTH);
        let rows = size_at(page, header::NUM_ROWS).min(header::MAX_ROWS);
        let mut copy = None;
        for _ in 0..4 {
            let at = (0..rows)
                .map(|n| header::ROWS + n * header::ROW_SIZE)
                .max_by_key(|&at| i32_at(page, at))?;
            let tick = i32_at(page, at);
            let start = size_at(page, at + 4);
            copy = Some(page.get(start..start.checked_add(length)?)?.to_vec());
            if i32_at(page, at) == tick {
                break;
            }
        }
        copy.map(|bytes| Row {
            table: self,
            bytes: Cow::Owned(bytes),
        })
    }

    /// One row out of a recording, where nothing is being written to it.
    pub fn row<'a>(&'a self, bytes: &'a [u8]) -> Row<'a> {
        Row {
            table: self,
            bytes: Cow::Borrowed(bytes),
        }
    }
}

/// A count or an offset; a negative one is a page half written.
fn size_at(page: &[u8], at: usize) -> usize {
    usize::try_from(i32_at(page, at)).unwrap_or_default()
}

/// One tick's values.
pub struct Row<'a> {
    table: &'a Table,
    bytes: Cow<'a, [u8]>,
}

impl Row<'_> {
    /// The value, or `None` where this car or this build has no such variable.
    pub fn get(&self, name: &str) -> Option<f64> {
        let var = self.table.vars.get(name).filter(|var| var.count > 0)?;
        let at = var.offset;
        let size = match var.kind {
            0 | 1 => 1,
            2..=4 => 4,
            5 => 8,
            _ => return None,
        };
        // A table that points past its own row: nothing was measured there,
        // and the reads below would call it zero.
        self.bytes.get(at..at.checked_add(size)?)?;
        Some(match var.kind {
            0 | 1 => u8_at(&self.bytes, at) as f64,
            2 | 3 => i32_at(&self.bytes, at) as f64,
            4 => f32_at(&self.bytes, at) as f64,
            5 => f64_at(&self.bytes, at),
            _ => return None,
        })
    }

    pub fn float(&self, name: &str) -> f32 {
        self.get(name).unwrap_or_default() as f32
    }

    pub fn int(&self, name: &str) -> i32 {
        self.get(name).unwrap_or_default() as i32
    }

    pub fn is(&self, name: &str) -> bool {
        self.get(name).is_some_and(|value| value != 0.0)
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }
}
