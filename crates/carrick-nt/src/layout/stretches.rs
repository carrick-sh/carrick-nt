//! Bytes that lie in memory, without the long runs of empty pages among them.
use carrick_arch::{PAGE, Pages};
use carrick_wire::wrong;

/// So many empty pages have to lie between two others before they are left out: 1 MiB. Each run that is left out costs a line in the list of a program's parts, and a payload has room for only so
/// many. A program's file has 128 of these runs at most.
const A_LONG_RUN: usize = 256;

/// Some pages, and what is at their beginning. The rest of them is zeros.
///
/// Bare: a place among the bytes, and some of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Filled<'a> {
    pub at: usize,
    pub pages: Pages,
    pub bytes: &'a [u8],
}
/// All pages, in pieces that lie one right behind the other. A new one begins behind each long run of empty pages. There is one at least.
///
/// Bare: what lies in memory.
pub(super) fn stretches(all: &[u8]) -> Vec<Filled<'_>> {
    // Each piece begins at a page, and has bytes up to another one.
    let mut pieces = vec![(0, 0)];
    let full = |(_, page): &(usize, &[u8])| page.iter().any(|byte| *byte != 0);
    for (nth, _) in all.chunks(PAGE).enumerate().filter(full) {
        let Some((_, last)) = pieces.last_mut() else {
            continue;
        };
        let empty = nth.saturating_sub(*last);
        let after = nth.saturating_add(1);
        if empty >= A_LONG_RUN && !wrong!(EmptyPagesAreKept) {
            pieces.push((nth, after))
        } else {
            *last = after
        }
    }
    let ends = pieces.iter().skip(1).map(|(from, _)| *from);
    let ends = ends.chain([all.len().div_ceil(PAGE)]);
    let filled = pieces.iter().zip(ends).filter_map(|(&(from, last), end)| {
        let at = from.checked_mul(PAGE)?;
        let until = last.checked_mul(PAGE)?.min(all.len());
        Some(Filled {
            at,
            pages: Pages(end.checked_sub(from)?),
            bytes: all.get(at..until)?,
        })
    });
    filled.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pages from 0 on, and which of them have something.
    fn with(pages: usize, full: &[usize]) -> Vec<u8> {
        let mut all = vec![0; pages * PAGE];
        for nth in full {
            // Only its last byte.
            all[nth * PAGE + PAGE - 1] = 7
        }
        all
    }
    #[test]
    fn long_runs_of_empty_pages_are_left_out() {
        const LONG: usize = A_LONG_RUN;
        for (pages, full, expected) in [
            (3, &[][..], &[(0, 3, 0)][..]),
            (3, &[1], &[(0, 3, 2)]),
            // One page less than a long run, and a long run.
            (LONG + 2, &[0, LONG], &[(0, LONG + 2, LONG + 1)]),
            (
                LONG + 2,
                &[0, LONG + 1],
                &[(0, LONG + 1, 1), (LONG + 1, 1, 1)],
            ),
            // At the beginning, and at the end.
            (2 * LONG + 1, &[LONG], &[(0, LONG, 0), (LONG, LONG + 1, 1)]),
        ] {
            let all = with(pages, full);
            let its = stretches(&all);
            let says = its
                .iter()
                .map(|its| (its.at / PAGE, its.pages.0, its.bytes.len() / PAGE));
            assert_eq!(
                says.collect::<Vec<_>>(),
                expected,
                "{pages} pages, and {full:?} have something"
            );
            // Put together again, it's what it was.
            let mut again = vec![0; all.len()];
            for one in &its {
                again[one.at..][..one.bytes.len()].copy_from_slice(one.bytes)
            }
            assert!(again == all, "something is gone");
        }
    }
    /// The bytes needn't end with a page.
    #[test]
    fn a_short_page_is_a_page() {
        let all = [7; PAGE + 1];
        let its = Filled {
            at: 0,
            pages: Pages(2),
            bytes: &all,
        };
        assert_eq!(stretches(&all), [its]);
        assert_eq!(stretches(&[]).len(), 1);
    }
}
