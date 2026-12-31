//! One thread at a time hears that a thread or the program begins or ends.
//!
//! A program's file can name functions that hear of both, and Windows calls them for one thread at a time (`one_at_a_time.json`). **Whose turn it is, a mutex
//! says that each process has from the beginning.** It's of the same kind as those that a program makes. So its owner may take it a second time, a kill ends every wait for
//! it, and whoever ends with it gives it on. Our `ntdll` takes it before the first function, and gives it on after the last one.
//! `docs/design/libraries-from-files.md` has all that can happen.
//!
//! **Nothing here needs memory** once the process is there, so no thread fails to begin or to end for want of it.
use crate::{
    budget::{Amount, NoRecord},
    door::Early,
    mutexes::{self, Session},
    nt::NtThread,
    regs::AskedRegs,
    waits::{Came, Limit, Waitable, waits},
};
use carrick_arch::Arch;
use carrick_kernel::Cx;
use carrick_mem::{Pool, Ref, Sys};
use carrick_nt_abi::NtStatus;
use carrick_sync::{At, Top};
use carrick_wire::{stop, wrong};
use core::slice;

/// For a process that isn't there yet.
pub(crate) fn new<S: Sys>(
    at: &mut At<'_, Top>,
    pool: &'static Pool<Waitable<S>>,
    session: &Session<S>,
) -> Result<Ref<Waitable<S>>, NoRecord> {
    let taken = session.takes(Amount::ONE)?;
    let its = mutexes::free(at, taken)?;
    Ok(Ref::new(at, pool, its)?)
}
/// It comes back when it's this thread's turn. If the last one ended with it, that is no error: nobody has it, so it's this one's.
pub(crate) fn take<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    if wrong!(EverybodyHearsAtOnce) {
        return Ok(());
    }
    let turn = slice::from_ref(&me.process.turn);
    match waits(cx, me.itself(), turn, Limit::Never)? {
        Came::Left(_) if wrong!(ALeftTurnIsNobodys) => {
            Err(NtStatus::STATUS_ABANDONED_WAIT_0.into())
        }
        Came::Object(_) | Came::Left(_) => Ok(()),
        Came::TimeOver => stop("a wait without a limit is over"),
    }
}
/// If it isn't this thread's, nothing happens. A program can do that with a call of its own.
pub(crate) fn give_on<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>) -> Result<(), Early> {
    if wrong!(NobodyGivesATurnOn) {
        return Ok(());
    }
    Ok(me.itself().lets_go(&mut cx.at, &me.process.turn)?)
}
