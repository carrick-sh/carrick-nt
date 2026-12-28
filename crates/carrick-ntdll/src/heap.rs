//! The heap of the process, for `kernel32`. Which block belongs to whom, `carrick_nt_user` knows. Here are its memory and the program's bytes.
//!
//! A region for the short blocks is there before the first thread: our loader makes it. A long block has memory of its own.
//!
//! If the program has broken its heap, it ends with `0xc0000374`: "STATUS_HEAP_CORRUPTION" in "NTSTATUS Values" ([MS-ERREF], 2.3.1).
use crate::{
    carrick_allocate, carrick_free, exceptions::carrick_fail_fast, threads::our_parameters,
};
use carrick_nt_abi::{GuestVa, NtStatus};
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
fn whole<T>(what: Result<T, Broken>) -> T {
    const CORRUPTION: u32 = 0xc000_0374;
    what.unwrap_or_else(|Broken| carrick_fail_fast(CORRUPTION))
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
extern "system" fn carrick_heap_take(len: u64, zeros: u32) -> GuestVa {
    let region = Whole::of_the_process();
    let Some(short) = Short::of(len) else {
        return a_long_one(&region, len).unwrap_or(GuestVa::NULL);
    };
    let Some(its) = whole(BLOCKS.take(&region, short)) else {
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
/// `HeapFree`.
#[no_mangle]
extern "system" fn carrick_heap_back(block: GuestVa) {
    const RELEASE: u32 = 0x8000;
    let region = Whole::of_the_process();
    let (lies, head) = whole(region.before(block));
    match lies {
        Lies::At(place) => whole(BLOCKS.back(&region, place)),
        Lies::Alone(at) => {
            whole(head.ends_as_a_long_one());
            // SAFETY: of all who give it back, only one comes here.
            let done = unsafe { carrick_free(at, 0, RELEASE) };
            if done != NtStatus::STATUS_SUCCESS {
                whole(Err(Broken))
            }
        }
    }
}
/// `HeapSize`.
///
/// Bare: a count of bytes.
#[no_mangle]
extern "system" fn carrick_heap_tell(block: GuestVa) -> u64 {
    let region = Whole::of_the_process();
    let (_, head) = whole(region.before(block));
    whole(head.wanted())
}
/// `HeapReAlloc`: a block, how long it should be, whether the new bytes have to be 0, and whether it has to stay where it is. Null if there is no
/// room, and then it's as before.
///
/// Bare: a count of bytes, and two words that are 0 or not.
#[no_mangle]
extern "system" fn carrick_heap_change(
    block: GuestVa,
    len: u64,
    zeros: u32,
    stays: u32,
) -> GuestVa {
    let region = Whole::of_the_process();
    let (_, head) = whole(region.before(block));
    let was = whole(head.wanted());
    let moves = if stays == 0 {
        Moves::ItFitsBetter
    } else {
        Moves::ItHasNoRoom
    };
    let mut its = block;
    if !whole(head.becomes(len, moves)) {
        if stays != 0 {
            return GuestVa::NULL;
        }
        its = carrick_heap_take(len, 0);
        if its.is_null() {
            // A shorter one can always stay.
            let done = whole(head.becomes(len, Moves::ItHasNoRoom));
            return if done { block } else { GuestVa::NULL };
        }
        copies(block, its, was.min(len));
        carrick_heap_back(block)
    }
    if zeros != 0 && len > was {
        fills_with_zeros(its, was, len)
    }
    its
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
