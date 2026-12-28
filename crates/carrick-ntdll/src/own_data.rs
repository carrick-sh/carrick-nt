//! The data that each thread has of its own because the program's file says so, and the functions of the file that hear of a thread's beginning
//! and end.
//!
//! Citations:
//! - Microsoft Learn: PE Format, "The .tls Section"
use crate::{
    asks, carrick_ends_now,
    threads::{block, our_parameters},
};
use carrick_nt_abi::{GuestVa, NtServiceId, ThreadData};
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
        calls(its, why)
    }
}
/// This thread ends. If one of the functions ends it once more, that is all. If it's the one that ends the program, the program ends.
///
/// Its block may say something else of its stack by now: a program can have several for one thread.
pub(crate) fn thread_ends() {
    // SAFETY: `begins` has filled it.
    unsafe {
        let Some(its) = its() else { return };
        if let Some(code) = ENDING.instead((*block()).number) {
            carrick_ends_now(code)
        }
        let words = (*block()).thread_local.as_u64() as *mut Words;
        if (*words).has_ended == 0 {
            (*words).has_ended = 1;
            calls(its, Reason::ThreadEnds)
        }
    }
}
/// The program wants to end with this code. If its file has functions that hear of it, all other threads go first. Then there is nobody who could
/// do the same meanwhile, and nobody for whom one of the functions could wait for good.
///
/// Bare: what the program means by a code, only it knows.
pub(crate) fn process_ends(code: u32) {
    // SAFETY: each thread has a block with its number.
    unsafe {
        let Some(its) = its().filter(|its| !its.functions.is_null()) else {
            return;
        };
        // Our kernel never refuses it. If this thread is the one that goes, it doesn't come back.
        asks(NtServiceId::EndsOthers, [0; 4]);
        match ENDING.begins((*block()).number, code) {
            Ends::Calls => calls(its, Reason::ProcessEnds),
            Ends::AtOnce => {}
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
