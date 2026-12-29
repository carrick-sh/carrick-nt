//! Slots whose values are told to a function of the program's (`FlsAlloc`). Who hears what is in `carrick-nt-user`. Here are the threads' rows, and the calls.
//!
//! **Order:** the slots' functions hear before anything that a file has for the end of a thread or of the program (`left_behind.json`, `left_behind-values.json`).
use crate::{carrick_allocate, threads::block};
use carrick_nt_abi::{
    exception::{Context, Dispatcher, ExceptionRecord},
    GuestVa, NtStatus, ThreadSlots,
};
use carrick_nt_user::{FiberSlots, FiberValues, Shared64, Word, FIBER_SLOTS};
use core::arch::naked_asm;

static SLOTS: FiberSlots<Shared64> = FiberSlots::new([const { Shared64::new(0) }; FIBER_SLOTS]);
type Row = FiberValues<Shared64>;
/// Where the first row is, or 0.
static ROWS: Shared64 = Shared64::new(0);

fn row_at(place: &Shared64) -> Option<&'static Row> {
    let at = place.now() as *const Row;
    // SAFETY: a row that hangs here once stays for as long as the program.
    unsafe { at.as_ref() }
}
/// All rows, from the oldest to the newest.
fn rows() -> impl Iterator<Item = &'static Row> {
    core::iter::successors(row_at(&ROWS), |its| row_at(&its.next))
}
/// Where this thread's block says which row it has.
fn its_place() -> *mut GuestVa {
    // SAFETY: each thread begins with its block, and nobody else touches it.
    unsafe {
        let slots = block().byte_add(ThreadSlots::AT).cast::<ThreadSlots>();
        &raw mut (*slots).told
    }
}
fn my_row() -> Option<&'static Row> {
    // SAFETY: as above. What stands there is null or a row.
    unsafe { ((*its_place()).as_u64() as *const Row).as_ref() }
}
/// This thread's row. If it has none, it takes one of a thread that is gone, or a new one goes behind all others. `None` if there is no memory for it.
fn my_row_or_a_new_one() -> Option<&'static Row> {
    if let Some(its) = my_row() {
        return Some(its);
    }
    let its = match rows().find(|its| its.is_mine_now()) {
        Some(its) => its,
        None => hangs(new_row()?),
    };
    // SAFETY: as above.
    unsafe { *its_place() = place(its) }
    Some(its)
}
fn place(of: &Row) -> GuestVa {
    GuestVa::new(core::ptr::from_ref(of) as u64)
}
/// It's this thread's from the beginning. Pages come with their first touch, so a row needs only as much memory as its thread uses.
fn new_row() -> Option<&'static Row> {
    const COMMIT_AND_RESERVE: u32 = 0x3000;
    const READ_AND_WRITE: u32 = 4;
    let mut at = GuestVa::NULL;
    let bytes = size_of::<Row>() as u64;
    // SAFETY: it's a new region. Zeros are a row that nobody has.
    unsafe {
        let how = (COMMIT_AND_RESERVE, READ_AND_WRITE);
        let done = carrick_allocate(GuestVa::NULL, bytes, how.0, how.1, &mut at);
        let its = (done == NtStatus::STATUS_SUCCESS).then(|| &*(at.as_u64() as *const Row));
        its.filter(|its: &&Row| its.is_mine_now())
    }
}
/// From now on others find it.
fn hangs(its: &'static Row) -> &'static Row {
    let mut last = &ROWS;
    loop {
        match last.goes(0, place(its).as_u64()) {
            Ok(()) => return its,
            // Another one hangs here.
            Err(_) => match row_at(last) {
                Some(other) => last = &other.next,
                None => return its,
            },
        }
    }
}
/// Calls the program's function: `PFLS_CALLBACK_FUNCTION`.
#[unsafe(naked)]
unsafe extern "system" fn calls(_value: u64, _function: GuestVa) {
    naked_asm!("jmp rdx")
}
fn tells(function: GuestVa, value: u64) {
    // SAFETY: the program has said that this is its function.
    unsafe { calls(value, function) }
}
/// The same for one of this thread's own values, as it ends. Its slot says the value meanwhile. If the function is left with an exception or a `longjmp`, this frame hears of it, and the slot
/// doesn't say it any more, however deep the thread is on its stack later.
#[unsafe(naked)]
unsafe extern "system" fn calls_in_a_frame(_value: u64, _function: GuestVa) {
    naked_asm!(
        ".seh_proc {this}",
        "sub rsp, 0x28",
        ".seh_stackalloc 0x28",
        ".seh_endprologue",
        "call rdx",
        "nop",
        "add rsp, 0x28",
        "ret",
        ".seh_handler {handler}, @unwind",
        ".seh_endproc",
        this = sym calls_in_a_frame,
        handler = sym is_left,
    )
}
/// The handler of that frame. It's asked only as the frame is left.
unsafe extern "system" fn is_left(
    _record: *mut ExceptionRecord,
    _frame: u64,
    _context: *mut Context,
    _dispatcher: *mut Dispatcher,
) -> i32 {
    /// `ExceptionContinueSearch`.
    const GOES_ON: i32 = 1;
    if let Some(its) = my_row() {
        its.is_left()
    }
    GOES_ON
}
fn tells_its_own(function: GuestVa, value: u64) {
    // SAFETY: as above.
    unsafe { calls_in_a_frame(value, function) }
}
/// Where this thread is on its stack, or null if it's on another one than its block says.
fn here(on_the_stack: &u64) -> GuestVa {
    let at = GuestVa::new(core::ptr::from_ref(on_the_stack) as u64);
    // SAFETY: as in `its_place`.
    let above = unsafe { (*block()).stack_base };
    if at.as_u64() < above.as_u64() {
        at
    } else {
        GuestVa::NULL
    }
}
/// This thread ends, or the program does on this one. No other thread's values are told (`left_behind-values.json`). Its row stays its own: what hears of the end after the slots can still
/// ask for a value, and set one.
#[inline(never)]
pub(crate) fn hear_of_the_end() {
    let Some(its) = my_row() else { return };
    let below = 0;
    its.tells_from(here(&below));
    SLOTS.ends(its, tells_its_own)
}
/// Nothing of the program's runs on this thread any more. Its row is for the next one, and what was set after the slots had heard is told to nobody.
pub(crate) fn has_ended() {
    let Some(its) = my_row() else { return };
    // SAFETY: as above.
    unsafe { *its_place() = GuestVa::NULL }
    its.is_free_again()
}
/// Whether somebody would hear of the program's end on this thread.
pub(crate) fn somebody_hears() -> bool {
    my_row().is_some_and(|its| SLOTS.has_somebody_for(its))
}

/// What `FlsAlloc` says if there is none: `FLS_OUT_OF_INDEXES`.
const NO_SLOT: u32 = u32::MAX;
/// `FlsAlloc`: a function or null.
#[no_mangle]
extern "system" fn carrick_take_slot(function: GuestVa) -> u32 {
    let function = (!function.is_null()).then_some(function);
    let its = SLOTS.takes(function);
    its.and_then(|index| u32::try_from(index).ok())
        .unwrap_or(NO_SLOT)
}
/// `FlsFree`. 0 if the program doesn't have it.
#[no_mangle]
extern "system" fn carrick_give_slot_back(index: u32) -> u32 {
    let index = SLOTS.number(index);
    index
        .is_some_and(|index| SLOTS.goes_back(index, rows(), tells))
        .into()
}
/// `FlsGetValue`. 0 if there is no such slot, and also if this thread has never set a value in any (`left_behind.json`).
#[no_mangle]
unsafe extern "system" fn carrick_tell_slot(index: u32, to: *mut u64) -> u32 {
    let (Some(index), Some(its)) = (SLOTS.number(index), my_row()) else {
        return 0;
    };
    let below = 0;
    let value = its.value_from(index, here(&below));
    // SAFETY: our `kernel32` has it on its stack.
    unsafe { to.write(value) }
    1
}
/// `FlsSetValue`. 0 if there is no such slot, and 2 if there is no memory.
#[no_mangle]
extern "system" fn carrick_set_slot(index: u32, value: u64) -> u32 {
    let Some(index) = SLOTS.number(index) else {
        return 0;
    };
    let Some(its) = my_row_or_a_new_one() else {
        return 2;
    };
    its.is_set(index, value);
    1
}
