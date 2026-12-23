use super::*;

fn rows(cells: &[&[&str]]) -> Vec<Vec<String>> {
    cells.iter().map(|row| row.iter().map(|c| c.to_string()).collect()).collect()
}

#[test]
fn plain_cells_round_trip_without_quotes() {
    let block = rows(&[&["width", "mm", "40 mm"], &["height", "mm", "width / 2"]]);
    let text = write_tsv(&block);
    assert_eq!(text, "width\tmm\t40 mm\r\nheight\tmm\twidth / 2");
    assert_eq!(read_tsv(&text), block);
}

#[test]
fn cells_with_tabs_breaks_or_quotes_are_quoted_as_excel_writes_them() {
    let block = rows(&[&["a\tb", "two\nlines", "say \"hi\""], &["", "plain", ""]]);
    let text = write_tsv(&block);
    assert_eq!(text, "\"a\tb\"\t\"two\nlines\"\t\"say \"\"hi\"\"\"\r\n\tplain\t");
    assert_eq!(read_tsv(&text), block);
}

#[test]
fn excel_and_sheets_clipboards_read_the_same() {
    // Excel: CRLF after every row, the last one too. Google Sheets: LF between rows only.
    let excel = "width\t40 mm\r\nheight\t20 mm\r\n";
    let sheets = "width\t40 mm\nheight\t20 mm";
    let expected = rows(&[&["width", "40 mm"], &["height", "20 mm"]]);
    assert_eq!(read_tsv(excel), expected);
    assert_eq!(read_tsv(sheets), expected);
    // A single cell, with Excel's trailing break.
    assert_eq!(read_tsv("25 mm\r\n"), rows(&[&["25 mm"]]));
    // An old Mac CR and a blank row in the middle.
    assert_eq!(read_tsv("a\rb\r\rc"), rows(&[&["a"], &["b"], &[""], &["c"]]));
    // A quote inside a cell that does not start with one is just a character.
    assert_eq!(read_tsv("5\" pipe\tx"), rows(&[&["5\" pipe", "x"]]));
}

#[test]
fn hostile_clipboards_never_panic_and_stay_bounded() {
    for text in ["", "\"", "\"\"\"", "\t\t\r\n\r", "\"open\tcell\nnever closed", "\u{0}\u{FEFF}\t\u{10FFFF}"] {
        let _ = read_tsv(text);
    }
    let huge = "x\t".repeat(MAX_PASTE_CELLS * 2);
    let cells: usize = read_tsv(&huge).iter().map(Vec::len).sum();
    assert!(cells <= MAX_PASTE_CELLS + 1, "{cells}");
    assert_eq!(read_tsv(""), Vec::<Vec<String>>::new());
}
