//! How a program gets into its space. The host has laid it out: here is only a list of parts. Their bytes are in a file that all launches of the
//! program share, and a few come with the launch.
use crate::{
    clock::{self, Face},
    door::range,
    memory::{self, Kept, Kind},
    regs::NtRegs,
    threads::ThreadNr,
};
use carrick_arch::{Arch, Rights, UserVa};
use carrick_files::{Asker, FileEnd, Name, Node, ReadEnd};
use carrick_kernel::{ClockMemory, Cx};
use carrick_mem::{AccessError, Bytes, Sys, Transfer};
use carrick_nt_abi::{NtHandle, PageKind, Protection};
use carrick_nt_payload::{FileLen, Image, MayLack, PROGRAM, Part, Read, Reading, Region, Stretch};
use carrick_sync::Until;
use carrick_wire::{StartError, check, index, wrong};

/// While its bytes go there.
const WRITE: Protection = Protection::of(PageKind::Write);
/// What a program hears of a part's rights, and what the CPU allows.
fn protection(rights: Option<Rights>) -> Protection {
    Protection::of(match rights.map(|its| (its.write, its.execute)) {
        None => PageKind::Nothing,
        Some((false, false)) => PageKind::Read,
        Some((true, false)) => PageKind::Write,
        Some((false, true)) => PageKind::RunRead,
        Some((true, true)) => PageKind::RunWrite,
    })
}
/// The kernel copies so many bytes, and then others get a turn, and a kill is heard.
const IN_A_STEP: u64 = 64 << 10;
/// The list makes no sense, or its file does.
const REFUSED: StartError = StartError::BadProgram;

/// If it fails, some of the program may be there already. It goes with its space.
///
/// `what` is the list of parts, and the root of the image that has their bytes.
pub(crate) fn load<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: (&Bytes<S>, Option<&Node<S>>),
    regions: &Kept<S>,
    (number, its_file): (ThreadNr, NtHandle),
    clock: &ClockMemory<S, Face>,
) -> Result<(), StartError>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let (payload, root) = what;
    let image = list_of(cx, payload)?;
    let (file, may_lack) = file(cx, root.ok_or(REFUSED)?, &image)?;
    if !wrong!(NobodySeesTheClock) {
        clock::load(cx, regions, clock)?
    }
    for part in image.parts() {
        put(cx, regions, &file, (&image, &part))?
    }
    let start = image.start();
    cx.extra(|extra| <S::A as Arch>::Regs::begins_with(extra, start.thread));
    *cx.regs() = NtRegs::begins(start, number, its_file, may_lack);
    Ok(())
}
/// So many parts are looked at, and then others get a turn.
const PORTION: u64 = 64;
/// Bare: a payload, as anybody may have written it.
pub(crate) fn list_of<'a, S: Sys>(
    cx: &mut Cx<'_, S>,
    payload: &'a [u8],
) -> Result<Image<'a>, StartError> {
    let mut reading = Reading::new(payload).ok_or(REFUSED)?;
    loop {
        match reading.goes_on(PORTION).ok_or(REFUSED)? {
            Read::All(image) => return Ok(image),
            Read::More(its) => reading = its,
        }
        if !wrong!(AListIsOneStep) {
            cx.breathe().map_err(|_| StartError::Killed)?
        }
    }
}
/// The one that has the bytes that all launches share, and what stands there for each program. Whether it's long enough is known before any page is there.
fn file<S: Sys>(
    cx: &mut Cx<'_, S>,
    root: &Node<S>,
    needs: &Image<'_>,
) -> Result<(Node<S>, MayLack), StartError> {
    let name = Name::new(PROGRAM.as_bytes()).map_err(|_| REFUSED)?;
    let by = Asker::nobody(&cx.me);
    let there = root.lookup(&mut cx.at, &by, name, Until::default());
    let file = there.map_err(refused)?.ok_or(StartError::NotFound)?;
    let (len, may_lack) = facts_of(cx, &file)?;
    if wrong!(ACutIsFoundLate) {
        return Ok((file, may_lack));
    }
    let all_there = needs.is_in(len) || wrong!(ACutProgramStarts);
    all_there.then_some((file, may_lack)).ok_or(REFUSED)
}
/// A function of its own, because all that is known of a file is on the stack meanwhile.
#[inline(never)]
fn facts_of<S: Sys>(cx: &mut Cx<'_, S>, file: &Node<S>) -> Result<(FileLen, MayLack), StartError> {
    let its = file.attr(&mut cx.at, &Asker::nobody(&cx.me), Until::default());
    let its = its.map_err(refused)?;
    let mut may_lack = carrick_nt_payload::Kept::of(&its.owner).may_lack;
    if wrong!(EachProgramMayLackSome) {
        may_lack = MayLack(1)
    }
    Ok((FileLen(its.size), may_lack))
}
/// The program's own memory isn't as the list says.
fn not_there(why: AccessError) -> StartError {
    match why {
        AccessError::Killed(_) => StartError::Killed,
        AccessError::NoMemory => StartError::NoMemory,
        AccessError::Fault { .. } => REFUSED,
    }
}
/// Only this program ends, whatever is wrong with its file.
pub(crate) fn refused(why: FileEnd) -> StartError {
    check(!wrong!(ADamagedFileIsFatal), "every file can be read");
    match why {
        FileEnd::Ended(_) => StartError::Killed,
        FileEnd::NoMemory => StartError::NoMemory,
        FileEnd::Damaged
        | FileEnd::OtherKind
        | FileEnd::Gone
        | FileEnd::Perm
        | FileEnd::Denied
        | FileEnd::TooLong => REFUSED,
    }
}
/// Its bytes go there while it can be written to, and then it gets its own rights.
fn put<S: Sys>(
    cx: &mut Cx<'_, S>,
    regions: &Kept<S>,
    file: &Node<S>,
    (image, part): (&Image<'_>, &Part),
) -> Result<(), StartError> {
    let its = protection(part.rights);
    let at_first = if part.bytes.is_empty() { its } else { WRITE };
    let begins = part.begins.map(|begins| match begins {
        Region::File => Kind::File,
        Region::Thread if !wrong!(TheFirstStackIsOrdinary) => Kind::Thread,
        Region::Own | Region::Thread => Kind::Own,
        Region::Nobody => Kind::Nobody,
    });
    memory::put(cx, regions, (part.pages, at_first), begins)?;
    fill(cx, file, (image, part))?;
    if its != at_first {
        memory::becomes_ready(cx, part.pages, its)?
    }
    Ok(())
}
/// Others get a turn at least once, also if it has no bytes.
fn fill<S: Sys>(
    cx: &mut Cx<'_, S>,
    file: &Node<S>,
    (image, part): (&Image<'_>, &Part),
) -> Result<(), StartError> {
    if part.bytes.is_empty() {
        if wrong!(AnEmptyPartIsNoStep) {
            return Ok(());
        }
        return cx.breathe().map_err(|_| StartError::Killed);
    }
    match image.brought(part) {
        Some(bytes) => bring(cx, bytes, part.pages.start),
        None => copy(cx, file, part.bytes, part.pages.start),
    }
}
/// What only this launch has. Its place is free again as soon as the program has begun.
///
/// Bare: what goes into the program's memory.
fn bring<S: Sys>(cx: &mut Cx<'_, S>, bytes: &[u8], to: UserVa) -> Result<(), StartError> {
    let mut to = range(to.get(), bytes.len()).ok_or(REFUSED)?;
    for some in bytes.chunks(index(IN_A_STEP)) {
        let (place, behind) = to.split_at(some.len()).ok_or(REFUSED)?;
        let mut into = Transfer::new(&cx.space, place);
        let done = into.put_bytes(&mut cx.at, &cx.me, some);
        done.map_err(not_there)?;
        if !wrong!(ItsOwnBytesAreNoStep) {
            cx.breathe().map_err(|_| StartError::Killed)?
        }
        to = behind
    }
    Ok(())
}
/// Straight from the file to the program. Nothing is held between two steps.
fn copy<S: Sys>(
    cx: &mut Cx<'_, S>,
    file: &Node<S>,
    bytes: Stretch,
    to: UserVa,
) -> Result<(), StartError> {
    let mut to = range(to.get(), index(bytes.len())).ok_or(REFUSED)?;
    let mut bytes = bytes;
    loop {
        let (some, rest) = bytes.split(IN_A_STEP);
        let len = index(some.len());
        let (place, behind) = to.split_at(len).ok_or(REFUSED)?;
        let mut into = Transfer::new(&cx.space, place);
        let got = file.read(&mut cx.at, &cx.me, some.from(), &mut into, Until::default());
        let got = got.map_err(|why| match why {
            ReadEnd::File(why) => refused(why),
            ReadEnd::Memory(why) => not_there(why),
        })?;
        // An image never gets shorter. Another kind of file could.
        if got != len && !wrong!(ACutProgramStarts) {
            return Err(REFUSED);
        }
        let is_last = rest.is_empty();
        if is_last && wrong!(AShortPartIsNoStep) {
            return Ok(());
        }
        if !wrong!(ALongProgramIsDeaf) {
            cx.breathe().map_err(|_| StartError::Killed)?
        }
        if is_last {
            return Ok(());
        }
        (bytes, to) = (rest, behind)
    }
}
#[cfg(test)]
mod tests;
