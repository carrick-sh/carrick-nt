//! The data that each thread has of its own because files say so, and the functions of the files that hear of the beginning and end of threads and of the
//! program.
//!
//! Citations:
//! - Microsoft Learn: PE Format, "The .tls Section"
use crate::{
    asks, carrick_ends_now,
    exceptions::{breaks, carrick_unwind},
    libraries, lists,
    threads::{block, hears, images, our_parameters, slots},
    told,
};
use carrick_nt_abi::{
    exception::{Context, Dispatcher, ExceptionRecord},
    DataNumber, GuestVa, HearingFile, NtServiceId, NtStatus, OurParameters,
};
use carrick_nt_user::{
    if_it_fails, late::data::Leaving, third, turns, turns_at_the_end, Ends, Hears, IfItFails,
    Reason, Whose,
};
use core::{
    arch::{asm, naked_asm},
    sync::atomic::Ordering::Relaxed,
};

/// Whoever hears of something, and what each thread has for it.
#[derive(Clone, Copy)]
struct Its {
    files: &'static [HearingFile],
    /// All files but the program's own.
    ///
    /// Bare: a count of them.
    libraries: usize,
}
impl Its {
    fn get() -> Its {
        // SAFETY: nobody changes it.
        let ours: &'static OurParameters = unsafe { &*our_parameters() };
        let files = hears(ours);
        let program = images(ours).first().map(|its| its.base);
        let is_the_programs = |its: &HearingFile| Some(its.image) == program;
        let libraries = files
            .iter()
            .position(is_the_programs)
            .unwrap_or(files.len());
        Its { files, libraries }
    }
}
/// How far this thread is with its end.
fn has_ended() -> *mut u64 {
    // SAFETY: the block is there, and nobody else touches it.
    unsafe { &raw mut (*slots()).ended }
}
/// The thread's word before its end.
const GOES_ON: u64 = 0;
/// It has said so to our kernel, or it's the one that ends the program. Nobody hears of its end any more.
const IS_DONE: u64 = 1;
/// How many libraries have come to the end of their beginning. Only the first thread changes it, in its turn, before anything else of the program's runs.
static BEGUN: Count = Count::new(0);
#[expect(
    clippy::disallowed_types,
    reason = "partner: nobody. Whoever reads or writes it has the turn, and our kernel's mutex orders the two"
)]
type Count = core::sync::atomic::AtomicUsize;
/// Before anything of the program's runs on this thread: fills its data, and says so.
///
/// # Safety
/// The thread's block is there with its list, and nothing of the program's has run.
pub(crate) unsafe fn begins(why: Reason) {
    // SAFETY: what is above the stack is this thread's own, and all of it is zeros. What the data begins with is in its file. If the program has made that
    // place unreadable, this fails as an instruction of its own would.
    unsafe {
        let its = Its::get();
        let above = (*block()).stack_base.as_u64();
        let list = (*block()).thread_local.as_u64() as *mut GuestVa;
        for file in its
            .files
            .iter()
            .filter(|its| its.number != DataNumber::NONE)
        {
            let data = GuestVa::new(above + file.at);
            copies(file.first, data, file.copied);
            // Its number is one of the first, and nobody else writes there.
            *list.add(file.number.0 as usize) = data
        }
        if let Some(turn) = Turn::takes(its) {
            calls(its, why);
            turn.gives_on()
        }
    }
}
/// `len` bytes go from one place to another. If the program has made the first one unreadable, this fails as an instruction of its own would.
pub(crate) unsafe fn copies(from: GuestVa, to: GuestVa, len: u64) {
    asm!(
        "rep movsb",
        inout("rdi") to.as_u64() => _,
        inout("rsi") from.as_u64() => _,
        inout("rcx") len => _,
        options(nostack, preserves_flags)
    )
}
/// This thread ends. If one of the functions ends it once more, all of them hear of it from the beginning, as on Windows (`ends_inside-ends.json`). If it's the one that ends the program,
/// nobody hears anything, and our kernel knows the program's code.
///
/// **If it's the last thread, the program ends with this code, and the entry points of its libraries hear of that too** (`entry_points.json`, "the program returns"). No function in a list does.
///
/// Bare: what the program means by a code, only it knows.
pub(crate) fn thread_ends(code: u32) {
    told::hear_of_the_end();
    let its = Its::get();
    // Also if nobody hears of it: whoever ends the program has the turn, so it can't end this thread in the middle of what follows.
    let mut turn = Some(Turn::is_mine());
    // SAFETY: the functions are the files'.
    if unsafe { *has_ended() } == GOES_ON {
        // SAFETY: as above.
        unsafe { calls(its, Reason::ThreadEnds) }
    }
    // One of the functions can have changed it.
    // SAFETY: as in `has_ended`.
    let goes = unsafe { *has_ended() } == GOES_ON;
    for step in Leaving::steps() {
        match step {
            // Each thread says so, also if nobody hears of it now: another one may load a library before this one is gone, and that one has to know who is the last.
            Leaving::IsDone if goes => is_done(its, code),
            Leaving::ListGoes if goes => lists::mine_goes(),
            // The one that ends the program keeps its list. Libraries can still hear of that on this thread.
            Leaving::IsDone | Leaving::ListGoes => {}
            Leaving::TurnGoesOn => {
                if let Some(turn) = turn.take() {
                    turn.gives_on()
                }
            }
        }
    }
}
/// If it was the last one, it doesn't come back, but for a program without anybody who hears of the end.
///
/// Bare: what the program means by a code, only it knows.
fn is_done(its: Its, code: u32) {
    // SAFETY: as in `has_ended`.
    unsafe { *has_ended() = IS_DONE }
    // In its turn, so two that end at once can't both be the last one. Our kernel never refuses it.
    let (_, [is_last, _]) = asks(NtServiceId::HasDone, [0; 4]);
    if is_last != 0 && (its.libraries != 0 || libraries::has_some()) {
        // SAFETY: this thread has the turn.
        unsafe { carrick_ends_now(its.tells_the_end(Ends::HasNobodyLeft, code)) }
    }
}
/// The program wants to end with this code. If a file has functions that hear of it, this thread waits for its turn first, so nobody is ended in the middle of such a
/// function. Gives back the code that counts.
///
/// Bare: what the program means by a code, only it knows.
pub(crate) fn process_ends(code: u32) -> u32 {
    // It keeps its turn. The kernel gives it on if this thread ends, and that ends the program. It takes it also if nobody hears of anything yet: another thread may be loading a library.
    let _turn = Turn::is_mine();
    // SAFETY: the functions are the files'.
    unsafe { Its::get().tells_the_end(Ends::IsAsked, code) }
}
impl Its {
    /// In this thread's turn. If a file has functions that hear of the program's end, all other threads go first. Then there is nobody who could do the same meanwhile, and nobody for
    /// whom one of the functions could wait for good.
    ///
    /// Gives back the code that counts. If one of the functions comes here again, that is the first one, and they don't hear of it twice.
    ///
    /// Bare: what the program means by a code, only it knows.
    unsafe fn tells_the_end(self, ends: Ends, code: u32) -> u32 {
        let hears = |its: &HearingFile| {
            !its.entry.is_null() || ends == Ends::IsAsked && !its.functions.is_null()
        };
        if !self.files.iter().any(hears) && !libraries::has_some() {
            return only_slots_hear(code);
        }
        others_go(code, || {
            told::hear_of_the_end();
            *has_ended() = IS_DONE;
            // Whoever came last hears of it first.
            libraries::tells_the_end(ends);
            let begun = BEGUN.load(Relaxed);
            for (nth, hears) in turns_at_the_end(ends, begun, self.libraries, self.files.len()) {
                self.tells_file(nth, Reason::ProcessEnds, hears)
            }
        })
    }
}
/// No file hears of the program's end. If no slot does either, nobody has to go first, and our kernel ends all at once.
///
/// Bare: what the program means by a code, only it knows.
fn only_slots_hear(code: u32) -> u32 {
    if told::somebody_hears() {
        others_go(code, told::hear_of_the_end)
    } else {
        code
    }
}
/// All other threads go, and then this one tells whoever hears of the program's end.
///
/// If one of those who hear comes here again, that is the first one, and they don't hear of it twice.
///
/// Bare: what the program means by a code, only it knows.
fn others_go(code: u32, tells: impl FnOnce()) -> u32 {
    // Our kernel never refuses it. If this thread is the one that goes, it doesn't come back.
    let words = [code.into(), 0, 0, 0];
    let (_, [is_first, counts]) = asks(NtServiceId::EndsOthers, words);
    if is_first != 0 {
        tells()
    }
    // It has 32 bits.
    counts as u32
}
/// It's this thread's turn to call the functions. **Only whoever has taken it can give it on,** and never asks the list again: a function can change the
/// list meanwhile.
///
/// If a function ends its thread or leaves with a jump, nobody gives it on here. The thread keeps it then until it ends, and our kernel gives it on. If it fails as
/// its thread ends, it gives it on like any other: the exception stays inside.
#[must_use]
pub(crate) struct Turn {
    /// Our kernel says no to only one thing: a thread that has taken it 2,147,483,648 times and never given it on. It goes on, and has nothing to give on.
    is_taken: bool,
}
impl Turn {
    /// `None` if there is no function, so nobody waits.
    fn takes(its: Its) -> Option<Turn> {
        let hears = |its: &HearingFile| {
            let first = its.functions.as_u64() as *const GuestVa;
            // SAFETY: as in `calls`.
            let is_empty = first.is_null() || unsafe { (*first).is_null() };
            !is_empty || !its.entry.is_null()
        };
        (its.files.iter().any(hears) || libraries::has_some()).then(Turn::is_mine)
    }
    /// Waits until nobody else has it. Whoever has it already gets it once more.
    pub(crate) fn is_mine() -> Turn {
        let (status, _) = asks(NtServiceId::TakesTurn, [0; 4]);
        Turn {
            is_taken: status == NtStatus::STATUS_SUCCESS,
        }
    }
    /// If it isn't this thread's any more, the program has given it on with a call of its own. Then there is nothing to do.
    pub(crate) fn gives_on(self) {
        if self.is_taken {
            asks(NtServiceId::GivesTurn, [0; 4]);
        }
    }
}
/// Calls one of a file's functions, or its entry point (`DllMain`). `None` if the rest of its list hears nothing.
///
/// If a library's entry point says no as the program begins, the program ends with a code of its own. What it says to anything else changes nothing
/// (`entry_points.json`).
pub(crate) unsafe fn tells(
    image: GuestVa,
    why: Reason,
    hears: Hears,
    function: GuestVa,
) -> Option<()> {
    let more = GuestVa::new(third(why, hears, Whose::ThePrograms));
    let word = why as u32;
    // SAFETY: the function is the file's, and its page says what it takes.
    unsafe {
        match if_it_fails(why, hears) {
            IfItFails::GoesUp => {
                calls_it(image, word, more, function);
            }
            IfItFails::CantBegin => {
                let says = calls_in_a_frame(image, word, more, function);
                if says == 0 || says == STAYED {
                    carrick_ends_now(CANT_BEGIN)
                }
            }
            IfItFails::SkipsItsList => {
                if calls_in_a_frame(image, word, more, function) == STAYED {
                    return None;
                }
            }
            IfItFails::Counts => {
                calls_or_breaks(image, word, more, function);
            }
        }
    }
    Some(())
}
const CANT_BEGIN: u32 = NtStatus::STATUS_DLL_INIT_FAILED.as_u32();
/// Calls a function at this address, and gives back what it does.
#[unsafe(naked)]
unsafe extern "system" fn calls_it(
    _image: GuestVa,
    _why: u32,
    _more: GuestVa,
    _function: GuestVa,
) -> u32 {
    naked_asm!("jmp r9")
}
unsafe fn calls(its: Its, why: Reason) {
    // Those that came late are behind the others, and before the program itself. So they begin after the others and end before them.
    let is_late = match why {
        Reason::ThreadBegins | Reason::ThreadEnds => true,
        Reason::ProcessBegins | Reason::ProcessEnds => false,
    };
    let mut is_told = !is_late;
    let mut late = |now: bool| {
        if now && !core::mem::replace(&mut is_told, true) {
            // SAFETY: this thread has the turn.
            unsafe { libraries::tells_each(why) }
        }
    };
    late(why == Reason::ThreadEnds);
    let mut waits = why == Reason::ProcessBegins && libraries::has_some();
    let mut those_of_its_file = |now: bool| {
        if now && core::mem::take(&mut waits) {
            // SAFETY: as below.
            if let Err(why) = unsafe { libraries::begin_with_the_program() } {
                // SAFETY: nothing of the program's has begun.
                unsafe { carrick_ends_now(why.as_u32()) }
            }
        }
    };
    for (nth, hears) in turns(why, its.libraries, its.files.len()) {
        late(nth >= its.libraries);
        those_of_its_file(nth >= its.libraries);
        // SAFETY: as below.
        unsafe { its.tells_file(nth, why, hears) };
        if why == Reason::ProcessBegins && hears == Hears::EntryPoint && nth < its.libraries {
            BEGUN.fetch_add(1, Relaxed);
        }
    }
    late(true);
    those_of_its_file(true)
}
/// Calls the functions in a file's list, until one of them fails. A file without one has null there.
///
/// # Safety
/// Our loader has seen the list's end. The functions are the file's.
pub(crate) unsafe fn tells_its_list(image: GuestVa, functions: GuestVa, why: Reason) {
    if functions.is_null() {
        return;
    }
    let mut next = functions.as_u64() as *const GuestVa;
    while !(*next).is_null() && tells(image, why, Hears::Functions, *next).is_some() {
        next = next.add(1)
    }
}
impl Its {
    /// Calls the entry point of one file, or the functions in its list, until one of them fails.
    unsafe fn tells_file(self, nth: usize, why: Reason, hears: Hears) {
        let Some(file) = self.files.get(nth) else {
            return;
        };
        // SAFETY: each list is in its file, and our loader has seen its end. The functions are the file's.
        unsafe {
            match hears {
                Hears::EntryPoint if file.entry.is_null() => {}
                Hears::EntryPoint => {
                    tells(file.image, why, hears, file.entry);
                }
                Hears::Functions => tells_its_list(file.image, file.functions, why),
            }
        }
    }
}

/// A function with a frame of 40 bytes that calls the one in its fourth argument with the other three. Its handler is asked about whatever the function's own
/// frames haven't taken.
macro_rules! calls_in_frame {
    ($(#[$meta:meta])* $name:ident, $handler:ident) => {
        $(#[$meta])*
        #[unsafe(naked)]
        pub(crate) unsafe extern "system" fn $name(
            _image: GuestVa,
            _why: u32,
            _more: GuestVa,
            _function: GuestVa,
        ) -> u64 {
            naked_asm!(
                ".seh_proc {this}",
                "sub rsp, 0x28",
                ".seh_stackalloc 0x28",
                ".seh_endprologue",
                "call r9",
                "mov eax, eax",
                "add rsp, 0x28",
                "ret",
                ".seh_handler {handler}, @except",
                ".seh_endproc",
                this = sym $name,
                handler = sym $handler,
            );
        }
    };
}
calls_in_frame! {
    /// Calls a function, and gives back what it does, which has 32 bits. If it has an exception that none of its own frames takes, this frame does, and gives back
    /// [`STAYED`]. Nobody below this frame hears of that (`end_asks-crashes.json`, `caught_ends-filter.json`).
    calls_in_a_frame, stays_here
}
calls_in_frame! {
    /// The same, but the program ends with the code of such an exception, whatever it wanted to end with.
    calls_or_breaks, breaks_here
}
/// The handler of that frame.
unsafe extern "system" fn breaks_here(
    record: *mut ExceptionRecord,
    _frame: u64,
    _context: *mut Context,
    _dispatcher: *mut Dispatcher,
) -> i32 {
    // SAFETY: our own search says the record.
    breaks(unsafe { (*record).code })
}
/// The function had an exception. No function can give this back.
pub(crate) const STAYED: u64 = 1 << 32;
/// Where the program goes on then, in the frame of [`calls_in_a_frame`].
#[unsafe(naked)]
unsafe extern "system" fn has_stayed() {
    naked_asm!("mov rax, {stayed}", "add rsp, 0x28", "ret", stayed = const STAYED)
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
