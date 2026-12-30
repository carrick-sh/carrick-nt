//! Slots whose values are told to a function of the program's (`FlsAlloc`). Who hears what is in `carrick-nt-user`. Here are the threads' rows, and the calls.
//!
//! **Order:** the slots' functions hear before anything that a file has for the end of a thread or of the program (`left_behind.json`, `left_behind-values.json`).
use crate::{
    carrick_allocate, carrick_wake_watchers,
    threads::{block, carrick_waits_for_lock},
};
use carrick_nt_abi::{GuestVa, NtStatus, ThreadSlots};
use carrick_nt_user::{
    Awake, FiberSlot, FiberSlots, FiberValues, Naps, Patience, Shared64, Wakes, Word, FIBER_SLOTS,
};
use core::arch::naked_asm;

static SLOTS: FiberSlots<Shared64> =
    FiberSlots::new([const { FiberSlot::new(Shared64::new(0), Shared64::new(0)) }; FIBER_SLOTS]);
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
/// Where a thread sleeps that gives a slot back.
///
/// **Once the program is ending, all other threads are gone,** and one of them may have been in the slot's function. Whoever wants to sleep then ends the program right there, as with a small lock
/// (`slot_leaves-over.json`). Whoever sleeps already as that begins is gone with the others.
struct Kernel;
impl Naps<Shared64> for Kernel {
    fn naps(&self, at: &Shared64, was: u32, _: Patience) -> Awake {
        /// The lower half of the word, which comes first in memory.
        const HALF: u32 = 4;
        carrick_waits_for_lock(at_word(at), was.into(), HALF);
        Awake::LooksAgain
    }
    fn wakes(&self, at: &Shared64, whom: Wakes) {
        // SAFETY: only the address counts, and nobody touches what is there.
        let _ = unsafe { carrick_wake_watchers(at_word(at), (whom == Wakes::All).into()) };
    }
}
fn at_word(its: &Shared64) -> GuestVa {
    GuestVa::new(core::ptr::from_ref(its) as u64)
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
/// This thread ends, or the program does on this one. No other thread's values are told (`left_behind-values.json`). Its row stays its own: what hears of the end after the slots can still
/// ask for a value, and set one.
pub(crate) fn hear_of_the_end() {
    let Some(its) = my_row() else { return };
    SLOTS.ends(its, &Kernel, tells)
}
/// Nothing of the program's runs on this thread any more. Its row is for the next one, and what was set after the slots had heard is told to nobody.
pub(crate) fn has_ended() {
    let Some(its) = my_row() else { return };
    // SAFETY: as above.
    unsafe { *its_place() = GuestVa::NULL }
    its.is_free_again(&Kernel)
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
        .is_some_and(|index| SLOTS.goes_back(index, rows(), &Kernel, tells))
        .into()
}
/// `FlsGetValue`. 0 if there is no such slot, and also if this thread has never set a value in any (`left_behind.json`).
#[no_mangle]
unsafe extern "system" fn carrick_tell_slot(index: u32, to: *mut u64) -> u32 {
    let (Some(index), Some(its)) = (SLOTS.number(index), my_row()) else {
        return 0;
    };
    let value = its.value(index);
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
