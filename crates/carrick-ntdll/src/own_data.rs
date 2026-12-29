//! The data that each thread has of its own because files say so, and the functions of the files that hear of the beginning and end of threads and of the
//! program.
//!
//! Citations:
//! - Microsoft Learn: PE Format, "The .tls Section"
use crate::{
    asks,
    exceptions::carrick_unwind,
    threads::{block, hears, our_parameters},
};
use carrick_nt_abi::{
    exception::{Context, Dispatcher, ExceptionRecord},
    AboveStacks, DataNumber, GuestVa, HearingFile, NtServiceId, OurParameters,
};
use carrick_nt_user::Reason;
use core::arch::{asm, naked_asm};

/// Whoever hears of something, and what each thread has for it.
#[derive(Clone, Copy)]
struct Its {
    files: &'static [HearingFile],
    above: &'static AboveStacks,
}
impl Its {
    /// `None` if no file says anything of it.
    fn get() -> Option<Its> {
        // SAFETY: nobody changes it.
        let ours: &'static OurParameters = unsafe { &*our_parameters() };
        let files = hears(ours);
        let above = &ours.above_stacks;
        (!files.is_empty()).then_some(Its { files, above })
    }
    /// The word behind this thread's list of data. It isn't 0 if the thread has called the functions for its end or the program's.
    ///
    /// Its block may say something else of its stack by now: a program can have several for one thread. So the list is what counts.
    unsafe fn has_ended(self) -> *mut u64 {
        // SAFETY: `begins` has filled the block, and our loader has found room for this word.
        unsafe {
            let list = (*block()).thread_local.as_u64() as *mut u64;
            list.add(self.above.files as usize)
        }
    }
}
/// Before anything of the program's runs on this thread: fills its data, and says so.
///
/// # Safety
/// The thread's block is there, and nothing of the program's has run.
pub(crate) unsafe fn begins(why: Reason) {
    // SAFETY: what is above the stack is this thread's own, and all of it is zeros. What the data begins with is in its file. If the program has made that
    // place unreadable, this fails as an instruction of its own would.
    unsafe {
        let Some(its) = Its::get() else { return };
        let above = (*block()).stack_base.as_u64();
        let list = (above + its.above.list) as *mut GuestVa;
        for file in its
            .files
            .iter()
            .filter(|its| its.number != DataNumber::NONE)
        {
            let data = above + file.at;
            asm!(
                "rep movsb",
                inout("rdi") data => _,
                inout("rsi") file.first.as_u64() => _,
                inout("rcx") file.copied => _,
                options(nostack, preserves_flags)
            );
            *list.add(file.number.0 as usize) = GuestVa::new(data)
        }
        (*block()).thread_local = GuestVa::new(list as u64);
        calls(its, why)
    }
}
/// This thread ends. If one of the functions ends it once more, that is all. If it's the one that ends the program, nobody hears anything, and our
/// kernel knows the program's code.
pub(crate) fn thread_ends() {
    // SAFETY: `begins` has filled it.
    unsafe {
        let Some(its) = Its::get() else { return };
        let has_ended = its.has_ended();
        if *has_ended == 0 {
            *has_ended = 1;
            calls(its, Reason::ThreadEnds)
        }
    }
}
/// The program wants to end with this code. If a file has functions that hear of it, all other threads go first. Then there is nobody who could
/// do the same meanwhile, and nobody for whom one of the functions could wait for good.
///
/// Gives back the code that counts. If one of the functions comes here again, that is the first one, and they don't hear of it twice.
///
/// Bare: what the program means by a code, only it knows.
pub(crate) fn process_ends(code: u32) -> u32 {
    // SAFETY: `begins` has filled it.
    unsafe {
        let hears = |its: &HearingFile| !its.functions.is_null() || !its.entry.is_null();
        let Some(its) = Its::get().filter(|its| its.files.iter().any(hears)) else {
            return code;
        };
        // Our kernel never refuses it. If this thread is the one that goes, it doesn't come back.
        let words = [code.into(), 0, 0, 0];
        let (_, [is_first, counts]) = asks(NtServiceId::EndsOthers, words);
        if is_first != 0 {
            *its.has_ended() = 1;
            calls(its, Reason::ProcessEnds)
        }
        // It has 32 bits.
        counts as u32
    }
}
type Function = unsafe extern "system" fn(GuestVa, u32, GuestVa);
/// "The parameter `Reserved` should be set to zero."
unsafe fn calls(its: Its, why: Reason) {
    // SAFETY: each list is in its file, and our loader has seen its end. The functions are the file's.
    unsafe {
        for file in its.files {
            let mut next = file.functions.as_u64() as *const Option<Function>;
            if next.is_null() {
                continue;
            }
            while let Some(function) = *next {
                match why {
                    Reason::ProcessEnds => {
                        if calls_at_the_end(file.image, why as u32, GuestVa::NULL, function) != 0 {
                            return;
                        }
                    }
                    Reason::ProcessBegins | Reason::ThreadBegins | Reason::ThreadEnds => {
                        function(file.image, why as u32, GuestVa::NULL)
                    }
                }
                next = next.add(1)
            }
        }
    }
}

/// Calls a function that hears of the program's end. If it has an exception that none of its own frames takes, this frame does, and gives back 1: the
/// program ends then with the code that it has already. The functions behind it hear nothing, and nobody below this frame does either
/// (`end_asks-crashes.json`, `caught_ends-filter.json`).
#[unsafe(naked)]
unsafe extern "system" fn calls_at_the_end(
    _image: GuestVa,
    _why: u32,
    _reserved: GuestVa,
    _function: Function,
) -> u32 {
    naked_asm!(
        ".seh_proc {this}",
        "sub rsp, 0x28",
        ".seh_stackalloc 0x28",
        ".seh_endprologue",
        "call r9",
        "xor eax, eax",
        "add rsp, 0x28",
        "ret",
        ".seh_handler {handler}, @except",
        ".seh_endproc",
        this = sym calls_at_the_end,
        handler = sym stays_here,
    );
}
/// Where the program goes on then, in the frame of [`calls_at_the_end`].
#[unsafe(naked)]
unsafe extern "system" fn has_stayed() {
    naked_asm!("mov eax, 1", "add rsp, 0x28", "ret")
}
/// The handler of that frame. It's only asked in the first pass, because in the second one it's where the program goes on.
unsafe extern "system" fn stays_here(
    record: *mut ExceptionRecord,
    frame: u64,
    context: *mut Context,
    _dispatcher: *mut Dispatcher,
) -> i32 {
    // SAFETY: our own search says the frame and the record.
    unsafe { unwinds(frame, has_stayed as *const () as u64, record, 0, context, 0) }
}
/// `RtlUnwindEx` with the types of its arguments: a frame, where to go on in it, a record, what is in `rax` then, and two more that it doesn't look at. It
/// goes there as if it had been called at once.
#[unsafe(naked)]
unsafe extern "system" fn unwinds(
    _frame: u64,
    _at: u64,
    _record: *mut ExceptionRecord,
    _value: u64,
    _context: *mut Context,
    _history: u64,
) -> ! {
    naked_asm!("jmp {its}", its = sym carrick_unwind)
}
