//! Who has which file open, and what each of them shares: one table for each container (`open_rules.json`).
//!
//! **Only three things can be done with it: [`enters`](Session::enters), [`leaves`](Session::leaves) and, between the two, [`has_emptied`](Session::has_emptied).** The look at the others and the entry are one hold, and nothing here only looks, so nobody
//! comes in between. The rule itself is [`Openers`]. It doesn't know where its counts lie, so they can move into the file's own record as soon as the core has one.
//!
//! **An open counts once, however many handles it has.** It counts those itself ([`File`](crate::files::File)), and leaves with the last one. A file is in the table for exactly as long as an open
//! counts for it.
use crate::mutexes::Session;
use carrick_files::FileId;
#[cfg(carrick_planted)]
use carrick_kernel::Cx;
use carrick_mem::{Map, Sys, Vacant};
use carrick_nt_abi::NtStatus;
use carrick_nt_user::{Claim, Openers};
use carrick_sync::{At, Law, Level};
use carrick_wire::{check, must, wrong};

/// Which file it is, whatever its names are.
///
/// Bare: the numbers of its tree and in that, as the core has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Which {
    tree: u64,
    nr: u64,
}
impl Which {
    pub(crate) fn of(file: FileId) -> Which {
        Which {
            tree: file.tree.get(),
            nr: file.nr,
        }
    }
    /// Bare: the first letter of the path.
    #[cfg(carrick_planted)]
    pub(crate) fn by_its_name(self, letter: u16) -> Which {
        Which {
            tree: letter.into(),
            ..self
        }
    }
}
/// Memory for one more file.
pub(crate) type OpenRoom<S> = Vacant<Which, Openers, S>;
pub(crate) struct OpenFiles<S: Sys>(Map<Which, Openers, S>);
impl<S: Sys> OpenFiles<S> {
    pub(crate) fn none() -> OpenFiles<S> {
        OpenFiles(Map::default())
    }
    /// Nothing changes if it's refused.
    fn enters(
        &mut self,
        room: &mut Option<OpenRoom<S>>,
        file: Which,
        claim: Claim,
    ) -> Result<(), NtStatus> {
        if let Some(its) = self.0.get_mut(&file) {
            return its.enters(claim);
        }
        let mut its = Openers::default();
        its.enters(claim)?;
        let room = must(room.take(), "whoever enters has room");
        let before = self.0.insert(room, file, its);
        check(before.is_none(), "a file is in the table twice");
        Ok(())
    }
    /// Nobody has a file open who counts.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.starting_at(&Which { tree: 0, nr: 0 }).is_none()
    }
}
impl<S: Sys> Law for OpenFiles<S> {
    /// Nobody waits for a file. Whoever may not have it hears that at once.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Session<S> {
    /// One more has the file open, or hears that it's shared with nobody who does that. Then nothing changes. `room` stays full if nobody has needed it, and goes after the hold: this may be
    /// inside that of a tree, where nothing is given back.
    pub(crate) fn enters<H: Level>(
        &self,
        at: &mut At<'_, H>,
        room: &mut Option<OpenRoom<S>>,
        file: Which,
        claim: Claim,
    ) -> Result<(), NtStatus> {
        let entered = self.opens.with(at, |all, _| all.enters(room, file, claim));
        entered.or_else(|why| {
            let is_wrong = wrong!(TheLookIsNotTheEntry);
            is_wrong.then_some(()).ok_or(why)
        })
    }
    /// The mistake: a look of its own, and others come before the entry.
    #[cfg(carrick_planted)]
    pub(crate) fn looks_first(
        &self,
        cx: &mut Cx<'_, S>,
        file: Which,
        claim: Claim,
    ) -> Result<(), NtStatus> {
        if wrong!(TheLookIsNotTheEntry) {
            let now = (self.opens).with(&mut cx.at, |all, _| all.0.get(&file).copied());
            now.unwrap_or_default().enters(claim)?;
            cx.turns_for_nothing(3)
        }
        Ok(())
    }
    /// One that has entered goes. The entry goes after the hold.
    pub(crate) fn leaves<H: Level>(&self, at: &mut At<'_, H>, file: Which, claim: Claim) {
        let _gone = self.opens.with(at, |all, _| {
            let its = all.0.get_mut(&file)?;
            its.leaves(claim);
            let is_empty = its.is_empty();
            is_empty.then(|| all.0.take(&file)).flatten()
        });
    }
}
impl<S: Sys> Session<S> {
    /// An open that empties its file has done that. It wrote for as long as it took, and from now on it's there for what its program has asked for. That is no more than before, so nobody can
    /// stand in its way.
    pub(crate) fn has_emptied<H: Level>(
        &self,
        at: &mut At<'_, H>,
        file: Which,
        claims: (Claim, Option<Claim>),
    ) {
        let (before, now) = claims;
        let _gone = self.opens.with(at, |all, _| {
            let its = all.0.get_mut(&file)?;
            its.leaves(before);
            if let Some(now) = now {
                let fits = its.enters(now).is_ok();
                check(fits, "an open claims more than before")
            }
            let is_empty = its.is_empty();
            is_empty.then(|| all.0.take(&file)).flatten()
        });
    }
}
#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use carrick_ladder::{
        alone::alone,
        fake_cpu::{Fake, Setup},
        one_each::own_errands,
    };
    use carrick_nt_abi::{FileRights, FileShares};
    use carrick_sync::{Locked, ObjectL};
    use std::println;

    const SETUP: Setup = Setup {
        cpus: 1,
        ram: 128 << 20,
        drain: own_errands,
    };
    /// Whoever makes a file enters the table in the hold of the folder in memory, which needs the rest of 6,000 steps itself. So that hold stays short, however many files are open.
    #[test]
    fn who_makes_a_file_enters_a_full_table_in_a_few_steps() {
        /// As many records as a container may have.
        const MOST: u32 = 65_536;
        const ALLOWED: u64 = 1_400;
        alone(
            "opens::tests::who_makes_a_file_enters_a_full_table_in_a_few_steps",
            || {
                Fake::run(SETUP, |_, at, _| {
                    let all = Locked::<_, ObjectL, Fake>::new(OpenFiles::<Fake>::none());
                    let claim = Claim::of(FileRights::READ, FileShares::READING);
                    let claim = claim.expect("a reader counts");
                    let mut longest = 0;
                    for n in 0..MOST {
                        let nr = u64::from(n.wrapping_mul(40_503) % MOST) + 1;
                        let mut room = Some(Vacant::new(at).expect("there is memory"));
                        let (entered, steps) = Fake::longest_hold(|| {
                            let which = Which { tree: 1, nr };
                            all.with(at, |all, _| all.enters(&mut room, which, claim))
                        });
                        assert_eq!(entered, Ok(()));
                        longest = steps.max(longest)
                    }
                    println!("{longest} steps at most");
                    assert!(
                        longest <= ALLOWED,
                        "{longest} steps are too many in another hold"
                    );
                    drop(all);
                    own_errands(&mut at.lend())
                });
            },
        )
    }
}
