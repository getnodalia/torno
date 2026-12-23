//! How a theme's options are laid out: which ones share a row and which wait behind "More".
//! Only the order and the sizes; an option with its children is a single entry.

/// The most options shown before the rest go behind "More".
const SHOWN: usize = 10;
/// The most options that need no titles between them.
const UNTITLED: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    /// Half a row.
    Narrow,
    /// Several controls in one entry, half a row when they fit.
    Composite,
    /// A row of its own.
    Wide,
}

pub struct Entry {
    pub width: Width,
    pub advanced: bool,
    /// The least width it can be drawn in, its translated label included.
    pub minimum: f32,
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    /// The rows in sight, each with the indexes of its one or two entries.
    pub rows: Vec<Vec<usize>>,
    /// The rows behind "More".
    pub more: Vec<Vec<usize>>,
    pub more_count: usize,
    pub section_labels: bool,
}

/// Four or five choices are drawn side by side and take a row; fewer fit half, more are a menu.
pub fn choice_width(values: usize) -> Width {
    match values {
        4 | 5 => Width::Wide,
        _ => Width::Narrow,
    }
}

/// Lays `entries` out in rows of `width`, the gutter between the halves already taken off.
pub fn layout(entries: &[Entry], width: f32) -> Plan {
    let half = if width.is_finite() { width.max(0.0) / 2.0 } else { f32::NEG_INFINITY };
    let mut plan = Plan { rows: Vec::new(), more: Vec::new(), more_count: 0, section_labels: entries.len() > UNTITLED };
    let mut shown = 0;
    for (index, entry) in entries.iter().enumerate() {
        let alone = entry.width == Width::Wide || entry.minimum > half;
        let rows = if entry.advanced || shown == SHOWN {
            plan.more_count += 1;
            &mut plan.more
        } else {
            shown += 1;
            &mut plan.rows
        };
        // A half row takes the next half, unless what came last has the row to itself.
        let open = rows.last_mut().filter(|row| match row.as_slice() {
            [other] => entries.get(*other).is_some_and(|other| other.width != Width::Wide && other.minimum <= half),
            _ => false,
        });
        match open {
            Some(row) if !alone => row.push(index),
            _ => rows.push(vec![index]),
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_options_layout_counts_and_order() {
        for count in [0_usize, 1, 2, 3, 6, 10, 12] {
            let entries: Vec<_> = (0..count).map(|_| Entry { width: Width::Narrow, advanced: false, minimum: 100.0 }).collect();
            let plan = layout(&entries, 600.0);
            assert_eq!(plan.rows.iter().flatten().copied().collect::<Vec<_>>(), (0..count.min(10)).collect::<Vec<_>>());
            assert_eq!(plan.more.iter().flatten().copied().collect::<Vec<_>>(), (10..count).collect::<Vec<_>>());
            assert_eq!(plan.rows.len(), count.min(10).div_ceil(2));
            assert_eq!(plan.more_count, count.saturating_sub(10));
            assert_eq!(plan.section_labels, count > 6);
        }
    }

    #[test]
    fn theme_options_layout_wide_composite_dropdown_advanced_and_width() {
        let mut entries: Vec<_> = (0..13).map(|_| Entry { width: Width::Narrow, advanced: false, minimum: 100.0 }).collect();
        entries[1].width = Width::Wide;
        entries[2].width = Width::Composite;
        entries[3].advanced = true;
        let plan = layout(&entries, 600.0);
        assert_eq!(&plan.rows[..3], &[vec![0], vec![1], vec![2, 4]]);
        assert_eq!(plan.rows.iter().flatten().count(), 10, "advanced does not consume the ten offered cells");
        assert_eq!(plan.more.iter().flatten().copied().collect::<Vec<_>>(), [3, 11, 12]);
        assert_eq!(choice_width(3), Width::Narrow);
        assert_eq!(choice_width(4), Width::Wide);
        assert_eq!(choice_width(5), Width::Wide);
        assert_eq!(choice_width(6), Width::Narrow);
        let advanced_only = [Entry { width: Width::Composite, advanced: true, minimum: 100.0 }];
        assert!(layout(&advanced_only, 600.0).rows.is_empty());
        assert_eq!(layout(&advanced_only, 600.0).more, [vec![0]], "advanced stays in More even below ten entries");
        entries[0].minimum = 350.0;
        assert_eq!(layout(&entries, 600.0).rows[0], [0]);
        assert!(layout(&entries, 150.0).rows.iter().all(|row| row.len() == 1));
    }
}
