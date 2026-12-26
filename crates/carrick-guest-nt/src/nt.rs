//! What the kernel knows of NT: how a program starts, and how it ends.
use crate::{door, load, regs::NtRegs};
use carrick_arch::{Arch, UserFault};
use carrick_kernel::*;
use carrick_mem::{Pool, Pooled, Ref, Sys, as_dyn};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_nt_payload::Image;
use carrick_sync::{Alerts, At, Drain, Law, Level, Locked, ObjectL, Top};
use carrick_wire::{End, How, PersonalityName, StartError, wrong};
use core::fmt::Write;

/// Its name in a kernel file and in a launch.
pub const NT: PersonalityName = PersonalityName::of(b"nt");

/// For one kernel.
pub struct Nt<S: Sys> {
    threads: Pool<NtThread<S>>,
    processes: Pool<NtProcess<S>>,
}
impl<S: Sys> Default for Nt<S> {
    fn default() -> Self {
        Nt {
            threads: Pool::new::<S>(),
            processes: Pool::new::<S>(),
        }
    }
}
impl<S: Sys> Personality<S> for Nt<S>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    fn name(&self) -> PersonalityName {
        NT
    }
    /// The payload is looked at here once, so that a bad one never gets a thread, and again as it's loaded.
    fn admit(
        &'static self,
        at: &mut At<'_, Top>,
        what: &Launch<S>,
    ) -> Result<Roles<S>, StartError> {
        Image::read(&what.payload).ok_or(StartError::BadProgram)?;
        let handles = Locked::new(Handles(what.stdio.clone()));
        let process = Ref::new(at, &self.processes, NtProcess { handles })?;
        let thread = NtThread {
            process: process.clone(),
        };
        let thread = Ref::new(at, &self.threads, thread)?;
        Ok(Roles {
            process: as_dyn!(process, dyn ProcessRole<S>),
            thread: as_dyn!(thread, dyn ThreadRole<S>),
        })
    }
    /// Nothing of its own waits.
    fn audit(&self, _: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        Ok(())
    }
}

pub(crate) struct NtThread<S: Sys> {
    pub(crate) process: Ref<NtProcess<S>>,
}
impl<S: Sys> Pooled for NtThread<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> ThreadRole<S> for NtThread<S>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    fn load(&self, cx: &mut Cx<'_, S>, what: &Launch<S>) -> Result<(), StartError> {
        load::load(cx, what)
    }
    fn syscall(&self, cx: &mut Cx<'_, S>, _: u16) {
        door::enter(cx, self)
    }
    /// On Windows the program could hear of it. Nothing here tells it, so each of these ends it, with the exception's code.
    fn trouble(&self, cx: &mut Cx<'_, S>, t: Trouble) {
        let mut code = code(t).as_u32();
        if wrong!(AFaultHasNoCode) {
            code = 0
        }
        let how = How::Faulted;
        cx.end_process(End { how, code })
    }
    /// Nobody posts one.
    fn attention(&self, _: &mut Cx<'_, S>, _: Alerts) {}
    fn ending(&self, _: &mut Exiting<'_, S>) {}
}
/// The exception's code, as the list of NTSTATUS values has it.
///
/// Only `Trouble::Memory` -> `STATUS_ACCESS_VIOLATION` has been asked of real Windows Server 2025
/// (`tests/oracle/receipts/faults.json`, reading address 0). Every other branch below —
/// `PastTheEnd` and all `UserFault` variants — is our guess from the NTSTATUS list and has not yet
/// been checked against real Windows.
fn code(t: Trouble) -> NtStatus {
    let fault = match t {
        // Confirmed against real Windows Server 2025 (`faults.json`) for reading address 0.
        Trouble::Memory { .. } => return NtStatus::STATUS_ACCESS_VIOLATION,
        // Guess: not yet asked of real Windows.
        Trouble::PastTheEnd { .. } => return NtStatus::STATUS_IN_PAGE_ERROR,
        Trouble::Cpu(fault) => fault,
    };
    // All CPU fault codes below are guesses from the NTSTATUS list, not yet asked of real Windows.
    match fault {
        UserFault::Undefined | UserFault::ReadsId(_) => NtStatus::STATUS_ILLEGAL_INSTRUCTION,
        UserFault::Breakpoint => NtStatus::STATUS_BREAKPOINT,
        UserFault::Step => NtStatus::STATUS_SINGLE_STEP,
        // The CPU says the same if the result has no room, and NT has another code for that.
        UserFault::Divide => NtStatus::STATUS_INTEGER_DIVIDE_BY_ZERO,
        // NT has a code for each kind, and the core doesn't say which it was.
        UserFault::Float => NtStatus::STATUS_FLOAT_INVALID_OPERATION,
        // So is `int 0x29`, with which a program says that it's broken. NT has another code for that one, and the core doesn't say
        // which interrupt it was.
        UserFault::GeneralProtection | UserFault::Stack | UserFault::OutOfReach { .. } => {
            NtStatus::STATUS_ACCESS_VIOLATION
        }
        UserFault::Unaligned { .. } => NtStatus::STATUS_DATATYPE_MISALIGNMENT,
    }
}

pub(crate) struct NtProcess<S: Sys> {
    handles: Locked<Handles<S>, ObjectL, S>,
}
/// Input, output and error, until the process ends. No call opens or closes a handle yet, so these three are all.
struct Handles<S: Sys>([Option<Ref<Stream<S>>>; 3]);
impl<S: Sys> Law for Handles<S> {
    /// Nobody waits for one.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> NtProcess<S> {
    /// `Ok(None)` is an output that nobody wants.
    pub(crate) fn output(
        &self,
        at: &mut At<'_, Top>,
        handle: NtHandle,
    ) -> Result<Option<Ref<Stream<S>>>, NtStatus> {
        self.handles.with(at, |Handles([_, out, error]), _| {
            Ok(match handle {
                NtHandle::FIRST_OUTPUT => out.clone(),
                NtHandle::FIRST_ERROR => error.clone(),
                _ if wrong!(EveryHandleIsTheOutput) => out.clone(),
                // Real Windows Server 2025 returns `STATUS_ACCESS_DENIED` when writing to the input handle
                // (`write_edges.json`, `write_to_pipes.json`).
                NtHandle::FIRST_INPUT => return Err(NtStatus::STATUS_ACCESS_DENIED),
                _ => return Err(NtStatus::STATUS_INVALID_HANDLE),
            })
        })
    }
}
impl<S: Sys> Pooled for NtProcess<S> {
    fn last(&mut self, _: &mut At<'_, Drain>) {}
}
impl<S: Sys> ProcessRole<S> for NtProcess<S> {
    fn ending(&self, last: &mut LastOut<'_, S>, _: End) {
        let none = Handles([const { None }; 3]);
        let its = self
            .handles
            .with(&mut last.at(), |its, _| core::mem::replace(its, none));
        if wrong!(AHandleIsKept) {
            #[expect(clippy::mem_forget, reason = "that's the mistake")]
            core::mem::forget(its);
            return;
        }
        drop(its)
    }
    /// It can't be asked, only killed. NT would start a new thread in the process for it, and no process has a second one yet.
    fn ask(&self, _: &mut At<'_, Top>, _: Ask) {}
    fn oom_weight(&self) -> u8 {
        1
    }
    fn audit(&self, _: &mut AllIdle<'_, S>) -> Result<(), Finding> {
        Ok(())
    }
    fn describe(&self, out: &mut StallReport) {
        // A report that is full has no room to say so.
        let (Ok(()) | Err(_)) = out.write_str("an NT process");
    }
}
