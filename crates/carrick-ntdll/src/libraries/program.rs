//! A program whose own first thread reads its file. Another program has started it, and has looked at no more than the file's heads. So here all of it is looked at anew, and what is wrong is how the program
//! ends, as on Windows (`other_files.json`).
//!
//! **Order:** the file goes into its place, and its handle goes. Then the list of images can't be written to any more, and the thread moves from a short stack to its own. Nothing of the program's has run until then.
//!
//! It may need only our own libraries for now.
use super::*;
use crate::{
    carrick_close,
    threads::{block, program_begins},
};
use carrick_nt_abi::{AboveStacks, DataNumber, HearingFile, OurParameters};
use carrick_nt_user::AboveStack;
use carrick_pe_loader::{can_move, program_heads};
use core::arch::naked_asm;

/// Every region, every stack, and the pages below one that nobody may touch.
const STEP: u64 = 64 << 10;
/// Bare: what our kernel takes for `VirtualProtect`.
const NOBODY: u32 = 1;
const ONLY_READ: u32 = 2;
const WRITES: u32 = 4;
const PAGE: u64 = 4096;

/// How the program goes on once its file is there.
pub(crate) struct Ready {
    entry: GuestVa,
    /// Its first stack pointer.
    sp: GuestVa,
    /// The stack on which its file was read.
    old: GuestVa,
}
/// How a program ends that can't begin.
fn ends(why: Win32Error) -> NtStatus {
    match why {
        Win32Error::MOD_NOT_FOUND => NtStatus::STATUS_DLL_NOT_FOUND,
        Win32Error::PROC_NOT_FOUND => NtStatus::STATUS_ENTRYPOINT_NOT_FOUND,
        Win32Error::NOT_ENOUGH_MEMORY => NtStatus::STATUS_NO_MEMORY,
        _ => NtStatus::STATUS_INVALID_IMAGE_FORMAT,
    }
}
/// # Safety
/// Only the program's first thread comes here, once, and before anything else has a library's list or a file.
pub(crate) unsafe fn reads_itself(file: NtHandle) -> Result<Ready, NtStatus> {
    let its = reads(file);
    // Nobody needs it any more, and the program never learns of it.
    let _ = carrick_close(file);
    its
}
unsafe fn reads(file: NtHandle) -> Result<Ready, NtStatus> {
    let file_len = len_of(file).map_err(ends)?;
    let mut left = Left::ALL;
    let (heads, mut lies) = lies_there(file, file_len, &left)?;
    let joined = joins(&heads, &mut lies, file_len, &mut left, Wanted::Program);
    let (plan, _) = joined.map_err(ends)?;
    let ours = our_parameters().cast_mut();
    let data = own_data(&plan, &mut lies).map_err(ends)?;
    protects(&plan).map_err(ends)?;
    hides_holes(&plan).map_err(ends)?;
    let stack = its_stack(heads.optional.size_of_stack_reserve, data.as_ref());
    let (stack_len, above_stacks) = stack.ok_or(NtStatus::STATUS_NO_MEMORY)?;
    (*ours).left = left.words();
    (*ours).stack_len = stack_len;
    (*ours).above_stacks = above_stacks;
    knows(ours, image(&heads, &lies), data).map_err(ends)?;
    lies.stays();
    ready(
        GuestVa::new(plan.entry_point.as_u64()),
        stack_len,
        above_stacks,
    )
}
/// As [`lies`](super::lies) does it for a library, and a program goes where its file says, if it can. One that can't be moved goes there or nowhere.
unsafe fn lies_there(
    file: NtHandle,
    file_len: usize,
    left: &Left,
) -> Result<(PeHeaders, Room), NtStatus> {
    let counts = |bytes: usize| {
        let taken = left.clone().takes(Limit::Bytes, bytes);
        taken.map_err(|_| NtStatus::STATUS_NO_MEMORY)
    };
    counts(file_len)?;
    let mut first = Room::new(file_len.min(MOST_HEADS), Of::Anything).map_err(ends)?;
    super::reads(file, 0, first.bytes()).map_err(ends)?;
    let heads = program_heads(first.bytes(), file_len);
    let heads = heads.map_err(|_| NtStatus::STATUS_INVALID_IMAGE_FORMAT)?;
    let len = heads.optional.size_of_image as usize;
    counts(len)?;
    let wanted = GuestVa::new(heads.optional.image_base);
    let there = if wanted.is_null() {
        Err(NtStatus::STATUS_CONFLICTING_ADDRESSES)
    } else {
        take_image(len as u64, wanted)
    };
    let at = match there {
        Ok(at) => at,
        // Something else lies there, or no program can have the place.
        Err(NtStatus::STATUS_CONFLICTING_ADDRESSES | NtStatus::STATUS_INVALID_PARAMETER) => {
            if !can_move(&heads) {
                return Err(NtStatus::STATUS_CONFLICTING_ADDRESSES);
            }
            take_image(len as u64, GuestVa::NULL).map_err(|_| NtStatus::STATUS_NO_MEMORY)?
        }
        Err(_) => return Err(NtStatus::STATUS_NO_MEMORY),
    };
    let of = Of::Library;
    fills(file, heads, first, Room { at, len, of }).map_err(ends)
}
/// What each thread gets because the file has a `.tls` list, and who hears of it.
fn own_data(
    plan: &MappingPlan<'_>,
    lies: &mut Room,
) -> Result<Option<(HearingFile, AboveStacks)>, Win32Error> {
    let Some(tls) = &plan.tls else {
        return Ok(None);
    };
    let first = plan.first_bytes(tls).map_err(bad)?;
    let len = first.len().checked_add(tls.size_of_zero_fill.into());
    let mut above = AboveStack::default();
    let at = len.and_then(|len| above.takes(len, tls.characteristics));
    let (at, room) = at.zip(above.room()).ok_or(Win32Error::BAD_EXE_FORMAT)?;
    // It's the first file, and every other one comes late.
    plan.numbers_its_data(0, lies.bytes()).map_err(bad)?;
    let hears = HearingFile {
        image: lies.at,
        entry: GuestVa::NULL,
        functions: GuestVa::new(tls.callbacks_va.as_u64()),
        first: GuestVa::new(first.start.as_u64()),
        copied: first.len(),
        at,
        number: DataNumber(0),
    };
    let (takes, files) = (room.takes, room.files);
    Ok(Some((hears, AboveStacks { takes, files })))
}
/// What lies between two parts of the file belongs to it, and nobody may touch it.
fn hides_holes(plan: &MappingPlan<'_>) -> Result<(), Win32Error> {
    let whole = plan.image_base.as_u64() + plan.total_virtual_size;
    let begins = || {
        plan.regions
            .iter()
            .map(|its| its.virtual_range.start.as_u64())
    };
    for its in &plan.regions {
        let (at, len) = (its.virtual_range.start.as_u64(), its.virtual_range.len());
        let end = at + len.next_multiple_of(PAGE);
        // An empty part has no place of its own.
        let next = begins().filter(|next| *next > at).min().unwrap_or(whole);
        if let Some(len) = next.checked_sub(end).filter(|len| *len != 0) {
            becomes(GuestVa::new(end), len, NOBODY)?
        }
    }
    Ok(())
}
/// `CreateProcessW`: what it says of a file that it has open, before there is a program. It looks at nothing behind the heads, and whatever is wrong there is how the new program ends.
#[no_mangle]
unsafe extern "system" fn carrick_look_at_program(file: NtHandle) -> Win32Error {
    /// "ARM64 little endian" in "Machine Types".
    const ARM64: u16 = 0xaa64;
    /// "The Windows graphical user interface (GUI) subsystem". Windows starts these, and we have no windows.
    const WITH_WINDOWS: u16 = 2;
    let looks = || {
        let len = len_of(file)?;
        let mut first = Room::new(len.min(MOST_HEADS), Of::Anything)?;
        super::reads(file, 0, first.bytes())?;
        match program_heads(first.bytes(), len) {
            Ok(_) => Ok(()),
            Err(PeError::UnsupportedMachine(ARM64)) => Err(Win32Error::EXE_MACHINE_TYPE_MISMATCH),
            Err(PeError::UnsupportedSubsystem(its)) if its != WITH_WINDOWS => {
                Err(Win32Error::CHILD_NOT_COMPLETE)
            }
            Err(_) => Err(Win32Error::BAD_EXE_FORMAT),
        }
    };
    looks().err().unwrap_or(Win32Error::NONE)
}
/// How long the file wants its stacks, and what comes above each. `None` if nobody can have so much.
fn its_stack(wants: u64, data: Option<&(HearingFile, AboveStacks)>) -> Option<(u64, AboveStacks)> {
    let above = data.map_or(AboveStacks::default(), |its| its.1);
    let len = wants.max(1).checked_next_multiple_of(STEP)?;
    // SAFETY: nobody else knows of it yet.
    let longest = unsafe { (*our_parameters()).base.longest_stack };
    let fits = len.checked_add(above.takes)? <= longest;
    fits.then_some((len, above))
}
/// Our other functions find the program in the list of images, and who hears of something. From now on nobody changes those pages.
unsafe fn knows(
    ours: *mut OurParameters,
    its: LoadedImage,
    data: Option<(HearingFile, AboveStacks)>,
) -> Result<(), Win32Error> {
    ((*ours).images.as_u64() as *mut LoadedImage).write(its);
    if let Some((hears, _)) = data {
        ((*ours).hears.as_u64() as *mut HearingFile).write(hears);
        (*ours).hears_count = 1
    }
    let base = (*ours).base;
    becomes(base.images, base.images_len, ONLY_READ)
}
/// The program's own stack, as long as its file says, with the thread's data above it and the place below that nobody may touch. A program that asks where its stack begins hears just that, and Go's do
/// (`runtime/os_windows.go`, BSD licence). The thread's block says so too from now on.
unsafe fn ready(entry: GuestVa, stack_len: u64, above: AboveStacks) -> Result<Ready, NtStatus> {
    const RESERVE: u32 = 0x2000;
    const COMMIT: u32 = 0x1000;
    /// A return address, and above that 32 bytes that are the function's own to use ("x64 calling convention").
    const AS_AFTER_A_CALL: u64 = 8 + 32;
    let below = (*our_parameters()).base.stack;
    let limit = GuestVa::new(below.as_u64() + STEP);
    let mut at = GuestVa::NULL;
    for (place, len, how, its) in [
        (below, STEP, RESERVE, NOBODY),
        (limit, stack_len + above.takes, RESERVE | COMMIT, WRITES),
    ] {
        match carrick_allocate(place, len, how, its, &mut at) {
            NtStatus::STATUS_SUCCESS => {}
            why => return Err(why),
        }
    }
    let base = limit.as_u64() + stack_len;
    let old = core::mem::replace(&mut (*block()).stack_limit, limit);
    (*block()).stack_base = GuestVa::new(base);
    let sp = GuestVa::new(base - AS_AFTER_A_CALL);
    Ok(Ready { entry, sp, old })
}
/// The thread leaves the stack on which it has read the file, and the program begins.
///
/// # Safety
/// Nothing of this stack is used any more.
pub(crate) unsafe fn goes_on(its: Ready) -> ! {
    moves(its.entry, its.old, its.sp)
}
#[unsafe(naked)]
unsafe extern "system" fn moves(_entry: GuestVa, _old: GuestVa, _sp: GuestVa) -> ! {
    naked_asm!("mov rsp, r8", "jmp {is_there}", is_there = sym is_there)
}
/// Nobody is on the old stack any more.
unsafe extern "system" fn is_there(entry: unsafe extern "system" fn() -> u32, old: GuestVa) -> ! {
    const RELEASE: u32 = 0x8000;
    let _ = carrick_free(old, 0, RELEASE);
    program_begins(entry)
}
