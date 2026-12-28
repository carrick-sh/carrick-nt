//! Clean-room x86_64 Windows console fixture asking what a program can do to
//! another thread's registers while that thread is suspended. A Go program does
//! this to make a goroutine give way that never calls anything.
//!
//! Conforms strictly to AGENTS.md clean-room rules:
//! - Freestanding Rust (`#![no_std]`, `#![no_main]`).
//! - No proprietary Microsoft SDK or MSVC runtime dependencies.
//! - Depends solely on `windows-sys` (MIT-licensed metadata).
//! - Every function is a documented one, called through its public signature.
//!
//! Each line of output is `question: answer`. The program says what it saw and
//! never whether that is right: the recording from Windows is the answer.
//!
//! No answer depends on how fast anything is. A thread that is asked about is in a
//! loop that nothing but this program ends, and it says so once it's there.
//!
//! `thread_stops.exe wait` asks about a thread that is in a wait. Windows has no
//! documented way to say that a thread is there, so it gets `SETTLE` milliseconds.
//!
//! `thread_stops.exe vectors` asks what a change does to the upper halves of the long
//! vector registers. Only that one needs a CPU that has them (AVX), and it says so
//! and ends with 4 if there are none.
//!
//! If something doesn't come in `LIMIT` milliseconds, the last line says what, and
//! the exit code is 3.
#![no_std]
#![no_main]

use core::arch::x86_64::__cpuid;
use core::arch::{asm, global_asm};
use core::ffi::c_void;
use core::fmt::{Display, Formatter, Write};
use core::panic::PanicInfo;
use core::ptr::{addr_of, addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, HANDLE,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::{
    GetThreadContext, SetThreadContext, CONTEXT, CONTEXT_ALL_AMD64, CONTEXT_CONTROL_AMD64,
    CONTEXT_DEBUG_REGISTERS_AMD64, CONTEXT_FLOATING_POINT_AMD64, CONTEXT_INTEGER_AMD64,
    CONTEXT_SEGMENTS_AMD64,
};
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateThread, ExitProcess, ExitThread, GetCurrentProcess, GetCurrentThread,
    GetExitCodeThread, ResumeThread, SetEvent, Sleep, SuspendThread, WaitForSingleObject,
    CREATE_SUSPENDED,
};

/// How long another thread gets to reach its wait.
const SETTLE: u32 = 200;
/// How long anything may take that has to come. No question lasts that long.
const LIMIT: u32 = 30_000;
/// The last error before a call that is asked for it.
const OLD_ERROR: u32 = 777;
/// "AMD64", and nothing else is named.
const NO_PART: u32 = 0x10_0000;

/// One line of output, written with one call.
struct Line {
    bytes: [u8; 256],
    len: usize,
}
impl Write for Line {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for &byte in text.as_bytes() {
            if self.len < self.bytes.len() {
                self.bytes[self.len] = byte;
                self.len += 1;
            }
        }
        Ok(())
    }
}
macro_rules! say {
    ($($text:tt)*) => {{
        let mut line = Line { bytes: [0; 256], len: 0 };
        let _ = write!(line, $($text)*);
        let _ = line.write_str("\r\n");
        let mut written = 0u32;
        WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            line.bytes.as_ptr(),
            line.len as u32,
            &mut written,
            null_mut(),
        );
    }};
}
macro_rules! after {
    ($call:expr) => {{
        SetLastError(OLD_ERROR);
        let said = $call;
        (said, GetLastError())
    }};
}

/// Says what didn't come, and ends the program.
unsafe fn give_up(what: &str) -> ! {
    say!("no end: {}", what);
    ExitProcess(3);
}
unsafe fn until(said: &AtomicU32) {
    for _ in 0..LIMIT {
        if said.load(SeqCst) != 0 {
            return;
        }
        Sleep(1);
    }
    give_up("a thread doesn't say that it's there")
}
unsafe fn ended(thread: HANDLE) -> u32 {
    if WaitForSingleObject(thread, LIMIT) != WAIT_OBJECT_0 {
        give_up("a thread")
    }
    let mut code = 0u32;
    GetExitCodeThread(thread, &mut code);
    CloseHandle(thread);
    code
}

// ---- the thread that is asked ------------------------------------------------

/// Each general register has its own number, which is also its place in a `CONTEXT`.
const NAMES: [&str; 16] = [
    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
    "r14", "r15",
];
const RSP: usize = 4;
/// What `spins` puts into the general register with this number.
const fn general(nr: usize) -> u64 {
    0x0101_0101_0101_0101 * (nr as u64 + 1)
}
/// The same for a vector register. Its upper half is another one than its lower.
const fn vector(nr: usize) -> [u64; 4] {
    let one = 0x1010_1010_1010_1010 + nr as u64;
    [one, one + 0x100, one + 0x200, one + 0x300]
}
#[repr(C, align(32))]
struct Vectors([[u64; 4]; 16]);
#[no_mangle]
static VECTORS: Vectors = {
    let mut all = [[0; 4]; 16];
    let mut nr = 0;
    while nr < 16 {
        all[nr] = vector(nr);
        nr += 1;
    }
    Vectors(all)
};
/// What `lands` found.
#[repr(C, align(32))]
struct Landed {
    vectors: [[u64; 4]; 16],
    general: [u64; 16],
    flags: u64,
}
#[no_mangle]
static mut LANDED: Landed = Landed {
    vectors: [[0; 4]; 16],
    general: [0; 16],
    flags: 0,
};
/// 1 if `spins` and `lands` use the long vector registers. Else they touch the lower halves only, with
/// instructions that every CPU has.
#[no_mangle]
static LONG: AtomicU32 = AtomicU32::new(0);
/// `spins` is in its loop.
#[no_mangle]
static SPINS: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static HAS_LANDED: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static EXITS: unsafe extern "system" fn(u32) -> ! = ExitThread;

global_asm!(
    // It never calls anything. Its loop ends if somebody changes `rax`.
    ".globl spins",
    "spins:",
    "cmp dword ptr [rip + LONG], 0",
    "jne 2f",
    ".irp nr, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15",
    "movups xmm\\nr, [rip + VECTORS + 32 * \\nr]",
    ".endr",
    "jmp 3f",
    "2:",
    ".irp nr, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15",
    "vmovups ymm\\nr, [rip + VECTORS + 32 * \\nr]",
    ".endr",
    "3:",
    "movabs rax, 0x0101010101010101",
    "movabs rcx, 0x0202020202020202",
    "movabs rdx, 0x0303030303030303",
    "movabs rbx, 0x0404040404040404",
    "movabs rbp, 0x0606060606060606",
    "movabs rsi, 0x0707070707070707",
    "movabs rdi, 0x0808080808080808",
    "movabs r8, 0x0909090909090909",
    "movabs r9, 0x0a0a0a0a0a0a0a0a",
    "movabs r10, 0x0b0b0b0b0b0b0b0b",
    "movabs r11, 0x0c0c0c0c0c0c0c0c",
    "movabs r12, 0x0d0d0d0d0d0d0d0d",
    "movabs r13, 0x0e0e0e0e0e0e0e0e",
    "movabs r14, 0x0f0f0f0f0f0f0f0f",
    "movabs r15, 0x1010101010101010",
    "mov dword ptr [rip + SPINS], 1",
    ".globl spins_from",
    "spins_from:",
    "cmp eax, 0x01010101",
    "je spins_from",
    // A set `rip` comes here too, with whatever is in the registers by then.
    ".globl lands",
    "lands:",
    "mov [rip + LANDED + 512], rax",
    "mov [rip + LANDED + 520], rcx",
    "mov [rip + LANDED + 528], rdx",
    "mov [rip + LANDED + 536], rbx",
    "mov [rip + LANDED + 544], rsp",
    "mov [rip + LANDED + 552], rbp",
    "mov [rip + LANDED + 560], rsi",
    "mov [rip + LANDED + 568], rdi",
    "mov [rip + LANDED + 576], r8",
    "mov [rip + LANDED + 584], r9",
    "mov [rip + LANDED + 592], r10",
    "mov [rip + LANDED + 600], r11",
    "mov [rip + LANDED + 608], r12",
    "mov [rip + LANDED + 616], r13",
    "mov [rip + LANDED + 624], r14",
    "mov [rip + LANDED + 632], r15",
    "pushfq",
    "pop qword ptr [rip + LANDED + 640]",
    "cld",
    "cmp dword ptr [rip + LONG], 0",
    "jne 2f",
    ".irp nr, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15",
    "movups [rip + LANDED + 32 * \\nr], xmm\\nr",
    ".endr",
    "jmp 3f",
    "2:",
    ".irp nr, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15",
    "vmovups [rip + LANDED + 32 * \\nr], ymm\\nr",
    ".endr",
    "vzeroupper",
    "3:",
    "mov dword ptr [rip + HAS_LANDED], 1",
    "and rsp, -16",
    "sub rsp, 32",
    "mov ecx, 42",
    "call qword ptr [rip + EXITS]",
    "int3",
);
const _: () = {
    assert!(core::mem::offset_of!(Landed, general) == 512);
    assert!(core::mem::offset_of!(Landed, flags) == 640);
};
extern "system" {
    fn spins(_: *mut c_void) -> u32;
    fn spins_from();
    fn lands();
}

unsafe fn begins(run: unsafe extern "system" fn(*mut c_void) -> u32, flags: u32) -> HANDLE {
    CreateThread(null(), 0, Some(run), null(), flags, null_mut())
}
/// One that is in its loop.
unsafe fn spinning() -> HANDLE {
    SPINS.store(0, SeqCst);
    HAS_LANDED.store(0, SeqCst);
    let thread = begins(spins, 0);
    until(&SPINS);
    thread
}

/// Which registers aren't as `spins` has set them.
struct Changed;
impl Display for Changed {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let its = unsafe { &*addr_of!(LANDED) };
        let mut none = true;
        for (nr, (&is, name)) in its.general.iter().zip(NAMES).enumerate() {
            if nr != RSP && is != general(nr) {
                none = false;
                write!(f, " {} {:#x}", name, is)?;
            }
        }
        for (nr, is) in its.vectors.iter().enumerate() {
            let was = vector(nr);
            if is[..2] != was[..2] {
                none = false;
                write!(f, " xmm{} {:#x} {:#x}", nr, is[0], is[1])?;
            }
            if LONG.load(SeqCst) != 0 && is[2..] != was[2..] {
                none = false;
                write!(f, " upper half of ymm{} {:#x} {:#x}", nr, is[2], is[3])?;
            }
        }
        if none {
            f.write_str(" nothing")?
        }
        Ok(())
    }
}

// ---- its registers -----------------------------------------------------------

/// Windows wants it aligned to 16 bytes. There is room behind it for one that isn't.
#[repr(C, align(16))]
struct Registers(CONTEXT, [u64; 2]);
const LEN: usize = size_of::<CONTEXT>();
impl Registers {
    const fn none() -> Registers {
        Registers(unsafe { core::mem::zeroed() }, [0; 2])
    }
    fn bytes(&self) -> &[u8; LEN] {
        unsafe { &*addr_of!(self.0).cast() }
    }
    unsafe fn filled(&mut self, with: u8, flags: u32) {
        addr_of_mut!(self.0).write_bytes(with, 1);
        self.0.ContextFlags = flags;
    }
}
static mut ONE: Registers = Registers::none();
static mut OTHER: Registers = Registers::none();
unsafe fn one() -> &'static mut Registers {
    &mut *addr_of_mut!(ONE)
}
unsafe fn get(thread: HANDLE, flags: u32) -> &'static mut CONTEXT {
    let its = one();
    its.filled(0, flags);
    GetThreadContext(thread, &mut its.0);
    &mut its.0
}

/// Which bytes of the program's record somebody has written. It has been asked twice, and
/// between that every other byte was different.
struct Written<'a>(&'a [u8; LEN], &'a [u8; LEN]);
impl Display for Written<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        let same = |at: usize| at < LEN && self.0[at] == self.1[at];
        let mut from = None;
        let mut none = true;
        for at in 0..=LEN {
            match (same(at), from) {
                (true, None) => from = Some(at),
                (false, Some(begin)) => {
                    none = false;
                    write!(f, " {:#x}..{:#x}", begin, at)?;
                    from = None
                }
                _ => {}
            }
        }
        if none {
            f.write_str(" none")?
        }
        Ok(())
    }
}
const PARTS: [(&str, u32); 7] = [
    ("control", CONTEXT_CONTROL_AMD64),
    ("integer", CONTEXT_INTEGER_AMD64),
    ("segments", CONTEXT_SEGMENTS_AMD64),
    ("floating point", CONTEXT_FLOATING_POINT_AMD64),
    ("debug registers", CONTEXT_DEBUG_REGISTERS_AMD64),
    ("all", CONTEXT_ALL_AMD64),
    ("no part", NO_PART),
];
/// What a question fills in. The flags themselves are always the same, so they count as written.
unsafe fn says_written(thread: HANDLE, what: &str, flags: u32) {
    let (one, other) = (one(), &mut *addr_of_mut!(OTHER));
    one.filled(0x55, flags);
    other.filled(0xaa, flags);
    let (yes, error) = after!(GetThreadContext(thread, &mut one.0));
    GetThreadContext(thread, &mut other.0);
    say!(
        "get {}: {} error {} flags {:#x}",
        what,
        yes,
        error,
        one.0.ContextFlags
    );
    say!("  bytes:{}", Written(one.bytes(), other.bytes()));
}

// ---- the questions -----------------------------------------------------------

unsafe fn counts() {
    let thread = spinning();
    say!(
        "suspend and resume: {} {} {}",
        SuspendThread(thread),
        ResumeThread(thread),
        SuspendThread(thread)
    );
    let its = get(thread, CONTEXT_CONTROL_AMD64);
    let within =
        |at: u64| (spins_from as *const () as u64..lands as *const () as u64).contains(&at);
    say!("  rip is in its loop: {}", within(its.Rip));
    say!("  suspend: {}", SuspendThread(thread));
    say!(
        "  resume: {} {}",
        ResumeThread(thread),
        ResumeThread(thread)
    );
    say!("  resume while it runs: {}", ResumeThread(thread));
    SuspendThread(thread);
    lands_now(thread);

    SPINS.store(0, SeqCst);
    let thread = begins(spins, CREATE_SUSPENDED);
    say!(
        "one that was created suspended: {} {} {}",
        SuspendThread(thread),
        ResumeThread(thread),
        ResumeThread(thread)
    );
    until(&SPINS);
    SuspendThread(thread);
    lands_now(thread);

    let (count, error) = after!(SuspendThread(null_mut()));
    say!("suspend null: {:#x} error {}", count, error);
    let (count, error) = after!(ResumeThread(null_mut()));
    say!("resume null: {:#x} error {}", count, error);
    let event = CreateEventW(null(), 0, 0, null());
    let (count, error) = after!(SuspendThread(event));
    say!("suspend an event: {:#x} error {}", count, error);
    CloseHandle(event);
}
/// Lets a suspended thread go, at the place where it says what is in its registers.
unsafe fn lands_now(thread: HANDLE) {
    let its = get(thread, CONTEXT_CONTROL_AMD64);
    its.Rip = lands as *const () as u64;
    SetThreadContext(thread, its);
    ResumeThread(thread);
    ended(thread);
}

unsafe fn parts() {
    let thread = spinning();
    SuspendThread(thread);
    for (what, flags) in PARTS {
        says_written(thread, what, flags);
    }
    says_written(thread, "no flags", 0);
    says_written(thread, "x86 control", 0x1_0001);
    lands_now(thread);
}

unsafe fn sets() {
    // As a Go program does it: the record is empty but for the flags, asked for, and changed in two places.
    let thread = spinning();
    SuspendThread(thread);
    let its = get(thread, CONTEXT_CONTROL_AMD64);
    its.Rip = lands as *const () as u64;
    its.Rsp -= 64;
    let stack = its.Rsp;
    let (yes, error) = after!(SetThreadContext(thread, its));
    say!("set control: {} error {}", yes, error);
    let its = get(thread, CONTEXT_CONTROL_AMD64);
    let there = its.Rip == lands as *const () as u64 && its.Rsp == stack;
    say!("  asked again, it's there: {}", there);
    ResumeThread(thread);
    say!("  it ends with: {}", ended(thread));
    let came = (*addr_of!(LANDED)).general[RSP];
    say!("  its stack is the new one: {}", came == stack);
    say!("  changed:{}", Changed);

    let thread = spinning();
    SuspendThread(thread);
    let its = get(thread, CONTEXT_INTEGER_AMD64);
    its.Rax = 0x2a;
    its.R15 = 0x2b;
    let (yes, error) = after!(SetThreadContext(thread, its));
    say!("set integer, rip and rsp are 0: {} error {}", yes, error);
    ResumeThread(thread);
    say!("  it ends with: {}", ended(thread));
    say!("  changed:{}", Changed);

    let thread = spinning();
    SuspendThread(thread);
    let its = get(thread, CONTEXT_FLOATING_POINT_AMD64);
    its.Anonymous.Anonymous.Xmm5.Low = 0x2c;
    let (yes, error) = after!(SetThreadContext(thread, its));
    say!("set floating point: {} error {}", yes, error);
    lands_now(thread);
    say!("  changed:{}", Changed);

    for (what, flags) in [("no part", NO_PART), ("no flags", 0)] {
        let thread = spinning();
        SuspendThread(thread);
        let its = get(thread, CONTEXT_ALL_AMD64);
        its.ContextFlags = flags;
        its.Rax = 0x2a;
        let (yes, error) = after!(SetThreadContext(thread, its));
        say!("set {}: {} error {}", what, yes, error);
        lands_now(thread);
        say!("  changed:{}", Changed);
    }
}

/// Where a thread is lies elsewhere in each run, so this says only which value it is. If it's
/// another one, it says what doesn't depend on the run: its ends, and whether the rest is as it was set.
struct Now {
    its: u64,
    before: u64,
    set: u64,
}
impl core::fmt::Display for Now {
    fn fmt(&self, to: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let &Now { its, before, set } = self;
        if its == before {
            to.write_str("as before")
        } else if its == set {
            to.write_str("as set")
        } else {
            write!(
                to,
                "neither: upper 16 bits {:#x}, lowest 12 {:#x}, lower 48 as set: {}",
                its >> 48,
                its & 0xfff,
                (its ^ set) << 16 == 0
            )
        }
    }
}

/// Values that no thread can go on with, or that belong to the machine. Each is taken back before the
/// thread goes on.
unsafe fn odd_values() {
    let thread = spinning();
    SuspendThread(thread);
    let good = &mut *addr_of_mut!(OTHER);
    good.filled(0, CONTEXT_CONTROL_AMD64);
    GetThreadContext(thread, &mut good.0);
    let good = &good.0;
    say!("flags in its loop: {:#x}", good.EFlags);
    say!("cs {:#x} ss {:#x}", good.SegCs, good.SegSs);
    let asks = |what: &str, change: fn(&mut CONTEXT)| {
        let its = get(thread, CONTEXT_CONTROL_AMD64);
        change(its);
        let set = (its.Rip, its.Rsp);
        let (yes, error) = after!(SetThreadContext(thread, its));
        say!("set {}: {} error {}", what, yes, error);
        let its = get(thread, CONTEXT_CONTROL_AMD64);
        say!(
            "  now cs {:#x} ss {:#x} eflags {:#x} rip {} rsp {}",
            its.SegCs,
            its.SegSs,
            its.EFlags,
            Now {
                its: its.Rip,
                before: good.Rip,
                set: set.0
            },
            Now {
                its: its.Rsp,
                before: good.Rsp,
                set: set.1
            }
        );
        SetThreadContext(thread, good);
    };
    asks("cs and ss 0", |its| (its.SegCs, its.SegSs) = (0, 0));
    asks("cs 0x23", |its| its.SegCs = 0x23);
    asks("eflags 0", |its| its.EFlags = 0);
    asks("eflags with each bit", |its| its.EFlags = u32::MAX);
    asks("rip 0", |its| its.Rip = 0);
    asks("rip that no address can be", |its| its.Rip = 1 << 63);
    asks("rip in the kernel's half", |its| {
        its.Rip = 0xffff_8000_0000_0000
    });
    // The CPU wants bits 48 to 63 to be like bit 47. These aren't, with a bit 47 of each kind.
    asks("rip 0x800000000000", |its| its.Rip = 1 << 47);
    asks("rip 0x7fffffffffffffff", |its| its.Rip = u64::MAX >> 1);
    asks("rip 0xabcd123456789abc", |its| {
        its.Rip = 0xabcd_1234_5678_9abc
    });
    asks("rip 0x1234876543210fed", |its| {
        its.Rip = 0x1234_8765_4321_0fed
    });
    asks("rsp 1", |its| its.Rsp = 1);
    asks("rsp that no address can be", |its| its.Rsp = 1 << 63);

    let its = get(thread, CONTEXT_CONTROL_AMD64);
    its.EFlags = 0xcd5;
    its.Rip = lands as *const () as u64;
    SetThreadContext(thread, its);
    ResumeThread(thread);
    ended(thread);
    let flags = (*addr_of!(LANDED)).flags;
    say!("it goes on with eflags 0xcd5, and has: {:#x}", flags);

    let thread = spinning();
    SuspendThread(thread);
    let odd: *mut CONTEXT = addr_of_mut!(ONE).cast::<u8>().add(8).cast();
    let flags = odd.cast::<u32>().add(12);
    flags.write_unaligned(CONTEXT_CONTROL_AMD64);
    let (yes, error) = after!(GetThreadContext(thread, odd));
    say!(
        "get into an address with 8 at its end: {} error {}",
        yes,
        error
    );
    lands_now(thread);
}

unsafe fn who() {
    let thread = spinning();
    let its = one();
    its.filled(0, CONTEXT_CONTROL_AMD64);
    let (yes, error) = after!(GetThreadContext(thread, &mut its.0));
    say!("get from one that runs: {} error {}", yes, error);
    let within =
        |at: u64| (spins_from as *const () as u64..lands as *const () as u64).contains(&at);
    say!("  rip is in its loop: {}", within(its.0.Rip));
    its.0.Rip = lands as *const () as u64;
    let (yes, error) = after!(SetThreadContext(thread, &its.0));
    say!("set for one that runs: {} error {}", yes, error);
    say!("  it ends with: {}", ended(thread));
    say!("  changed:{}", Changed);

    let thread = begins(ends_at_once, 0);
    WaitForSingleObject(thread, LIMIT);
    let (count, error) = after!(SuspendThread(thread));
    say!("suspend one that has ended: {:#x} error {}", count, error);
    let (count, error) = after!(ResumeThread(thread));
    say!("resume one that has ended: {:#x} error {}", count, error);
    says_written(thread, "from one that has ended", CONTEXT_CONTROL_AMD64);
    let its = one();
    its.filled(0, CONTEXT_CONTROL_AMD64);
    let (yes, error) = after!(SetThreadContext(thread, &its.0));
    say!("set for one that has ended: {} error {}", yes, error);
    ended(thread);

    let its = one();
    its.filled(0, CONTEXT_INTEGER_AMD64);
    let (yes, error) = after!(GetThreadContext(GetCurrentThread(), &mut its.0));
    say!("get from itself: {} error {}", yes, error);
    let (yes, error) = after!(GetThreadContext(null_mut(), &mut its.0));
    say!("get from null: {} error {}", yes, error);
    let (yes, error) = after!(SetThreadContext(null_mut(), &its.0));
    say!("set for null: {} error {}", yes, error);
}
unsafe extern "system" fn ends_at_once(_: *mut c_void) -> u32 {
    7
}

// ---- as a Go program does it -------------------------------------------------

/// `adds` is in its loop.
#[no_mangle]
static ADDS: AtomicU32 = AtomicU32::new(0);
/// Ends that loop.
#[no_mangle]
static ENOUGH: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
static CALLS: AtomicU64 = AtomicU64::new(0);
#[no_mangle]
static SUM: AtomicU64 = AtomicU64::new(0);
#[no_mangle]
static LAST: AtomicU64 = AtomicU64::new(0);

global_asm!(
    // It adds 1, 2, 3 and so on, until somebody has had enough.
    ".globl adds",
    "adds:",
    "xor eax, eax",
    "xor edx, edx",
    "mov dword ptr [rip + ADDS], 1",
    ".globl adds_from",
    "adds_from:",
    "inc rdx",
    "add rax, rdx",
    "cmp dword ptr [rip + ENOUGH], 0",
    "je adds_from",
    "mov [rip + SUM], rax",
    "mov [rip + LAST], rdx",
    ".globl adds_to",
    "adds_to:",
    "xor eax, eax",
    "ret",
    // Somebody else has called it between two instructions of `adds`. So it leaves everything as it was.
    ".globl is_called",
    "is_called:",
    "pushfq",
    "push rax",
    "push rdx",
    "lock inc qword ptr [rip + CALLS]",
    "xor eax, eax",
    "xor edx, edx",
    "pop rdx",
    "pop rax",
    "popfq",
    "ret",
);
extern "system" {
    fn adds(_: *mut c_void) -> u32;
    fn adds_from();
    fn adds_to();
    fn is_called();
}
fn adds_now(at: u64) -> bool {
    (adds_from as *const () as u64..adds_to as *const () as u64).contains(&at)
}
/// Suspends it, and has it call a function, if it's in its loop. Gives back whether it was.
unsafe fn injects(thread: HANDLE) -> bool {
    SuspendThread(thread);
    let its = get(thread, CONTEXT_CONTROL_AMD64);
    let is_there = adds_now(its.Rip);
    if is_there {
        its.Rsp -= 8;
        (its.Rsp as *mut u64).write(its.Rip);
        its.Rip = is_called as *const () as u64;
        SetThreadContext(thread, its);
    }
    ResumeThread(thread);
    is_there
}
unsafe fn says_the_sum(whose: &str) {
    let last = u128::from(LAST.load(SeqCst));
    let right = (last * (last + 1) / 2) as u64;
    say!("{}: the sum is right: {}", whose, right == SUM.load(SeqCst));
}

unsafe fn rounds() {
    let thread = begins(adds, 0);
    until(&ADDS);
    let mut calls = 0;
    for _ in 0..1000 {
        calls += u64::from(injects(thread));
    }
    ENOUGH.store(1, SeqCst);
    ended(thread);
    says_the_sum("a thread that others made call a function");
    say!("  each call came: {}", calls == CALLS.load(SeqCst));
    say!("  there was one: {}", calls != 0);
}
/// The first thread, which `CreateThread` never made.
unsafe fn the_first_one() {
    ADDS.store(0, SeqCst);
    ENOUGH.store(0, SeqCst);
    CALLS.store(0, SeqCst);
    let mut me = null_mut();
    let process = GetCurrentProcess();
    let same = DUPLICATE_SAME_ACCESS;
    DuplicateHandle(process, GetCurrentThread(), process, &mut me, 0, 0, same);
    let other = CreateThread(null(), 0, Some(stops_the_first), me, 0, null_mut());
    adds(null_mut());
    let was_there = ended(other);
    says_the_sum("the first thread, stopped by another one");
    say!("  it was in its loop: {}", was_there != 0);
    say!("  the call came: {}", CALLS.load(SeqCst));
}
unsafe extern "system" fn stops_the_first(first: *mut c_void) -> u32 {
    until(&ADDS);
    let was_there = injects(first);
    CloseHandle(first);
    ENOUGH.store(1, SeqCst);
    was_there.into()
}

// ---- in a wait ---------------------------------------------------------------

static EVENT: AtomicU64 = AtomicU64::new(0);
static WAITS: AtomicU32 = AtomicU32::new(0);
static CAME_BACK: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn waits(_: *mut c_void) -> u32 {
    WAITS.store(1, SeqCst);
    WaitForSingleObject(EVENT.load(SeqCst) as HANDLE, LIMIT);
    CAME_BACK.store(1, SeqCst);
    1
}
/// It's told to be somewhere else while it waits.
unsafe fn moved_in_a_wait() {
    let event = CreateEventW(null(), 0, 0, null());
    EVENT.store(event as u64, SeqCst);
    let thread = begins(waits, 0);
    until(&WAITS);
    Sleep(SETTLE);
    SuspendThread(thread);
    let its = get(thread, CONTEXT_CONTROL_AMD64);
    its.Rip = lands as *const () as u64;
    let (yes, error) = after!(SetThreadContext(thread, its));
    say!("set control for one in a wait: {} error {}", yes, error);
    ResumeThread(thread);
    let end = WaitForSingleObject(thread, SETTLE);
    say!("  its end, before the event: {:#x}", end);
    SetEvent(event);
    say!("  it ends with: {}", ended(thread));
    say!("  it came back from its wait: {}", CAME_BACK.load(SeqCst));
    let rax = (*addr_of!(LANDED)).general[0];
    say!("  its rax: {:#x}", rax);
    say!("  the event: {:#x}", WaitForSingleObject(event, 0));
    CloseHandle(event);
}

/// Is this the word behind the program's name?
unsafe fn is_told(word: &str) -> bool {
    let mut at = GetCommandLineW();
    let mut quoted = false;
    while *at != 0 && (quoted || *at != u16::from(b' ')) {
        quoted ^= *at == u16::from(b'"');
        at = at.add(1);
    }
    while *at == u16::from(b' ') {
        at = at.add(1);
    }
    for &byte in word.as_bytes() {
        if *at != u16::from(byte) {
            return false;
        }
        at = at.add(1);
    }
    *at == 0
}
/// The CPU has them, and the system saves them for each thread.
fn has_long_vectors() -> bool {
    const XGETBV: u32 = 1 << 27;
    const AVX: u32 = 1 << 28;
    /// Of XCR0: the lower halves, and the upper ones.
    const BOTH: u32 = 1 << 1 | 1 << 2;
    let its = __cpuid(1);
    if its.ecx & (XGETBV | AVX) != XGETBV | AVX {
        return false;
    }
    let saves: u32;
    // SAFETY: the CPU says that programs may ask this.
    unsafe {
        asm!("xgetbv", in("ecx") 0, out("eax") saves, out("edx") _, options(nomem, nostack));
    }
    saves & BOTH == BOTH
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> ! {
    unsafe {
        if is_told("wait") {
            moved_in_a_wait()
        } else if is_told("vectors") {
            if !has_long_vectors() {
                say!("this CPU has no long vectors, so nothing is asked");
                ExitProcess(4)
            }
            LONG.store(1, SeqCst);
            sets()
        } else {
            counts();
            parts();
            sets();
            odd_values();
            who();
            rounds();
            the_first_one()
        }
        ExitProcess(0)
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}
