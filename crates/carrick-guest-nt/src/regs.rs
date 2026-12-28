//! Where a CPU keeps what a program says, and what it finds as it begins.
use crate::{
    exception::Exception,
    threads::{Begins, ThreadNr},
};
use carrick_arch::{Arch, UserRegs, UserVa};
use carrick_cpu_x86::{Extra, Regs};
use carrick_kernel::Cx;
use carrick_mem::{AccessError, Sys};
use carrick_nt_abi::NtStatus;
use carrick_nt_payload::Start;
use carrick_wire::{low_half, wrong};

mod told;

/// What a program has said as it called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Call {
    /// Bare: whatever the program has put there. [`NtServiceId`](carrick_nt_abi::NtServiceId) has those that mean something.
    pub number: u32,
    /// The first four arguments.
    ///
    /// Bare: only the call knows what they are. If one has 32 bits, its upper half may be anything ("x64 calling convention").
    pub first: [u64; 4],
    /// The others are on the stack, above this address: first the return address, then 32 bytes for the function itself, and then
    /// they. `None` if the stack pointer is nowhere.
    pub stack: Option<UserVa>,
}
/// Each CPU's registers say how a call looks there.
pub trait NtRegs: UserRegs {
    type Extra;
    fn call(&self) -> Call;
    /// The program goes on, and finds this.
    fn answer(&mut self, status: NtStatus);
    /// What else a call gives back, beside its status. Nobody has to write it to the program's memory, so nothing can go wrong with that.
    ///
    /// Bare: only the call knows what they are.
    fn gives(&mut self, more: [u64; 2]);
    /// The first instruction of a program, with its two arguments: the program's own entry point, and the thread's number.
    fn begins(start: Start, number: ThreadNr) -> Self;
    /// The same for a later thread. All of its registers are new.
    fn thread_begins(begins: Begins) -> Self;
    /// The first stack pointer of a stack that ends there.
    fn first_sp(end: UserVa) -> UserVa;
    /// Planted mistake: only what a new thread can't do without is new.
    #[cfg(carrick_planted)]
    fn moves(&mut self, begins: Begins);
    /// The registers that aren't among these: the thread pointer, and how it computes.
    fn begins_with(extra: &mut Self::Extra, block: UserVa);
    /// Below the program's stack pointer it writes what has happened and what was in all registers, as `carrick_nt_abi::exception` has it for
    /// this CPU. Then the program goes on at `exceptions`, with a stack pointer that says where that is. If it fails, the program is
    /// where it was.
    fn told<S: Sys>(
        cx: &mut Cx<'_, S>,
        what: &Exception,
        exceptions: UserVa,
    ) -> Result<(), AccessError>
    where
        S::A: Arch<Regs = Self, Extra = Self::Extra>;
    /// The way back: the thread has the registers that lie there. If it fails, it has those from before.
    ///
    /// Bare: two addresses, as the program has written them. The second is for what the first has no room for.
    fn goes_on<S: Sys>(cx: &mut Cx<'_, S>, context: u64, more: u64) -> Result<(), AccessError>
    where
        S::A: Arch<Regs = Self, Extra = Self::Extra>;
    /// Planted mistake: replaces this thread's GS base with the previous program's GS base.
    #[cfg(carrick_planted)]
    fn keep_last_gs(extra: &mut Self::Extra);
}

/// "Initial floating-point state" of a program for Windows ("x64 calling convention"): each exception masked, the longest significand
/// 53 bits, and rounded to the nearest. On Linux it's 0x037f, with 64 bits.
const CONTROL_WORD: u16 = 0x027f;
const LIKE_LINUX: u16 = 0x037f;
/// Each exception masked, and rounded to the nearest: the same page, "MXCSR".
const MXCSR: u32 = 0x1f80;
/// Bits 0 and 1 of XSTATE_BV: the state of x87 and of SSE is in the area. Without its bit, the CPU takes the state after a reset, and
/// not what is there (Intel SDM, volume 1, 13.8).
const X87_AND_SSE: u64 = 0b11;

/// `SYSCALL` overwrites RCX, so our `ntdll` has moved the first argument to R10.
impl NtRegs for Regs {
    type Extra = Extra;
    fn call(&self) -> Call {
        Call {
            number: low_half(self.rax),
            first: [self.r10, self.rdx, self.r8, self.r9],
            stack: UserVa::new(self.rsp),
        }
    }
    fn answer(&mut self, status: NtStatus) {
        self.rax = status.as_u32().into()
    }
    fn gives(&mut self, more: [u64; 2]) {
        [self.rdx, self.r8] = more
    }
    fn begins(start: Start, number: ThreadNr) -> Regs {
        Regs {
            rcx: start.entry.get(),
            rdx: number.id().into(),
            ..UserRegs::start(start.pc, start.sp)
        }
    }
    fn thread_begins(begins: Begins) -> Regs {
        let [rcx, rdx] = begins.words;
        Regs {
            rcx,
            rdx,
            r8: begins.number.id().into(),
            r9: begins.block.get(),
            r10: begins.lowest.get(),
            ..UserRegs::start(begins.pc, begins.sp)
        }
    }
    /// A function finds a return address, and above that 32 bytes that are its own to use ("x64 calling convention").
    fn first_sp(end: UserVa) -> UserVa {
        const AS_AFTER_A_CALL: u64 = 8 + 32;
        UserVa::new(end.get().saturating_sub(AS_AFTER_A_CALL)).unwrap_or(end)
    }
    #[cfg(carrick_planted)]
    fn moves(&mut self, begins: Begins) {
        *self = Regs {
            rbx: self.rbx,
            r12: self.r12,
            ..Self::thread_begins(begins)
        }
    }
    fn begins_with(extra: &mut Extra, block: UserVa) {
        if !wrong!(GsIsForgotten) {
            extra.gs_base = block.get()
        }
        extra.set_vectors_with(|all| {
            let like_linux = wrong!(TheProgramStartsLikeLinux);
            all.fcw = if like_linux { LIKE_LINUX } else { CONTROL_WORD };
            all.mxcsr = MXCSR;
            all.xstate_bv |= X87_AND_SSE
        })
    }
    fn told<S: Sys>(
        cx: &mut Cx<'_, S>,
        what: &Exception,
        exceptions: UserVa,
    ) -> Result<(), AccessError>
    where
        S::A: Arch<Regs = Regs, Extra = Extra>,
    {
        told::told(cx, what, exceptions)
    }
    fn goes_on<S: Sys>(cx: &mut Cx<'_, S>, context: u64, more: u64) -> Result<(), AccessError>
    where
        S::A: Arch<Regs = Regs, Extra = Extra>,
    {
        told::goes_on(cx, context, more)
    }
    #[cfg(carrick_planted)]
    fn keep_last_gs(extra: &mut Extra) {
        use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
        static LAST_GS: AtomicU64 = AtomicU64::new(0);
        let prev = LAST_GS.swap(extra.gs_base, Relaxed);
        if prev != 0 {
            extra.gs_base = prev;
        }
    }
}
