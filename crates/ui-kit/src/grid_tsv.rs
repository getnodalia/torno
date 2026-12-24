//! A table as text, the way spreadsheets copy and paste it: a tab after each cell and a line for
//! each row. A cell that has any of those inside goes between quotes, and its own quotes are
//! doubled.
use std::borrow::Cow;

/// The most cells that are read: someone may paste a whole sheet by mistake.
pub const MAX_PASTE_CELLS: usize = 100_000;

pub fn write_tsv(rows: &[Vec<String>]) -> String {
    let line = |row: &Vec<String>| row.iter().map(|cell| written(cell)).collect::<Vec<_>>().join("\t");
    rows.iter().map(line).collect::<Vec<_>>().join("\r\n")
}

fn written(cell: &str) -> Cow<'_, str> {
    if cell.contains(['\t', '\r', '\n', '"']) { format!("\"{}\"", cell.replace('"', "\"\"")).into() } else { cell.into() }
}

/// The rows of a text, up to [`MAX_PASTE_CELLS`] cells. The line may end in any way, and the last
/// one may end too.
pub fn read_tsv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut rest = text;
    for _ in 0..MAX_PASTE_CELLS {
        // Nothing after the end of a line is not one more row, but nothing after a tab is a cell.
        if rest.is_empty() && row.is_empty() {
            return rows;
        }
        let (cell, after) = read_cell(rest);
        row.push(cell);
        if let Some(after) = after.strip_prefix('\t') {
            rest = after;
            continue;
        }
        rows.push(std::mem::take(&mut row));
        rest = after.strip_prefix("\r\n").or_else(|| after.strip_prefix(['\r', '\n'])).unwrap_or_default();
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// The first cell of a text, and the text from its end.
fn read_cell(text: &str) -> (String, &str) {
    let mut cell = String::new();
    let mut rest = text;
    if let Some(mut quoted) = text.strip_prefix('"') {
        loop {
            let Some((part, after)) = quoted.split_once('"') else {
                // The quotes never end: all of it is the cell.
                cell.push_str(quoted);
                return (cell, "");
            };
            cell.push_str(part);
            let Some(more) = after.strip_prefix('"') else {
                rest = after;
                break;
            };
            cell.push('"');
            quoted = more;
        }
    }
    let end = rest.find(['\t', '\r', '\n']).unwrap_or(rest.len());
    let (plain, after) = rest.split_at(end);
    cell.push_str(plain);
    (cell, after)
}

#[cfg(test)]
#[path = "grid_tsv_tests.rs"]
mod tests;
