//! `NtLockFile` and `NtUnlockFile`: a program has a part of a file for itself, or shares it (`file_locks.json`). Who may do what is in [`file_locks`](carrick_nt_user::file_locks). Here are the calls, and
//! when a lock goes.
//!
//! **Nobody can wait for a lock yet.** Whoever doesn't say "at once" gets what is free, and hears that the rest isn't written.
//!
//! **A lock never outlives its open.** A close takes the open out of the file first, and then all of its locks out of the table. Whoever puts one in looks afterwards whether the open is still there, and
//! takes it out again if not. So one of the two takes it out, whoever comes first.
use super::*;
use crate::{door::read_stack, open_names::List, threads::ThreadNr};
use carrick_mem::Vacant;
use carrick_nt_user::file_locks::{
    Block, BlockKey, FileLocks, Holds, Lock, NextBlock, Part, TheProgram, Uses, Whose,
};
use carrick_sync::MayAllocate;

type Blocks<S> = List<BlockKey, Block, S>;
type Room<S> = Vacant<BlockKey, Block, S>;
/// The locks of a container.
pub(crate) struct LocksOf<S: Sys>(FileLocks<Blocks<S>>);
impl<S: Sys> LocksOf<S> {
    pub(crate) fn none() -> Self {
        LocksOf(FileLocks::none(List::new()))
    }
    /// Nobody has one.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
impl<S: Sys> Law for LocksOf<S> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> File<S> {
    /// For whom the locks of this file are asked. `None` once the last handle has gone.
    pub(super) fn whose<H: Level>(&self, at: &mut At<'_, H>, me: &NtThread<S>) -> Option<Whose> {
        self.whose_is(at, me.process.number)
    }
    fn whose_is<H: Level>(&self, at: &mut At<'_, H>, program: ThreadNr) -> Option<Whose> {
        let open = self.open(at)?;
        let program = TheProgram(program.id());
        Some(Whose { open, program })
    }
    /// Whether nobody has these bytes locked for himself.
    pub(super) fn may<H: Level>(
        &self,
        at: &mut At<'_, H>,
        part: Option<Part>,
        by: (Option<Whose>, Uses),
    ) -> Result<(), NtStatus> {
        let file = the_file(self.node.id());
        (self.session.locks).with(at, |all, _| all.0.may(file, part, by))
    }
    /// It's locked for this program as long as it has a handle.
    #[inline(never)]
    pub(super) fn locks<H: MayAllocate>(
        &self,
        at: &mut At<'_, H>,
        program: ThreadNr,
        (part, holds): (Part, Holds),
    ) -> Result<(), Early> {
        let file = the_file(self.node.id());
        let closed = NtStatus::STATUS_INVALID_HANDLE;
        let whose = self.whose_is(at, program).ok_or(closed)?;
        #[cfg(test)]
        tests::closes(self, &mut at.lend());
        let mut room: Option<Room<S>> = Some(Vacant::new(at)?);
        let lock = Lock { part, holds, whose };
        (self.session.locks).with(at, |all, _| all.0.comes(file, lock, &mut room))?;
        if self.open(at).is_none() && !wrong!(ALockComesBehindTheClose) {
            self.unlocks_all(at, Leaves::TheOpen(whose.open));
            return Err(closed.into());
        }
        Ok(())
    }
    /// It doesn't need this part any more.
    #[inline(never)]
    fn unlocks<H: Level>(
        &self,
        at: &mut At<'_, H>,
        program: ThreadNr,
        part: Part,
    ) -> Result<(), NtStatus> {
        let none = NtStatus::STATUS_RANGE_NOT_LOCKED;
        let whose = self.whose_is(at, program).ok_or(none)?;
        let file = the_file(self.node.id());
        // A block that nobody needs goes after the hold.
        let mut gone = None;
        (self.session.locks).with(at, |all, _| all.0.goes(file, part, whose, &mut gone))
    }
    /// All that somebody has in the file. Each hold is for a few of them.
    pub(super) fn unlocks_all<H: Level>(&self, at: &mut At<'_, H>, who: Leaves) {
        if wrong!(AClosedFileStaysLocked) {
            return;
        }
        let mut next = NextBlock::of(the_file(self.node.id()));
        // What is left of a block goes after the hold.
        while let Some((then, _gone)) =
            (self.session.locks).with(at, |all, _| all.0.leaves(who, next))
        {
            next = then
        }
    }
    /// One that has a handle ends. If another program has one too, the file stays open, and this one's locks go all the same.
    pub(crate) fn its_program_ends(&self, at: &mut At<'_, Drain>, program: ThreadNr) {
        let whose = self.whose_is(at, program);
        if let Some(whose) = whose.filter(|_| !wrong!(ALockOutlivesItsProgram)) {
            self.unlocks_all(at, Leaves::TheProgram(whose))
        }
    }
}

/// What a handle is for, if somebody wants to lock it.
enum Found<S: Sys> {
    File(Ref<File<S>>),
    /// Nothing is ever in it, so anybody may have any of it.
    Nothing,
}
/// The mistakes are in the order of the recording's answers. Two at once nobody has asked about.
fn found<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, handle: u64) -> Result<Found<S>, NtStatus> {
    let its = NtHandle::from_raw(handle);
    let file = match (me.process.handles).with(&mut cx.at, |all, _| all.get(its))? {
        Object::Nothing(_) | Object::Input(None) | Object::Output(None) => {
            return Ok(Found::Nothing);
        }
        Object::Input(Some(_))
        | Object::Output(Some(_))
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => return Err(NtStatus::STATUS_INVALID_DEVICE_REQUEST),
        its @ (Object::File(_)
        | Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_)) => file_of(its)?,
    };
    if file.is_folder() {
        return Err(NtStatus::STATUS_INVALID_PARAMETER);
    }
    // The right to append isn't enough.
    let one_of = FileRights::READ.with(FileRights::WRITE);
    if !file.rights.has_one_of(one_of) && !wrong!(AnyHandleLocks) {
        return Err(NtStatus::STATUS_ACCESS_DENIED);
    }
    Ok(Found::File(file))
}
/// Where a part is, as the program has written it.
///
/// Bare: two addresses.
fn part<S: Sys>(cx: &mut Cx<'_, S>, from: u64, len: u64) -> Result<Part, Early> {
    let [from, len] = [said_place(cx, from)?, said_place(cx, len)?].map(i64::cast_unsigned);
    Ok(Part::new(from, len)?)
}

record! {
    /// The arguments behind the fourth. "The callee can ignore the upper bits" of one that is shorter.
    ///
    /// Bare: as the program has written them.
    struct More {
        block: u64,
        from: u64,
        len: u64,
        key: u64,
        at_once: u64,
        alone: u64,
    }
}
/// A program wants a part of a file.
#[inline(never)]
pub(super) fn lock<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let more: More = read_stack(cx, call.stack)?;
    let [handle, event, routine, context] = call.first;
    if [event, routine, context] != [0; 3] || low_half(more.key) != 0 {
        return Err(Early::Unwritten);
    }
    let block = probe_writable(cx, more.block, size_of::<IoStatusBlock>())?;
    let found = found(cx, me, handle)?;
    let part = part(cx, more.from, more.len)?;
    // A `BOOLEAN` has 8 bits.
    let [at_once, alone] = [more.at_once, more.alone].map(|its| its & 0xff != 0);
    let holds = if alone { Holds::Alone } else { Holds::Shared };
    if let Found::File(file) = found {
        let done = file.locks(&mut cx.at, me.process.number, (part, holds));
        done.map_err(|why| match why {
            Early::Refused(NtStatus::STATUS_LOCK_NOT_GRANTED) if !at_once => Early::Unwritten,
            other @ (Early::Refused(_) | Early::Unwritten | Early::Dying | Early::Moved) => other,
        })?
    }
    says_how(cx, block, 0)
}
/// And doesn't need it any more: its handle, its status block, two addresses, and a key on the stack.
#[inline(never)]
pub(super) fn unlock<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let key: u64 = read_stack(cx, call.stack)?;
    if low_half(key) != 0 {
        return Err(Early::Unwritten);
    }
    let [handle, block, from, len] = call.first;
    let block = probe_writable(cx, block, size_of::<IoStatusBlock>())?;
    let found = found(cx, me, handle)?;
    let part = part(cx, from, len)?;
    if let Found::File(file) = found {
        file.unlocks(&mut cx.at, me.process.number, part)?
    }
    says_how(cx, block, 0)
}
#[cfg(test)]
pub(super) mod tests;
