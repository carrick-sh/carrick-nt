//! When a program began and ended, and how long it has had a CPU.
//!
//! The object of the program has it, and so whoever has a handle can ask, also when nothing else of the program is there any more.
use carrick_kernel::{Kernel, Usage};
use carrick_mem::Sys;
use carrick_nt_abi::ProgramTimes;
use carrick_wire::{WallTime, wrong};
use core::time::Duration;

pub(crate) struct Life<S: Sys> {
    /// It knows how long a tick is.
    kernel: &'static Kernel<S>,
    began: WallTime,
    over: Option<ProgramTimes>,
}
impl<S: Sys> Life<S> {
    pub(crate) fn new(kernel: &'static Kernel<S>) -> Self {
        Life {
            kernel,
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
    pub(crate) fn ends(&mut self, used: Usage) {
        self.over = Some(ProgramTimes {
            ended: since_1601(self.kernel.now().wall),
            ..self.with(used)
        })
    }
    fn with(&self, used: Usage) -> ProgramTimes {
        let [mut kernel, mut user] =
            [used.time.kernel, used.time.program].map(|its| units(self.kernel.time_of(its)));
        if wrong!(TheKernelsTimeIsThePrograms) {
            core::mem::swap(&mut kernel, &mut user)
        }
        ProgramTimes {
            began: since_1601(self.began),
            ended: 0,
            kernel,
            user,
        }
    }
}
/// In units of 100 ns since 1601, as NT counts.
///
/// Bare: as a program reads it.
pub(crate) fn since_1601(time: WallTime) -> u64 {
    const TO_1970: i64 = 116_444_736_000_000_000;
    let since = time.0.div_euclid(100).saturating_add(TO_1970);
    u64::try_from(since).unwrap_or(0)
}
/// Bare: units of 100 ns, as a program reads them.
fn units(of: Duration) -> u64 {
    u64::try_from(of.as_nanos() / 100).unwrap_or(u64::MAX)
}
#[cfg(test)]
mod tests;
