//! How long the table of locks holds its lock, in steps: entries of its lists that it goes past, and places in its blocks. And a close in the middle of a call.
extern crate std;
use super::*;
use crate::open_names::{Here as Table, OfContainer, Opening, rooms};
use carrick_ladder::{
    alone::alone,
    fake_cpu::{Fake, Setup},
    one_each::own_errands,
};
use carrick_nt_abi::FileShares;
use carrick_nt_user::{
    Claim,
    changes::Leaves as WhatItLeaves,
    file_locks::{IN_A_BLOCK, MOST_OF_A_CONTAINER, MOST_OF_A_FILE},
    open_names::{OpenNr, TheFile},
};
use carrick_sync::Top;
use core::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::println;

static CLOSES: AtomicBool = AtomicBool::new(false);
pub(in crate::files) fn closes_it_in_the_next_call() {
    CLOSES.store(true, SeqCst)
}
/// Another thread closes the last handle just now.
pub(super) fn closes<S: Sys>(file: &File<S>, at: &mut At<'_, Drain>) {
    if CLOSES.swap(false, SeqCst) {
        file.one_less(at)
    }
}

/// The places that a look goes past in the blocks of a full file, whatever it finds.
const PLACES: u64 = MOST_OF_A_FILE as u64;
/// What one hold may take.
const ALLOWED: u64 = 6_000;
/// Some open, for its number.
fn open(at: &mut At<'_, Top>, all: &Locked<OfContainer<Fake>, ObjectL, Fake>) -> IsOpen {
    let claim = Claim::of(FileRights::READ, FileShares::ALL);
    let rooms = rooms(at).expect("there is memory");
    let mut opening = Opening::new(claim, WhatItLeaves::AsItIs, Empties::No, rooms);
    let file = TheFile { tree: 1, nr: 1 };
    let table = &mut Table(all, at);
    let _ = opening.looks(table, Meets::There(file, None), &Stands::AtTheTop);
    let done = opening.done(table).expect("there was a look");
    done.expect("nobody else has it")
}
#[test]
fn a_hold_is_short_also_with_all_locks() {
    let setup = Setup {
        cpus: 1,
        ram: 64 << 20,
        drain: own_errands,
    };
    let name = "files::locks::tests::a_hold_is_short_also_with_all_locks";
    alone(name, || {
        Fake::run(setup, |_, at, _| {
            let opens = &Locked::new(OfContainer::none(1));
            let open = open(at, opens);
            let nr: OpenNr = open.nr();
            let all: Locked<LocksOf<Fake>, ObjectL, Fake> = Locked::new(LocksOf::none());
            let file = |nr: u32| TheFile {
                tree: 1,
                nr: nr.into(),
            };
            let whose = Whose {
                open: nr,
                program: TheProgram(4),
            };
            let part = |nth: u32| Part::new(u64::from(nth) * 2, 1).expect("it has a last byte");
            let mut longest = 0;
            let mut is = |what: &str, steps: u64| {
                println!("{what}: {steps} entries and {PLACES} places at most");
                longest = steps.max(longest)
            };
            for nth in 0..MOST_OF_A_CONTAINER {
                let of = nth / MOST_OF_A_FILE;
                let (part, holds) = (part(nth), Holds::Shared);
                let lock = Lock { part, holds, whose };
                let mut room = Some(Vacant::new(at).expect("there is memory"));
                let (done, steps) = Fake::longest_hold(|| {
                    all.with(at, |all, _| all.0.comes(file(of), lock, &mut room))
                });
                assert_eq!(done, Ok(()), "there is room");
                if nth % 1_000 == 999 || nth + 1 == MOST_OF_A_CONTAINER {
                    is("one more", steps)
                }
            }
            let last = part(MOST_OF_A_CONTAINER - 1);
            let of = file((MOST_OF_A_CONTAINER - 1) / MOST_OF_A_FILE);
            let uses = (Some(whose), Uses::Writes);
            let (may, steps) =
                Fake::longest_hold(|| all.with(at, |all, _| all.0.may(of, Some(last), uses)));
            assert_eq!(may, Err(NtStatus::STATUS_FILE_LOCK_CONFLICT));
            is("a write that is refused", steps);
            let mut left = None;
            let (gone, steps) = Fake::longest_hold(|| {
                all.with(at, |all, _| all.0.goes(of, last, whose, &mut left))
            });
            drop(left);
            assert!(gone.is_ok(), "it was locked");
            is("an unlock", steps);
            for nr in 0..MOST_OF_A_CONTAINER / MOST_OF_A_FILE {
                let mut next = Some(NextBlock::of(file(nr)));
                while let Some(from) = next {
                    let (found, steps) = Fake::longest_hold(|| {
                        all.with(at, |all, _| {
                            all.0.leaves(Leaves::TheOpen(nr_of(&open)), from)
                        })
                    });
                    longest = steps.max(longest);
                    next = found.map(|(next, _gone)| next)
                }
            }
            assert!(all.with(at, |all, _| all.is_empty()), "all have gone");
            // An unlock looks for one that is alone first.
            let most = 2 * (longest + PLACES);
            assert!(most <= ALLOWED, "a hold is too long: {most} steps");
            if let Some(closing) =
                carrick_nt_user::open_names::Closing::begins(&mut Table(opens, at), open)
            {
                closing.ends(&mut Table(opens, at))
            }
            own_errands(&mut at.lend())
        });
    })
}
fn nr_of(open: &IsOpen) -> OpenNr {
    open.nr()
}
const _: () = laid_out((MOST_OF_A_FILE as usize).is_multiple_of(IN_A_BLOCK));
