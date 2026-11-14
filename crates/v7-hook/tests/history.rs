use v7_hook::legacy::{History, Layout};
#[test]
fn acquisition_recovers_departing_rows_including_overwritten_prefixes() {
    // All native cursor positions, containing viewports, and legal credit sizes
    // in a small buffer; unique row identities make loss/reordering observable.
    for start in 0_u16..8 {
        for top in 0_u16..=4 {
            if start < top || start >= top + 4 {
                continue;
            }
            for advances in 0_u16..8 {
                let initial: Vec<u32> = (0..8).collect();
                let mut logical = initial.clone();
                logical.extend(8..32);
                for step in 0..advances {
                    logical[usize::from(start + step)] = 100 + u32::from(step);
                }
                let layout = Layout::new(4, 8, 0, start)
                    .unwrap()
                    .advanced(&vec![b'\n'; usize::from(advances)], 3)
                    .unwrap();
                let scrolled = u16::try_from(layout.scrolled()).unwrap();
                let new_top = top.max(layout.cursor().1.saturating_sub(3));
                let plan = History::new(top, new_top, 4, layout).unwrap();
                let native = &logical[usize::from(scrolled)..usize::from(scrolled + 8)];
                let mut actual =
                    initial[usize::from(top)..usize::from(top + plan.old_prefix)].to_vec();
                actual
                    .extend_from_slice(&native[usize::from(plan.new_start)..usize::from(new_top)]);
                assert_eq!(
                    actual,
                    logical[usize::from(top)..usize::from(new_top + scrolled)],
                    "start={start} old_top={top} advances={advances}"
                );
                assert_eq!(actual.len(), usize::from(plan.scroll_rows));
            }
        }
    }
}
#[test]
fn viewport_jumps_and_ambiguous_epochs_are_rejected() {
    let layout = Layout::new(80, 2048, 0, 2047)
        .unwrap()
        .advanced(b"\n", 3)
        .unwrap();
    assert!(History::new(2024, 2024, 24, layout).is_some());
    assert!(History::new(0, 2024, 24, layout).is_none());
    assert!(History::new(2024, 0, 24, layout).is_none());
    assert!(History::new(2024, 2024, 0, layout).is_none());
}
