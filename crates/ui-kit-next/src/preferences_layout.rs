// SPDX-License-Identifier: MIT OR Apache-2.0
//! Row-packing planner for theme option families.

/// Maximum non-advanced entries kept in the main section before overflowing to "More".
const SHOWN: usize = 10;
/// Maximum total entries before section headings are displayed.
const UNTITLED: usize = 6;

/// Intrinsic width class of an option family.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    Narrow,
    Composite,
    Wide,
}

/// Layout inputs for one option family cell.
pub struct Entry {
    pub width: Width,
    pub advanced: bool,
    pub minimum: f32,
}

/// Packed row plan split into visible rows and collapsible overflow rows.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub rows: Vec<Vec<usize>>,
    pub more: Vec<Vec<usize>>,
    pub more_count: usize,
    pub section_labels: bool,
}

/// Four or five choices stay side by side on a full row; fewer fit half a row, more use a dropdown.
pub fn choice_width(values: usize) -> Width {
    match values {
        4 | 5 => Width::Wide,
        _ => Width::Narrow,
    }
}

/// Packs option entries into one- or two-column rows, moving advanced and overflow entries to `more`.
pub fn layout(entries: &[Entry], width: f32) -> Plan {
    let half = if width.is_finite() { width.max(0.0) / 2.0 } else { f32::NEG_INFINITY };
    let mut plan = Plan { rows: Vec::new(), more: Vec::new(), more_count: 0, section_labels: entries.len() > UNTITLED };
    let mut shown = 0usize;

    for (index, entry) in entries.iter().enumerate() {
        let alone = entry.width == Width::Wide || entry.minimum > half;
        let target = if entry.advanced || shown == SHOWN {
            plan.more_count += 1;
            &mut plan.more
        } else {
            shown += 1;
            &mut plan.rows
        };

        let can_share = !alone
            && target.last().is_some_and(|row| {
                row.len() == 1
                    && row.first().and_then(|&other| entries.get(other)).is_some_and(|other| other.width != Width::Wide && other.minimum <= half)
            });

        if can_share && let Some(row) = target.last_mut() {
            row.push(index);
        } else {
            target.push(vec![index]);
        }
    }

    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn narrow(minimum: f32) -> Entry {
        Entry { width: Width::Narrow, advanced: false, minimum }
    }

    #[test]
    fn theme_options_layout_counts_and_order() {
        for count in [0, 1, 2, 3, 6, 10, 12] {
            let entries: Vec<Entry> = (0..count).map(|_| narrow(100.0)).collect();
            let plan = layout(&entries, 600.0);
            let main_flat: Vec<usize> = plan.rows.iter().flatten().copied().collect();
            let more_flat: Vec<usize> = plan.more.iter().flatten().copied().collect();
            assert_eq!(main_flat, (0..count.min(10)).collect::<Vec<_>>());
            assert_eq!(more_flat, (10..count).collect::<Vec<_>>());
            assert_eq!(plan.rows.len(), count.min(10).div_ceil(2));
            assert_eq!(plan.more_count, count.saturating_sub(10));
            assert_eq!(plan.section_labels, count > 6);
        }
    }

    #[test]
    fn theme_options_layout_wide_composite_dropdown_advanced_and_width() {
        let mut entries: Vec<Entry> = (0..13).map(|_| narrow(100.0)).collect();
        entries[1].width = Width::Wide;
        entries[2].width = Width::Composite;
        entries[3].advanced = true;

        let plan = layout(&entries, 600.0);
        assert_eq!(plan.rows[0], vec![0]);
        assert_eq!(plan.rows[1], vec![1]);
        assert_eq!(plan.rows[2], vec![2, 4]);
        assert_eq!(plan.rows.iter().flatten().count(), 10);
        assert_eq!(plan.more.iter().flatten().copied().collect::<Vec<_>>(), vec![3, 11, 12]);

        assert_eq!(choice_width(3), Width::Narrow);
        assert_eq!(choice_width(4), Width::Wide);
        assert_eq!(choice_width(5), Width::Wide);
        assert_eq!(choice_width(6), Width::Narrow);

        let single = layout(&[Entry { width: Width::Composite, advanced: true, minimum: 100.0 }], 600.0);
        assert!(single.rows.is_empty());
        assert_eq!(single.more, vec![vec![0]]);

        entries[0].minimum = 350.0;
        let wider_first = layout(&entries, 600.0);
        assert_eq!(wider_first.rows[0], vec![0]);

        let tight = layout(&entries, 150.0);
        assert!(tight.rows.iter().all(|row| row.len() == 1));
    }
}
