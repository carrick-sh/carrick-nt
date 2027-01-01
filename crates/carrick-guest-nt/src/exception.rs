//! What a program hears when one of its instructions fails.
//!
//! The kernel does two things for it. It writes what has happened below the program's stack pointer, and lets the program go on in our
//! `ntdll`. And it lets a thread go on with registers that the program has chosen. Who is asked in between, and in which order, is no
//! business of the kernel's. `handlers` has the lists that a program makes for this, but it only keeps them, and our `ntdll` asks.
use crate::{
    door::{Early, not_copied, out_of_memory},
    memory::{self, Touched},
    nt::NtThread,
    regs::NtRegs,
    threads::Ending,
};
use carrick_arch::{Access, Arch, UserFault, UserVa};
use carrick_kernel::{Cx, Trouble};
use carrick_mem::{AccessError, MapError, Sys};
use carrick_nt_abi::{Fails, NtStatus, exception::ExceptionRecord};
use carrick_wire::{End, How, low_half, wrong};

/// Where the program is, as seen from the instruction that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Still at it.
    At,
    /// It was made to stop there, and the CPU may be behind it already.
    ForADebugger,
    /// At the next one, because it does one at a time.
    AfterAStep,
}
/// One failed instruction, in NT's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exception {
    pub code: NtStatus,
    /// What more there is to say. The first `None` ends them.
    ///
    /// Bare: they mean something else for each code.
    pub arguments: [Option<u64>; 3],
    pub stopped: Stopped,
}
/// The CPU doesn't say which address it was. Real Windows says so with this one (`exceptions.json`, "read a place that no address has").
const NOBODY_KNOWS_WHERE: u64 = u64::MAX;

impl From<Trouble> for Exception {
    /// Real Windows was asked about each of these but two (`exceptions.json`): there is no file behind any memory yet that could be too
    /// short, and nobody has asked about an access that isn't aligned where a program wants to hear of that.
    ///
    /// Two are less than Windows says, because the core doesn't tell more. A division fails in two ways, and x87 and SSE fail in several.
    /// Whoever asks the program's handlers can find out, from the instruction and from the registers.
    fn from(trouble: Trouble) -> Exception {
        use NtStatus as Is;
        let touched = |at, access| [Some(kind_of(access)), Some(at), None];
        let nothing = [None; 3];
        let at = Stopped::At;
        let (code, arguments, stopped) = match trouble {
            Trouble::Memory { va, access, .. } => {
                (Is::STATUS_ACCESS_VIOLATION, touched(va.get(), access), at)
            }
            Trouble::PastTheEnd { va, access, .. } => {
                let why = Some(Is::STATUS_END_OF_FILE.as_u32().into());
                let arguments = [Some(kind_of(access)), Some(va.get()), why];
                (Is::STATUS_IN_PAGE_ERROR, arguments, at)
            }
            // A mapped file that grows by being touched. Nobody here can map one yet, so nobody has asked Windows.
            Trouble::NoRoom { va, access, .. } => {
                let why = Some(Is::STATUS_DISK_FULL.as_u32().into());
                let arguments = [Some(kind_of(access)), Some(va.get()), why];
                (Is::STATUS_IN_PAGE_ERROR, arguments, at)
            }
            Trouble::Cpu(UserFault::OutOfReach { va, access }, _) => {
                (Is::STATUS_ACCESS_VIOLATION, touched(va, access), at)
            }
            // `int 0x29` comes here too, with which a program says that it's broken. Our `ntdll` finds out that it was that.
            Trouble::Cpu(UserFault::GeneralProtection | UserFault::Stack, _) => {
                let arguments = touched(NOBODY_KNOWS_WHERE, Access::Read);
                (Is::STATUS_ACCESS_VIOLATION, arguments, at)
            }
            Trouble::Cpu(UserFault::Undefined | UserFault::ReadsId(_), _) => {
                (Is::STATUS_ILLEGAL_INSTRUCTION, nothing, at)
            }
            Trouble::Cpu(UserFault::Breakpoint, _) => {
                let arguments = [Some(0), None, None];
                (Is::STATUS_BREAKPOINT, arguments, Stopped::ForADebugger)
            }
            Trouble::Cpu(UserFault::Step, _) => {
                (Is::STATUS_SINGLE_STEP, nothing, Stopped::AfterAStep)
            }
            Trouble::Cpu(UserFault::Divide, _) => (Is::STATUS_INTEGER_DIVIDE_BY_ZERO, nothing, at),
            Trouble::Cpu(UserFault::Float, _) => (Is::STATUS_FLOAT_INVALID_OPERATION, nothing, at),
            Trouble::Cpu(UserFault::Unaligned { .. }, _) => {
                (Is::STATUS_DATATYPE_MISALIGNMENT, nothing, at)
            }
        };
        Exception {
            code,
            arguments,
            stopped,
        }
    }
}
/// The first argument of `EXCEPTION_ACCESS_VIOLATION`, after "`EXCEPTION_RECORD`".
fn kind_of(access: Access) -> u64 {
    match access {
        Access::Read => 0,
        Access::Write => 1,
        Access::Execute => 8,
    }
}
impl Exception {
    /// As the program finds it, with the address of the instruction.
    ///
    /// Bare: whatever the program had as its address.
    pub fn record(&self, address: u64) -> ExceptionRecord {
        let mut record = ExceptionRecord {
            code: self.code.as_u32(),
            flags: 0,
            before: 0,
            address,
            count: 0,
            unused: 0,
            arguments: [0; 15],
        };
        if wrong!(AFaultHasNoCode) {
            record.code = 0
        }
        for (to, some) in record.arguments.iter_mut().zip(self.arguments) {
            let Some(some) = some else { break };
            *to = some;
            record.count = record.count.saturating_add(1)
        }
        record
    }
}

/// Whether it is one that a program hears of. A guard page has its own code. If another thread has changed the page meanwhile, the instruction
/// may have it now.
pub(crate) fn hear<S: Sys>(cx: &mut Cx<'_, S>, trouble: Trouble, exceptions: UserVa)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let mut what = Exception::from(trouble);
    if let Trouble::Memory { va, access, .. } = trouble {
        match memory::touched(cx, va, access) {
            Ok(Touched::Never) => {}
            Ok(Touched::AGuard) => what.code = NtStatus::STATUS_GUARD_PAGE_VIOLATION,
            Ok(Touched::ItMayNow) | Err(MapError::Killed(_)) => return,
            Err(MapError::NoMemory | MapError::Refused) => {
                let _: Early = out_of_memory(cx);
                return;
            }
        }
    }
    tell(cx, what, exceptions)
}
/// The program goes on in our `ntdll`. If its stack has no room for what has happened, nobody can tell it, and it ends with the
/// exception's code.
fn tell<S: Sys>(cx: &mut Cx<'_, S>, what: Exception, exceptions: UserVa)
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let why = match <S::A as Arch>::Regs::told(cx, &what, exceptions) {
        Ok(()) => return,
        Err(why) => why,
    };
    match why {
        AccessError::Killed(_) => {}
        AccessError::NoMemory => {
            let _: Early = out_of_memory(cx);
        }
        AccessError::Fault { .. } => {
            let mut code = what.code;
            if wrong!(ALostStackHidesTheReason) {
                code = NtStatus::STATUS_ACCESS_VIOLATION
            }
            ends(cx, code)
        }
    }
}
fn ends<S: Sys>(cx: &mut Cx<'_, S>, code: NtStatus) {
    let (how, code) = (How::Faulted, code.as_u32());
    cx.end_process(End { how, code })
}

/// `GoesOn`: the thread has other registers now, and no answer. Any value may be in them. What a CPU would refuse is left out, and the
/// rest is the program's own trouble.
///
/// Bare: two addresses, as the program has written them.
pub(crate) fn goes_on<S: Sys>(cx: &mut Cx<'_, S>, first: [u64; 4]) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [context, more, ..] = first;
    let done = <S::A as Arch>::Regs::goes_on(cx, context, more);
    done.map_err(|why| not_copied(cx, why))?;
    Err(Early::Moved)
}
/// `NobodyTookIt`: as if the kernel had never told anybody. A program that is ending has its code already, and keeps it if nobody takes an
/// exception on its way out (`end_edges-crashes.json`). If the program says that it's broken, that counts: a 0 would hide it from whoever has
/// started the program. Nobody has asked Windows about the second yet.
///
/// Bare: a status and why, as the program has written them.
pub(crate) fn nobody_took_it<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    first: [u64; 4],
) -> Early {
    let [code, why, ..] = first.map(low_half);
    let mut why = Fails::of(why);
    if wrong!(AnEndHidesABrokenProgram) {
        why = Fails::NobodyTookIt
    }
    let Ending(its) = me.process.ending(&mut cx.at);
    if let Some(its) = its
        && why == Fails::NobodyTookIt
        && !wrong!(AMistakeAtTheEndCounts)
    {
        let (how, code) = (How::Exited, its.as_u32());
        cx.end_process(End { how, code });
        return Early::Dying;
    }
    ends(cx, NtStatus::from_raw(code));
    Early::Dying
}
