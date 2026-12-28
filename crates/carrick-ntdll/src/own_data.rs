//! The data that each thread has of its own because the program's file says so, and the functions of the file that hear of a thread's beginning
//! and end.
//!
//! Citations:
//! - Microsoft Learn: PE Format, "The .tls Section"
use crate::{
    carrick_sleep,
    threads::{block, our_parameters},
};
use carrick_nt_abi::{GuestVa, ThreadData};
use carrick_nt_user::{words_behind, Ending, Ends, Reason};
use core::arch::asm;

/// Behind the thread's data. The block of the thread points here.
#[repr(C)]
struct Words {
    /// The list of data for each file. Only the program can have some, so its number is always 0. Our loader has written that into the program.
    data: GuestVa,
    /// Not 0 if the thread has called the file's functions for its end.
    has_ended: u64,
}
static ENDING: Ending = Ending::new();

/// `None` if the program's file says nothing of it.
unsafe fn its() -> Option<&'static ThreadData> {
    // SAFETY: nobody changes it.
    let its = unsafe { &(*our_parameters()).thread_data };
    (its.takes != 0).then_some(its)
}
unsafe fn words(its: &ThreadData) -> *mut Words {
    // SAFETY: each thread has a block.
    let above = unsafe { (*block()).stack_base.as_u64() };
    // The loader has found room for it, so there is a place.
    (above + words_behind(its.len).unwrap_or(0)) as *mut Words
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
        let words = words(its);
        (*words).data = data;
        (*block()).thread_local = GuestVa::new(words as u64);
        calls(its, why)
    }
}
/// This thread ends. If one of the functions ends it once more, that is all.
pub(crate) fn thread_ends() {
    // SAFETY: `begins` has filled it.
    unsafe {
        let Some(its) = its() else { return };
        let words = words(its);
        if (*words).has_ended == 0 {
            (*words).has_ended = 1;
            calls(its, Reason::ThreadEnds)
        }
    }
}
/// The program ends when this returns. The other threads still run: `docs/windows.md` says so.
pub(crate) fn process_ends() {
    // SAFETY: each thread has a block with its number.
    unsafe {
        let Some(its) = its().filter(|its| !its.functions.is_null()) else {
            return;
        };
        match ENDING.begins((*block()).number) {
            Ends::Calls => calls(its, Reason::ProcessEnds),
            Ends::AtOnce => {}
            Ends::Never => loop {
                carrick_sleep(u32::MAX);
            },
        }
    }
}
type Function = unsafe extern "system" fn(GuestVa, u32, GuestVa);
/// "The parameter `Reserved` should be set to zero."
unsafe fn calls(its: &ThreadData, why: Reason) {
    // SAFETY: the list is in the program, and our loader has seen its end. The functions are the program's.
    unsafe {
        let image = (*our_parameters()).images[0].base;
        let mut next = its.functions.as_u64() as *const Option<Function>;
        if next.is_null() {
            return;
        }
        while let Some(function) = *next {
            function(image, why as u32, GuestVa::NULL);
            next = next.add(1)
        }
    }
}
