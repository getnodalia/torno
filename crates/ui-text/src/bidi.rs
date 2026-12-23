//! Right-to-left interface text. Nodalia UI lays each paragraph out with the Unicode Bidirectional
//! Algorithm (UAX #9), so messages and names reach it in reading (logical) order, as the catalogs
//! store them: reordering them here too would draw them backwards.
//!
//! What is left to this module is the placeholders of a message. A paragraph takes its direction from
//! its first strong character, so a Latin name substituted at the start of a Hebrew sentence would
//! turn the whole sentence left to right. [`isolated_template`] puts each placeholder in an
//! isolate, which the algorithm skips when it looks for that character and lays out on its own.

use std::borrow::Cow;

/// First strong isolate and its end: what stands between them takes its own direction and does not
/// affect the text around it. Neither has a glyph.
const ISOLATE: char = '\u{2068}';
const END_ISOLATE: char = '\u{2069}';

/// Whether `text` has a character from a right-to-left script (Hebrew, Arabic, Syriac, Thaana,
/// N'Ko, Samaritan, Mandaic and their presentation forms).
pub fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}'))
}

/// `text` as it should appear on screen, read left to right: what tests compare the glyphs with.
/// Brackets are the characters written, not the mirrored glyphs the shaper draws for them.
pub fn screen_order(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        visual_line(line, &mut output);
    }
    output
}

/// A catalog message with each `{placeholder}` in an isolate when the message is right to left, so a
/// value substituted afterwards keeps its own order and leaves the sentence's direction alone.
/// Other messages come back as they are.
pub fn isolated_template(text: &str) -> Cow<'_, str> {
    if !has_rtl(text) || !text.contains('{') {
        return Cow::Borrowed(text);
    }
    let mut output = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        output.push_str(before);
        let Some((name, remaining)) = after.split_once('}') else {
            output.push('{');
            rest = after;
            continue;
        };
        output.push(ISOLATE);
        output.push('{');
        output.push_str(name);
        output.push('}');
        output.push(END_ISOLATE);
        rest = remaining;
    }
    output.push_str(rest);
    Cow::Owned(output)
}

fn visual_line(line: &str, output: &mut String) {
    // Empty paragraphs have no bidi levels. Their separators are kept by screen_order.
    if line.is_empty() {
        return;
    }
    let info = unicode_bidi::ParagraphBidiInfo::new(line, None);
    let (levels, runs) = info.visual_runs(0..line.len());
    for run in runs {
        let Some(text) = line.get(run.clone()) else { continue };
        let rtl = levels.get(run.start).is_some_and(|level| level.is_rtl());
        if rtl {
            output.extend(text.chars().rev().filter(|c| !is_control(*c)));
        } else {
            output.extend(text.chars().filter(|c| !is_control(*c)));
        }
    }
}

/// Directional formatting characters: they steer the algorithm and have no glyph to draw.
fn is_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_without_a_placeholder_or_right_to_left_text_are_unchanged() {
        for text in ["Extrude", "Save {name}?", "", "a\nb", "שמור בשם", "פרמטרים (5)", "شكل جديد"] {
            assert!(matches!(isolated_template(text), Cow::Borrowed(t) if t == text), "{text}");
        }
    }

    #[test]
    fn placeholders_of_a_right_to_left_message_are_isolated() {
        assert_eq!(isolated_template("לשמור את {name}?"), "לשמור את \u{2068}{name}\u{2069}?");
        assert_eq!(isolated_template("סגור {"), "סגור {");
        // A Latin name first: the sentence still reads from the right.
        let saved = isolated_template("{name} נשמר").replace("{name}", "Bracket");
        assert_eq!(screen_order(&saved), "רמשנ Bracket");
        assert_eq!(screen_order("Bracket נשמר"), "Bracket רמשנ", "without the isolate it would not");
    }

    #[test]
    fn screen_order_is_the_line_read_left_to_right() {
        assert_eq!(screen_order("שמור בשם"), "םשב רומש");
        assert_eq!(screen_order("יחידות: mm"), "mm :תודיחי");
        assert_eq!(screen_order("פרמטרים (5)"), ")5( םירטמרפ", "the shaper mirrors the brackets it draws");
        assert_eq!(screen_order("שלום\nworld"), "םולש\nworld");
        assert_eq!(screen_order("\n\n"), "\n\n");
    }
}
