//! What the kernel knows of NT: how a program starts, and how it ends.
use crate::{door, exception, handlers::Handlers, load, regs::NtRegs};
use carrick_arch::{Arch, UserVa};
use carrick_kernel::*;
use carrick_mem::{Pool, Pooled, Ref, Sys, as_dyn};
use carrick_nt_abi::{NtHandle, NtStatus};
use carrick_nt_payload::Image;
use carrick_sync::{Alerts, At, Drain, Law, Level, Locked, ObjectL, Top};
use carrick_wire::{End, PersonalityName, StartError, wrong};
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
        let image = Image::read(&what.payload).ok_or(StartError::BadProgram)?;
        let handles = Locked::new(Handles(what.stdio.clone()));
        let process = NtProcess {
            handles,
            handlers: Locked::new(Handlers::none()),
            exceptions: image.start().exceptions,
        };
        let process = Ref::new(at, &self.processes, process)?;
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
    /// The program hears of it, and it decides.
    fn trouble(&self, cx: &mut Cx<'_, S>, t: Trouble) {
        exception::tell(cx, t, self.process.exceptions)
    }
    /// Nobody posts one.
    fn attention(&self, _: &mut Cx<'_, S>, _: Alerts) {}
    fn ending(&self, _: &mut Exiting<'_, S>) {}
}
/// So many handlers of an ended process go before others get a turn.
const IN_ONE_STRETCH: usize = 64;
pub(crate) struct NtProcess<S: Sys> {
    handles: Locked<Handles<S>, ObjectL, S>,
    pub(crate) handlers: Locked<Handlers<S>, ObjectL, S>,
    /// Where its threads go on after a failed instruction: in our `ntdll`.
    exceptions: UserVa,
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
        drop(its);
        let its = (self.handlers).with(&mut last.at(), |its, _| {
            core::mem::replace(its, Handlers::none())
        });
        for (nth, _) in its.apart().enumerate() {
            if nth % IN_ONE_STRETCH == IN_ONE_STRETCH - 1 {
                last.pauses()
            }
        }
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
