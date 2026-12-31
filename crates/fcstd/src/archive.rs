// SPDX-License-Identifier: MIT OR Apache-2.0
//! The zip around a document, unpacked with limits.

use crate::ReadError;
use std::io::{Cursor, Read};
use zip::ZipArchive;
use zip::result::ZipError;

const MAX_INPUT: u64 = 512 << 20;
const MAX_ENTRY: u64 = 512 << 20;
const MAX_TOTAL: u64 = 1 << 30;

pub(crate) struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    unpacked: u64,
}

impl<'a> Archive<'a> {
    pub(crate) fn open(bytes: &'a [u8]) -> Result<Archive<'a>, ReadError> {
        if bytes.len() as u64 > MAX_INPUT {
            return Err(ReadError::TooLarge);
        }
        if !bytes.starts_with(b"PK") {
            return Err(ReadError::NotFcstd);
        }
        let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| ReadError::Damaged(e.to_string()))?;
        Ok(Archive { zip, unpacked: 0 })
    }

    /// The entry called `name`, or `None` when there is none.
    pub(crate) fn entry(&mut self, name: &str) -> Result<Option<Vec<u8>>, ReadError> {
        let file = match self.zip.by_name(name) {
            Ok(f) => f,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(ReadError::Damaged(e.to_string())),
        };
        let limit = MAX_ENTRY.min(MAX_TOTAL - self.unpacked);
        let mut out = Vec::new();
        file.take(limit + 1).read_to_end(&mut out).map_err(|e| ReadError::Damaged(format!("{name}: {e}")))?;
        if out.len() as u64 > limit {
            return Err(ReadError::TooLarge);
        }
        self.unpacked += out.len() as u64;
        Ok(Some(out))
    }

    /// The first bytes of an entry.
    pub(crate) fn start_of(&mut self, name: &str, length: u64) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        self.zip.by_name(name).ok()?.take(length).read_to_end(&mut out).ok()?;
        Some(out)
    }
}
