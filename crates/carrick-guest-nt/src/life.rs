//! When a program or a thread began and ended, and how long it has had a CPU.
//!
//! The object of each has it, and so whoever has a handle can ask, also when nothing else of it is there any more.
use carrick_kernel::{Kernel, Process, Thread, Usage, Used};
use carrick_mem::{Ref, Sys};
use carrick_nt_abi::{FileTime, NtStatus, ProgramTimes, ThreadTimes};
use carrick_sync::{At, Law, Level};
use carrick_wire::{Ticks, WallTime, wrong};
use core::time::Duration;

pub(crate) struct Life<S: Sys> {
    /// It knows how long a tick is.
    kernel: &'static Kernel<S>,
    /// For whoever has a handle of the program and ends it, or asks what it has used. It has this object too, so at its end this goes.
    process: Option<Ref<Process<S>>>,
    began: WallTime,
    over: Option<ProgramTimes>,
}
impl<S: Sys> Life<S> {
    pub(crate) fn new(kernel: &'static Kernel<S>, process: Ref<Process<S>>) -> Self {
        Life {
            kernel,
            process: Some(process),
            began: kernel.now().wall,
            over: None,
        }
    }
    /// The program has used so much until now, unless it's over. After that, nothing changes any more.
    pub(crate) fn times(&self, until_now: Usage) -> ProgramTimes {
        match self.over {
            Some(its) if !wrong!(AnEndedProgramRunsOn) => its,
            Some(_) | None => self.with(until_now),
        }
    }
    /// `None` after its end.
    pub(crate) fn runs(&self) -> Option<Ref<Process<S>>> {
        self.process.clone()
    }
    /// What it gives back goes after the hold.
    #[must_use = "it's dropped after the hold"]
    pub(crate) fn ends(&mut self, used: Usage) -> Option<Ref<Process<S>>> {
        self.over = Some(ProgramTimes {
            ended: since_1601(self.kernel.now().wall),
            ..self.with(used)
        });
        if wrong!(AProgramKeepsItself) {
            return None;
        }
        self.process.take()
    }
    fn with(&self, used: Usage) -> ProgramTimes {
        so_far(self.kernel, self.began, used.time)
    }
}
/// For whoever still runs.
fn so_far<S: Sys>(all: &Kernel<S>, began: WallTime, used: Used) -> ProgramTimes {
    let [mut kernel, mut user] = [used.kernel, used.program].map(|its| units(all.time_of(its)));
    if wrong!(TheKernelsTimeIsThePrograms) {
        core::mem::swap(&mut kernel, &mut user)
    }
    ProgramTimes {
        began: since_1601(began),
        ended: 0,
        kernel,
        user,
    }
}
/// The same for one thread. How long it has had a CPU is counted before the hold, because that takes a lock of the scheduler's. **So the thread at its end may have
/// counted before somebody who has already told more.** Then what was told counts, and nobody hears a smaller number after a larger one.
pub(crate) enum ThreadLife<S: Sys> {
    /// Nobody has a handle of it yet, or its program has never loaded.
    NotYet,
    Runs {
        /// It knows how long a tick is.
        kernel: &'static Kernel<S>,
        /// It has this object too, so at its end this goes.
        thread: Ref<Thread<S>>,
        began: WallTime,
        /// The most that anybody has heard.
        told: Used,
    },
    /// It stays so.
    Over(ThreadTimes),
}
impl<S: Sys> Law for ThreadLife<S> {
    /// Nobody waits for it.
    fn settle<L: Level>(&mut self, _: &mut At<'_, L>) {}
}
impl<S: Sys> ThreadLife<S> {
    pub(crate) fn of(kernel: &'static Kernel<S>, thread: Ref<Thread<S>>) -> Self {
        ThreadLife::Runs {
            kernel,
            thread,
            began: kernel.now().wall,
            told: Used {
                program: Ticks(0),
                kernel: Ticks(0),
            },
        }
    }
    /// Whom to ask how long it has had a CPU. `None` after its end.
    pub(crate) fn runs(&self) -> Option<Ref<Thread<S>>> {
        match self {
            ThreadLife::Runs { thread, .. } => Some(thread.clone()),
            ThreadLife::NotYet | ThreadLife::Over(_) => None,
        }
    }
    /// It has had a CPU for so long until now, unless it's over. `None` says that somebody has just found it over.
    pub(crate) fn times(&mut self, until_now: Option<Usage>) -> Result<ThreadTimes, NtStatus> {
        match self {
            ThreadLife::NotYet => Err(NtStatus::STATUS_INVALID_HANDLE),
            ThreadLife::Over(its) => Ok(*its),
            ThreadLife::Runs {
                kernel,
                began,
                told,
                ..
            } => {
                let used = until_now.map_or(*told, |its| its.time);
                if wrong!(AnEndTakesTimeBack) {
                    *told = used
                }
                *told = Used {
                    program: used.program.max(told.program),
                    kernel: used.kernel.max(told.kernel),
                };
                Ok(ThreadTimes {
                    times: so_far(kernel, *began, *told),
                    cycles: told.program.0.saturating_add(told.kernel.0),
                })
            }
        }
    }
    /// The thread says so itself, and has a CPU for only a moment more. What it gives back goes after the hold.
    #[must_use = "it's dropped after the hold"]
    pub(crate) fn ends(&mut self, used: Option<Usage>) -> ThreadLife<S> {
        let ThreadLife::Runs { kernel, .. } = self else {
            return ThreadLife::NotYet;
        };
        let ended = since_1601(kernel.now().wall);
        match self.times(used) {
            Ok(mut its) => {
                its.times.ended = if wrong!(AnEndedThreadStillRuns) {
                    0
                } else {
                    ended
                };
                core::mem::replace(self, ThreadLife::Over(its))
            }
            Err(_) => ThreadLife::NotYet,
        }
    }
}
/// Bare: units of 100 ns, from 1601 on.
const TO_1970: i64 = 116_444_736_000_000_000;
/// In units of 100 ns since 1601, as NT counts.
///
/// Bare: as a program reads it.
pub(crate) fn since_1601(time: WallTime) -> u64 {
    let since = time.0.div_euclid(100).saturating_add(TO_1970);
    u64::try_from(since).unwrap_or(0)
}
/// The other way round. What is too far away for our clock becomes the last time that it has.
pub(crate) fn from_1601(FileTime(time): FileTime) -> WallTime {
    WallTime(time.saturating_sub(TO_1970).saturating_mul(100))
}
/// Bare: units of 100 ns, as a program reads them.
fn units(of: Duration) -> u64 {
    u64::try_from(of.as_nanos() / 100).unwrap_or(u64::MAX)
}
#[cfg(test)]
mod tests;
