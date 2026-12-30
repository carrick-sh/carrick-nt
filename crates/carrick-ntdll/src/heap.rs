//! The heap of the process, for `kernel32`. Which block belongs to whom, `carrick_nt_user` knows. Here are its memory and the program's bytes.
//!
//! A region for the short blocks is there before the first thread: our loader makes it. A long block has memory of its own.
//!
//! If the program has broken its heap, it ends with `0xc0000374`: "STATUS_HEAP_CORRUPTION" in "NTSTATUS Values" ([MS-ERREF], 2.3.1). If it's on its
//! way out already, the call only fails, and the program goes on ([`whole`]).
use crate::{
    asks, carrick_allocate, carrick_free, exceptions::carrick_fail_fast, threads::our_parameters,
};
use carrick_nt_abi::{GuestVa, NtServiceId, NtStatus};
use carrick_nt_user::{
    with_its_head, Blocks, Broken, Head, Lies, Moves, Place, Region, Shared64, Short,
};
use core::arch::asm;

static BLOCKS: Blocks<Shared64> = Blocks::new();

/// The region begins there.
struct Whole(GuestVa);
impl Whole {
    fn of_the_process() -> Whole {
        // SAFETY: nobody changes it.
        Whole(unsafe { (*our_parameters()).heap })
    }
    /// The head of a block that the program says it has. If it's no block, the program may fail here, as with any wrong address.
    fn before(&self, block: GuestVa) -> Result<(Lies, Head<'_, Shared64>), Broken> {
        let lies = Lies::before(self.0, block)?;
        let head = match lies {
            Lies::At(place) => BLOCKS.head(self, place)?,
            Lies::Alone(at) => Head::new(words(at), lies),
        };
        Ok((lies, head))
    }
}
impl Region for Whole {
    type Word = Shared64;
    fn head(&self, at: Place) -> &[Shared64; 2] {
        words(GuestVa(self.0.as_u64() + at.bytes()))
    }
    fn end(&self) -> Place {
        Place::END
    }
}
/// The 16 bytes there.
fn words<'a>(at: GuestVa) -> &'a [Shared64; 2] {
    // SAFETY: a head is at a multiple of 16, everybody changes it only as these two words, and any bytes are right for them.
    unsafe { &*(at.as_u64() as *const [Shared64; 2]) }
}
/// `None`: the heap is broken, and the program is on its way out. Windows lets it go on then, and the program ends with its own code
/// (`end_breaks-heap.json`). Before that a broken heap ends it here.
fn whole<T>(what: Result<T, Broken>) -> Option<T> {
    const CORRUPTION: u32 = 0xc000_0374;
    if let Ok(its) = what {
        return Some(its);
    }
    let (_, [_, is_ending]) = asks(NtServiceId::TellsFilter, [0; 4]);
    if is_ending == 0 {
        carrick_fail_fast(CORRUPTION)
    }
    None
}

/// `GetProcessHeap`.
#[no_mangle]
extern "system" fn carrick_heap() -> GuestVa {
    Whole::of_the_process().0
}
/// `HeapAlloc`: how long, and whether all of it has to be 0. Null if there is no room.
///
/// Bare: a count of bytes, and a word that is 0 or not.
#[no_mangle]
pub(crate) extern "system" fn carrick_heap_take(len: u64, zeros: u32) -> GuestVa {
    let region = Whole::of_the_process();
    let Some(short) = Short::of(len) else {
        return a_long_one(&region, len).unwrap_or(GuestVa::NULL);
    };
    let Some(Some(its)) = whole(BLOCKS.take(&region, short)) else {
        return GuestVa::NULL;
    };
    let block = Lies::At(its).block(region.0);
    if zeros != 0 {
        fills_with_zeros(block, 0, len)
    }
    block
}
/// New memory is all zeros.
fn a_long_one(region: &Whole, len: u64) -> Option<GuestVa> {
    const COMMIT_AND_RESERVE: u32 = 0x3000;
    const READ_AND_WRITE: u32 = 4;
    let bytes = with_its_head(len)?;
    let mut at = GuestVa::NULL;
    // SAFETY: it's a new region.
    let done = unsafe {
        carrick_allocate(
            GuestVa::NULL,
            bytes,
            COMMIT_AND_RESERVE,
            READ_AND_WRITE,
            &mut at,
        )
    };
    if done != NtStatus::STATUS_SUCCESS {
        return None;
    }
    let lies = Lies::Alone(at);
    Head::new(words(at), lies).is_a_long_one(len);
    Some(lies.block(region.0))
}
/// `HeapFree`. 0 if the program doesn't have this block, and is on its way out.
#[no_mangle]
pub(crate) extern "system" fn carrick_heap_back(block: GuestVa) -> u32 {
    whole(goes_back(&Whole::of_the_process(), block))
        .is_some()
        .into()
}
fn goes_back(region: &Whole, block: GuestVa) -> Result<(), Broken> {
    const RELEASE: u32 = 0x8000;
    let (lies, head) = region.before(block)?;
    match lies {
        Lies::At(place) => BLOCKS.back(region, place),
        Lies::Alone(at) => {
            head.ends_as_a_long_one()?;
            // SAFETY: of all who give it back, only one comes here.
            let done = unsafe { carrick_free(at, 0, RELEASE) };
            (done == NtStatus::STATUS_SUCCESS)
                .then_some(())
                .ok_or(Broken)
        }
    }
}
/// `HeapSize`. All bits are set if the program doesn't have this block, and is on its way out.
///
/// Bare: a count of bytes.
#[no_mangle]
extern "system" fn carrick_heap_tell(block: GuestVa) -> u64 {
    let region = Whole::of_the_process();
    let len = region.before(block).and_then(|(_, head)| head.wanted());
    whole(len).unwrap_or(u64::MAX)
}
/// `HeapReAlloc`: a block, how long it should be, whether the new bytes have to be 0, whether it has to stay where it is, and where the block's new
/// address goes. If there is no room, it's as before. If the program doesn't have this block and is on its way out, Windows says that it can't write
/// there (`end_asks-heap.json`).
///
/// Bare: a count of bytes, and two words that are 0 or not.
#[no_mangle]
unsafe extern "system" fn carrick_heap_change(
    block: GuestVa,
    len: u64,
    zeros: u32,
    stays: u32,
    to: *mut GuestVa,
) -> NtStatus {
    match whole(changes(block, len, zeros != 0, stays != 0)) {
        None => NtStatus::STATUS_ACCESS_VIOLATION,
        Some(GuestVa::NULL) => NtStatus::STATUS_NO_MEMORY,
        Some(its) => {
            // SAFETY: our `kernel32` has it on its stack.
            unsafe { to.write(its) }
            NtStatus::STATUS_SUCCESS
        }
    }
}
/// Bare: a count of bytes.
fn changes(block: GuestVa, len: u64, zeros: bool, stays: bool) -> Result<GuestVa, Broken> {
    let region = Whole::of_the_process();
    let (_, head) = region.before(block)?;
    let was = head.wanted()?;
    let moves = if stays {
        Moves::ItHasNoRoom
    } else {
        Moves::ItFitsBetter
    };
    let mut its = block;
    if !head.becomes(len, moves)? {
        if stays {
            return Ok(GuestVa::NULL);
        }
        its = carrick_heap_take(len, 0);
        if its.is_null() {
            // A shorter one can always stay.
            let done = head.becomes(len, Moves::ItHasNoRoom)?;
            return Ok(if done { block } else { GuestVa::NULL });
        }
        copies(block, its, was.min(len));
        goes_back(&region, block)?
    }
    if zeros && len > was {
        fills_with_zeros(its, was, len)
    }
    Ok(its)
}
/// Bare: counts of bytes.
fn fills_with_zeros(block: GuestVa, from: u64, to: u64) {
    // SAFETY: the block has room for so many, and belongs to whoever asks.
    unsafe {
        asm!(
            "rep stosb",
            inout("rdi") block.as_u64() + from => _,
            inout("rcx") to - from => _,
            in("al") 0u8,
            options(nostack, preserves_flags)
        )
    }
}
/// Bare: a count of bytes.
fn copies(from: GuestVa, to: GuestVa, len: u64) {
    // SAFETY: both blocks have room for so many, and no byte is in both.
    unsafe {
        asm!(
            "rep movsb",
            inout("rdi") to.as_u64() => _,
            inout("rsi") from.as_u64() => _,
            inout("rcx") len => _,
            options(nostack, preserves_flags)
        )
    }
}
