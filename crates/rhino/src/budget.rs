// SPDX-License-Identifier: MIT OR Apache-2.0
//! What one file may cost: blocks can use the same geometry many times over.

use crate::chunk::Result;

/// Most topology and geometry records of one object.
const MAX_RECORDS: usize = 2_000_000;
/// Most records and control points over the whole file, instances included.
const MAX_TOTAL_RECORDS: usize = 20_000_000;
const MAX_POINTS: usize = 100_000_000;

#[derive(Debug, Default)]
pub(crate) struct Budget {
    records: usize,
    total: usize,
    points: usize,
}

impl Budget {
    /// Starts the count of one object.
    pub fn object(&mut self) {
        self.records = 0;
    }

    pub fn records(&mut self, n: usize) -> Result<()> {
        self.records = self.records.saturating_add(n);
        self.total = self.total.saturating_add(n);
        if self.records > MAX_RECORDS {
            return Err("an object with too many parts".to_owned());
        }
        if self.total > MAX_TOTAL_RECORDS { Err("the file holds too many parts".to_owned()) } else { Ok(()) }
    }

    pub fn points(&mut self, n: usize) -> Result<()> {
        self.points = self.points.saturating_add(n);
        if self.points > MAX_POINTS { Err("the file's curves and surfaces have too many points".to_owned()) } else { Ok(()) }
    }

    pub fn spent(&self) -> bool {
        self.total > MAX_TOTAL_RECORDS || self.points > MAX_POINTS
    }
}
