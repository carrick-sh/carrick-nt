//! How long the table has its lock. Steps are entries of its lists that it goes past, and they are the same on every machine.
extern crate std;
use super::*;
use carrick_ladder::{
    alone::alone,
    fake_cpu::{Fake, Setup},
    one_each::own_errands,
};
use carrick_nt_abi::{DeleteFlags, FileMarks, FileRights, FileShares, NtStatus};
use carrick_nt_user::{
    Claim,
    changes::{Deletes, Leaves, Mapped, What},
    open_names::{Empties, Entry, IsOpen, Meets, Now, Opening, is_emptied, says},
};
use carrick_sync::Top;
use std::{println, vec::Vec};

/// As many opens as a table may have.
const MOST: u32 = 65_536;
/// What is left for a look in the hold of the tree, which needs the rest of 6,000 itself.
const ALLOWED: u64 = 1_400;
const SETUP: Setup = Setup {
    cpus: 1,
    ram: 128 << 20,
    drain: own_errands,
};
const A_FILE: Now = Now {
    what: What::File,
    marks: FileMarks::of(0x80),
    mapped: Mapped::No,
};
type All = Locked<OfContainer<Fake>, ObjectL, Fake>;

/// The nth name. Files come in another order than their opens, so each list has an order of its own.
fn nth(n: u32) -> TheName {
    let nr = u64::from(n.wrapping_mul(40_503) % MOST) + 1;
    TheName {
        file: TheFile { tree: 1, nr },
        entry: Entry(u64::from(n) + 1),
    }
}
/// The steps of each kind of hold, at most.
#[derive(Default)]
struct Longest(Vec<(&'static str, u64)>);
impl Longest {
    fn is<R>(&mut self, what: &'static str, body: impl FnOnce() -> R) -> R {
        let (done, steps) = Fake::longest_hold(body);
        match self.0.iter_mut().find(|(its, _)| *its == what) {
            Some((_, most)) => *most = steps.max(*most),
            None => self.0.push((what, steps)),
        }
        done
    }
}
fn opens(
    all: &All,
    at: &mut At<'_, Top>,
    its: &mut Longest,
    what: &'static str,
    (meets, empties): (Meets, Empties),
) -> Result<IsOpen, NtStatus> {
    let claim = Claim::of(FileRights::READ, FileShares::READING);
    let room = rooms(at).expect("there is memory");
    let mut opening = Opening::new(claim, Leaves::AsItIs, empties, room);
    let table = &mut Here(all, at);
    let _ = its.is(what, || opening.looks(table, meets));
    opening.done(table).expect("there was a look")
}
/// Nobody asks the tree here: it says yes, and its look comes at once.
fn goes(all: &All, at: &mut At<'_, Top>, its: &mut Longest, what: &'static str, open: IsOpen) {
    its.is(what, || {
        if let Some(mut closing) = Closing::begins(&mut Here(all, at), open) {
            let _ = closing.looks(&mut Here(all, at), A_FILE);
            closing.ends(&mut Here(all, at))
        }
    })
}
#[test]
fn a_hold_is_short_also_if_the_table_is_full() {
    alone(
        "open_names::tests::a_hold_is_short_also_if_the_table_is_full",
        || {
            Fake::run(SETUP, |_, at, _| {
                let all = &All::new(OfContainer::none(MOST));
                let mut its = Longest::default();
                let there = |n| (Meets::There(nth(n).file, Some(nth(n).entry)), Empties::No);
                let emptied = |n| (there(n).0, Empties::Yes);
                let mut open: Vec<_> = (0..MOST)
                    .map(|n| {
                        Some(opens(all, at, &mut its, "fills it", there(n)).expect("there is room"))
                    })
                    .collect();
                let none = opens(all, at, &mut its, "opens, and it is full", there(0));
                assert_eq!(none, Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES));
                // Each time one goes and comes, so all but one are there.
                for n in (1..MOST).step_by(251) {
                    let old = open[n as usize].take().expect("it is open");
                    goes(all, at, &mut its, "closes", old);
                    let (folder, entry) = (nth(n - 1).file, Entry(u64::from(MOST + n) + 1));
                    let name = TheName { entry, ..nth(n) };
                    let new = (Meets::New { folder, name }, Empties::No);
                    let new = opens(all, at, &mut its, "makes", new).expect("there is room");
                    let says = its.is("says", || {
                        let now = Deletes::of(DeleteFlags::GOES).expect("Windows knows it");
                        says(&mut Here(all, at), new.nr(), A_FILE, now)
                    });
                    assert_eq!(says, Ok(()));
                    goes(all, at, &mut its, "closes, and the name goes", new);
                    let again = opens(all, at, &mut its, "opens and empties", emptied(n));
                    let again = again.expect("there is room");
                    its.is("has emptied", || is_emptied(&mut Here(all, at), &again));
                    open[n as usize] = Some(again)
                }
                for (what, steps) in &its.0 {
                    println!("{what}: {steps} steps at most")
                }
                for (what, steps) in its.0 {
                    assert!(
                        steps <= ALLOWED,
                        "a hold is too long: who {what} takes {steps} steps"
                    )
                }
                for open in open.into_iter().flatten() {
                    goes(all, at, &mut Longest::default(), "closes", open)
                }
                own_errands(&mut at.lend())
            });
        },
    )
}
