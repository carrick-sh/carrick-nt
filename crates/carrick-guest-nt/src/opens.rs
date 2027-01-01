//! Who has which file open, and what each of them shares: one table for each container (`open_rules.json`).
//!
//! **Only two things can be done with it: [`enters`](Session::enters) and [`leaves`](Session::leaves).** The look at the others and the entry are one hold, and nothing here only looks, so nobody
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
use carrick_wire::{check, wrong};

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
    /// One more has the file open, or hears that it's shared with nobody who does that. Then nothing changes.
    pub(crate) fn enters<H: Level>(
        &self,
        at: &mut At<'_, H>,
        room: OpenRoom<S>,
        file: Which,
        claim: Claim,
    ) -> Result<(), NtStatus> {
        let entered = self.opens.with(at, |all, _| {
            if let Some(its) = all.0.get_mut(&file) {
                return its.enters(claim);
            }
            let mut its = Openers::default();
            its.enters(claim)?;
            let before = all.0.insert(room, file, its);
            check(before.is_none(), "a file is in the table twice");
            Ok(())
        });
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
