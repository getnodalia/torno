// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tab separated text, as spreadsheets put it on the clipboard.

/// The most cells that are read from a paste.
pub const MAX_PASTE_CELLS: usize = 100_000;

/// Tab between cells, CRLF between rows, none after the last.
pub fn write_tsv(rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push_str("\r\n");
        }
        for (j, cell) in row.iter().enumerate() {
            if j > 0 {
                out.push('\t');
            }
            if cell.contains(['\t', '\r', '\n', '"']) {
                out.push('"');
                for c in cell.chars() {
                    if c == '"' {
                        out.push('"');
                    }
                    out.push(c);
                }
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
    }
    out
}

/// The rows of a pasted text, up to [`MAX_PASTE_CELLS`] cells.
pub fn read_tsv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut cells = 0;
    // Whether the row has begun, so a final line break adds no row.
    let mut open = false;
    // Whether the cell has begun: only a quote at its start is a quoting one.
    let mut started = false;
    let mut chars = text.chars().peekable();
    while cells < MAX_PASTE_CELLS {
        let Some(c) = chars.next() else { break };
        match c {
            '"' if !started => {
                open = true;
                started = true;
                while let Some(c) = chars.next() {
                    if c != '"' {
                        cell.push(c);
                    } else if chars.next_if_eq(&'"').is_some() {
                        cell.push('"');
                    } else {
                        break;
                    }
                }
            }
            '\t' => {
                open = true;
                started = false;
                row.push(std::mem::take(&mut cell));
                cells += 1;
            }
            '\r' | '\n' => {
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
                row.push(std::mem::take(&mut cell));
                cells += 1;
                rows.push(std::mem::take(&mut row));
                open = false;
                started = false;
            }
            c => {
                open = true;
                started = true;
                cell.push(c);
            }
        }
    }
    if open && cells < MAX_PASTE_CELLS {
        row.push(cell);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}
