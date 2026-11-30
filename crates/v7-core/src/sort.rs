//! Stable sorting for the lists the settings, menus and CLI build: one copy
//! of the sorting code for the whole program.
//!
//! `slice::sort_by` compiles a full sort (about 5 KB) for every element type
//! and comparison it is used with. These functions sort a list of indices with
//! one shared sort and then move the elements into place, so each use costs a
//! few hundred bytes. They allocate one index per element; use the slice
//! methods on paths that must not allocate or that sort every frame.
extern crate alloc;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// Sorts like `slice::sort_by`: stable, with `compare` deciding the order.
pub fn by<T>(items: &mut [T], mut compare: impl FnMut(&T, &T) -> Ordering) {
    let mut order: Vec<usize> = (0..items.len()).collect();
    indices(&mut order, &mut |a, b| match (items.get(a), items.get(b)) {
        (Some(a), Some(b)) => compare(a, b),
        _ => Ordering::Equal,
    });
    // `order[i]` is the element that belongs at `i`. An element wanted from
    // a place already filled has moved; follow where it went.
    for (place, &wanted) in order.iter().enumerate() {
        let mut from = wanted;
        while from < place {
            from = order.get(from).copied().unwrap_or(place);
        }
        items.swap(place, from);
    }
}
/// Sorts like `slice::sort_by_key`: stable, by each element's `key`.
pub fn by_key<T, K: Ord>(items: &mut [T], mut key: impl FnMut(&T) -> K) {
    by(items, |a, b| key(a).cmp(&key(b)));
}
#[inline(never)]
fn indices(order: &mut [usize], compare: &mut dyn FnMut(usize, usize) -> Ordering) {
    order.sort_by(|&a, &b| compare(a, b));
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use alloc::{string::String, vec::Vec};
    #[test]
    fn matches_the_standard_stable_sort() {
        // A fixed pseudo-random sequence with many equal keys.
        let mut state = 0x2545_f491_u32;
        for length in [0, 1, 2, 3, 7, 20, 21, 64, 500] {
            let list: Vec<(u32, String)> = (0..length)
                .map(|index| {
                    state ^= state << 13;
                    state ^= state >> 17;
                    state ^= state << 5;
                    (state % 9, alloc::format!("{index}"))
                })
                .collect();
            let mut expected = list.clone();
            expected.sort_by_key(|item| item.0);
            let mut sorted = list.clone();
            super::by(&mut sorted, |a, b| a.0.cmp(&b.0));
            assert_eq!(sorted, expected);
            let mut keyed = list;
            super::by_key(&mut keyed, |item| core::cmp::Reverse(item.0));
            expected.sort_by_key(|item| core::cmp::Reverse(item.0));
            assert_eq!(keyed, expected);
        }
    }
}
