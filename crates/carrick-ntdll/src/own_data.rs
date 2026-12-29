//! The data that each thread has of its own because the program's file says so, and the functions of the file that hear of a thread's beginning
//! and end.
//!
//! Citations:
//! - Microsoft Learn: PE Format, "The .tls Section"
use crate::{
    asks,
    exceptions::carrick_unwind,
    threads::{block, images, our_parameters},
};
use carrick_nt_abi::{
    exception::{Context, Dispatcher, ExceptionRecord},
    GuestVa, NtServiceId, NtStatus, ThreadData,
};
use carrick_nt_user::{if_it_fails, words_behind, IfItFails, Reason};
use core::arch::{asm, naked_asm};

/// Behind the thread's data. The block of the thread points here.
#[repr(C)]
struct Words {
    /// The list of data for each file. Only the program can have some, so its number is always 0. Our loader has written that into the program.
    data: GuestVa,
    /// Not 0 if the thread has called the file's functions for its end or the program's.
    has_ended: u64,
}

/// `None` if the program's file says nothing of it.
unsafe fn its() -> Option<&'static ThreadData> {
    // SAFETY: nobody changes it.
    let its = unsafe { &(*our_parameters()).thread_data };
    (its.takes != 0).then_some(its)
}
/// Before anything of the program's runs on this thread: fills its data, and says so.
///
/// # Safety
/// The thread's block is there, and nothing of the program's has run.
pub(crate) unsafe fn begins(why: Reason) {
    // SAFETY: what is above the stack is this thread's own, and all of it is zeros. What the program's data begins with is in its file. If the
    // program has made that place unreadable, this fails as an instruction of its own would.
    unsafe {
        let Some(its) = its() else { return };
        let data = (*block()).stack_base;
        asm!(
            "rep movsb",
            inout("rdi") data.as_u64() => _,
            inout("rsi") its.first.as_u64() => _,
            inout("rcx") its.copied => _,
            options(nostack, preserves_flags)
        );
        // The loader has found room for it, so there is a place.
        let behind = words_behind(its.len).unwrap_or(0);
        let words = (data.as_u64() + behind) as *mut Words;
        (*words).data = data;
        (*block()).thread_local = GuestVa::new(words as u64);
        if let Some(turn) = Turn::takes(its) {
            calls(its, why);
            turn.gives_on()
        }
    }
}
/// This thread ends. If one of the functions ends it once more, that is all. If it's the one that ends the program, nobody hears anything, and our
/// kernel knows the program's code.
///
/// Its block may say something else of its stack by now: a program can have several for one thread.
pub(crate) fn thread_ends() {
    // SAFETY: `begins` has filled it.
    unsafe {
        let Some(its) = its() else { return };
        let words = (*block()).thread_local.as_u64() as *mut Words;
        if (*words).has_ended == 0 {
            (*words).has_ended = 1;
            if let Some(turn) = Turn::takes(its) {
                calls(its, Reason::ThreadEnds);
                turn.gives_on()
            }
        }
    }
}
/// The program wants to end with this code. If its file has functions that hear of it, this thread waits for its turn first, so nobody is ended in the
/// middle of such a function. Then all other threads go. So there is nobody who could do the same meanwhile, and nobody for whom one of the functions could wait for good.
///
/// Gives back the code that counts. If one of the functions comes here again, that is the first one, and they don't hear of it twice.
///
/// Bare: what the program means by a code, only it knows.
pub(crate) fn process_ends(code: u32) -> u32 {
    // SAFETY: `begins` has filled it.
    unsafe {
        let Some(its) = its() else { return code };
        // It keeps its turn. The kernel gives it on if this thread ends, and that ends the program.
        let Some(_turn) = Turn::takes(its) else {
            return code;
        };
        // Our kernel never refuses it. If this thread is the one that goes, it doesn't come back.
        let words = [code.into(), 0, 0, 0];
        let (_, [is_first, counts]) = asks(NtServiceId::EndsOthers, words);
        if is_first != 0 {
            let words = (*block()).thread_local.as_u64() as *mut Words;
            (*words).has_ended = 1;
            calls(its, Reason::ProcessEnds)
        }
        // It has 32 bits.
        counts as u32
    }
}
/// It's this thread's turn to call the functions. **Only whoever has taken it can give it on,** and never asks the list again: a function can change the
/// list meanwhile.
///
/// If a function ends its thread or leaves with a jump, nobody gives it on here. The thread keeps it then until it ends, and our kernel gives it on. If it fails as
/// its thread ends, it gives it on like any other: the exception stays inside.
#[must_use]
struct Turn {
    /// Our kernel says no to only one thing: a thread that has taken it 2,147,483,648 times and never given it on. It goes on, and has nothing to give on.
    is_taken: bool,
}
impl Turn {
    /// `None` if there is no function, so nobody waits.
    unsafe fn takes(its: &ThreadData) -> Option<Turn> {
        let first = its.functions.as_u64() as *const Option<Function>;
        // SAFETY: as in `calls`.
        if first.is_null() || unsafe { (*first).is_none() } {
            return None;
        }
        let (status, _) = asks(NtServiceId::TakesTurn, [0; 4]);
        Some(Turn {
            is_taken: status == NtStatus::STATUS_SUCCESS,
        })
    }
    /// If it isn't this thread's any more, the program has given it on with a call of its own. Then there is nothing to do.
    fn gives_on(self) {
        if self.is_taken {
            asks(NtServiceId::GivesTurn, [0; 4]);
        }
    }
}
type Function = unsafe extern "system" fn(GuestVa, u32, GuestVa);
/// "The parameter `Reserved` should be set to zero."
unsafe fn calls(its: &ThreadData, why: Reason) {
    // SAFETY: the list is in the program, and our loader has seen its end. The functions are the program's.
    unsafe {
        let image = images(&*our_parameters())
            .first()
            .map_or(GuestVa::NULL, |its| its.base);
        let mut next = its.functions.as_u64() as *const Option<Function>;
        if next.is_null() {
            return;
        }
        while let Some(function) = *next {
            match if_it_fails(why) {
                IfItFails::Stays => {
                    if calls_at_the_end(image, why as u32, GuestVa::NULL, function) != 0 {
                        return;
                    }
                }
                IfItFails::GoesUp => function(image, why as u32, GuestVa::NULL),
            }
            next = next.add(1)
        }
    }
}

/// Calls a function that hears of the program's end, or of its thread's. If it has an exception that none of its own frames takes, this frame does, and gives back 1: the
/// program or the thread ends then with the code that it has already. The functions behind it hear nothing, and nobody below this frame does either
/// (`end_asks-crashes.json`, `caught_ends-filter.json`, `ends_inside-frame.json`).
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
