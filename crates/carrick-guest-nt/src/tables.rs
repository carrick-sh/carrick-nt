//! The code that a program has written itself, and where it says that the functions of it are.
//!
//! **The kernel only keeps the ranges apart, and reads no list.** They are here for the same reason as the [handlers](crate::handlers): all threads of a program share them, each call is one short hold, and
//! whoever goes up a stack asks for one range at a time. Our `ntdll` reads the list.
use crate::{
    budget::{Amount, Taken},
    door::{Early, not_copied, probe_writable, range},
    nt::NtThread,
    regs::{Call, NtRegs},
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{Map, Sys, Transfer, Vacant};
use carrick_nt_abi::{FunctionTable, GuestVa, NtStatus};
use carrick_sync::{At, Law, Level};
use carrick_wire::{bytes_of, check, received, wrong};

/// One that a program has told.
struct Table<S: Sys> {
    its: FunctionTable,
    _taken: Taken<S>,
}
/// Memory for one more.
type Room<S> = Vacant<GuestVa, Table<S>, S>;
/// One that has gone, and its memory.
type Gone<S> = (Room<S>, Table<S>);

/// All tables of a program, by the first address of each range. No two ranges have an address in common.
pub(crate) struct Tables<S: Sys> {
    all: Map<GuestVa, Table<S>, S>,
    count: u32,
}
impl<S: Sys> Law for Tables<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> Tables<S> {
    /// How many there may be. The kernel has them in its own memory, so there is a limit. Microsoft names none. V8 makes one for each of its ranges, and those have 128 MiB.
    const MOST: u32 = 4096;
    /// As it begins, and after its end.
    pub(crate) fn none() -> Self {
        Tables {
            all: Map::default(),
            count: 0,
        }
    }
    /// The one that has this address.
    fn with(&self, at: GuestVa) -> Option<FunctionTable> {
        let (_, its) = self.all.up_to(&at)?;
        (at < its.its.to || wrong!(ARangeHasNoEnd)).then_some(its.its)
    }
    /// Its handle is the first address of the range: no other one can have that as long as it's there.
    fn add(&mut self, room: Room<S>, new: Table<S>) -> Result<(), NtStatus> {
        let from = new.its.from;
        let last = new.its.to.as_u64().checked_sub(1).map(GuestVa::new);
        let last = last.filter(|last| from <= *last && from != GuestVa::NULL);
        let last = last.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
        // Of those that begin before its end the last one goes furthest.
        let before = self.all.up_to(&last);
        if before.is_some_and(|(_, its)| its.its.to > from) && !wrong!(TwoTablesHaveOneRange) {
            return Err(NtStatus::STATUS_CONFLICTING_ADDRESSES);
        }
        if self.count >= Self::MOST && !wrong!(TablesHaveNoLimit) {
            return Err(NtStatus::STATUS_INSUFFICIENT_RESOURCES);
        }
        let before = self.all.insert(room, from, new);
        check(before.is_none(), "two tables begin at the same address");
        self.count = self.count.saturating_add(1);
        Ok(())
    }
    /// `None` if it isn't there. Its memory goes after the hold.
    fn remove(&mut self, handle: GuestVa) -> Option<Gone<S>> {
        let gone = self.all.take(&handle)?;
        self.count = self.count.saturating_sub(1);
        Some(gone)
    }
    /// All of them, one after the other, as the process ends.
    pub(crate) fn apart(self) -> impl Iterator {
        self.all.apart()
    }
}

pub(crate) fn add<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [table, ..] = call.first;
    let from = range(table, size_of::<FunctionTable>()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, from);
    let new: Result<FunctionTable, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let new = new.map_err(|why| not_copied(cx, why))?;
    let taken = me.process.session.takes(if wrong!(ATableCountsForNobody) {
        Amount::NONE
    } else {
        Amount::ONE
    })?;
    let room = Room::new(&mut cx.at).map_err(|_| NtStatus::STATUS_INSUFFICIENT_RESOURCES)?;
    let its = &me.process.tables;
    let table = Table {
        its: new,
        _taken: taken,
    };
    its.with(&mut cx.at, |all, _| all.add(room, table))?;
    cx.regs().gives([new.from.as_u64(), 0]);
    Ok(())
}
pub(crate) fn remove<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    call: &Call,
) -> Result<(), Early> {
    let [handle, ..] = call.first;
    let its = &me.process.tables;
    let gone = its.with(&mut cx.at, |all, _| all.remove(GuestVa::new(handle)));
    gone.map(drop)
        .ok_or(NtStatus::STATUS_OBJECT_NAME_NOT_FOUND.into())
}
pub(crate) fn find<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [at, to, ..] = call.first;
    let its = &me.process.tables;
    let its = its.with(&mut cx.at, |all, _| all.with(GuestVa::new(at)));
    let its = its.ok_or(NtStatus::STATUS_NO_MORE_ENTRIES)?;
    let to = probe_writable(cx, to, size_of::<FunctionTable>())?;
    let mut to = Transfer::new(&cx.space, to);
    let done = to.put_bytes(&mut cx.at, &cx.me, bytes_of(&its));
    done.map_err(|why| not_copied(cx, why))
}
