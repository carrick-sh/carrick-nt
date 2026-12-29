//! Who is the last thread of a program, in every order in which its threads can come and go.
use super::Busy;
extern crate std;
use std::{collections::BTreeSet, vec, vec::Vec};

/// How far a thread is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Is {
    NotThere,
    /// It's made, and hasn't begun. Perhaps it never does.
    Suspended,
    Runs,
    /// It's its turn, and its functions hear that it ends.
    InItsTurn,
    /// It has said that it's done.
    Done,
    /// It has said so, and heard that it's the last one. It calls the functions for the program's end.
    Last,
}
use Is::*;
const THREADS: usize = 4;
type All = [Is; THREADS];

/// The next steps. Whoever is there and isn't done can make a thread, also from inside a function. One thread at a time has its turn.
fn steps(all: All, busy: Busy) -> Vec<(All, Busy)> {
    let mut next = Vec::new();
    let with = |who: usize, is: Is| {
        let mut all = all;
        all[who] = is;
        all
    };
    let one_has_its_turn = all.contains(&InItsTurn) || all.contains(&Last);
    for (who, is) in all.into_iter().enumerate() {
        match is {
            NotThere => {
                if all.contains(&Runs) || all.contains(&InItsTurn) {
                    let mut busy = busy;
                    busy.comes();
                    next.push((with(who, Suspended), busy))
                }
            }
            // Its beginning is a turn too.
            Suspended if !one_has_its_turn => next.push((with(who, Runs), busy)),
            Runs if !one_has_its_turn => next.push((with(who, InItsTurn), busy)),
            InItsTurn => {
                let mut busy = busy;
                let is_last = busy.goes();
                let nobody_else = (all.iter().enumerate())
                    .all(|(nth, is)| nth == who || [NotThere, Done].contains(is));
                assert_eq!(is_last, nobody_else, "thread {who} of {all:?}");
                next.push((with(who, if is_last { Last } else { Done }), busy))
            }
            Suspended | Runs | Done | Last => {}
        }
    }
    next
}
/// **Exactly one thread is the last, and it's the last for good.** Up to three more come while the program runs.
#[test]
fn one_thread_is_the_last() {
    let mut open = vec![([Runs, NotThere, NotThere, NotThere], Busy::FIRST)];
    let mut seen = BTreeSet::new();
    let mut ends = 0;
    while let Some((all, busy)) = open.pop() {
        if !seen.insert((all, busy)) {
            continue;
        }
        let next = steps(all, busy);
        if all.contains(&Last) {
            assert!(next.is_empty(), "somebody comes after the last: {all:?}");
            ends += 1
        } else {
            assert!(!next.is_empty(), "nobody is the last: {all:?}")
        }
        open.extend(next)
    }
    // Each set of threads that came, with each one of them as the last.
    assert_eq!(ends, 1 + 3 * 2 + 3 * 3 + 4);
}
