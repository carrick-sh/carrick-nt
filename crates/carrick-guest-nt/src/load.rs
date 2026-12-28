//! How a program gets into its space. The host has laid it out: here is only a list of parts.
use crate::{
    door::range,
    memory::{self, Kept, Kind},
    regs::NtRegs,
    threads::ThreadNr,
};
use carrick_arch::{Arch, Rights};
use carrick_kernel::{Cx, Launch};
use carrick_mem::{AccessError, Sys, Transfer};
use carrick_nt_abi::{PageKind, Protection};
use carrick_nt_payload::{Image, Part, Region};
use carrick_wire::{StartError, wrong};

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
/// The kernel copies so many bytes, and then a kill is heard.
const IN_A_STEP: usize = 512;

/// If it fails, some of the program may be there already. It goes with its space.
pub(crate) fn load<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: &Launch<S>,
    regions: &Kept<S>,
    number: ThreadNr,
) -> Result<(), StartError>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let image = Image::read(&what.payload).ok_or(StartError::BadProgram)?;
    for part in image.parts() {
        put(cx, regions, &part)?
    }
    let start = image.start();
    cx.extra(|extra| <S::A as Arch>::Regs::begins_with(extra, start.thread));
    *cx.regs() = NtRegs::begins(start, number);
    Ok(())
}
/// Its bytes go there while it can be written to, and then it gets its own rights.
fn put<S: Sys>(cx: &mut Cx<'_, S>, regions: &Kept<S>, part: &Part<'_>) -> Result<(), StartError> {
    let its = protection(part.rights);
    let at_first = if part.bytes.is_empty() { its } else { WRITE };
    let begins = part.begins.map(|begins| match begins {
        Region::File => Kind::File,
        Region::Thread if !wrong!(TheFirstStackIsOrdinary) => Kind::Thread,
        Region::Own | Region::Thread => Kind::Own,
    });
    memory::put(cx, regions, (part.pages, at_first), begins)?;
    let place = range(part.pages.start.get(), part.bytes.len()).ok_or(StartError::BadProgram)?;
    let mut to = Transfer::new(&cx.space, place);
    for some in part.bytes.chunks(IN_A_STEP) {
        to.put_bytes(&mut cx.at, &cx.me, some)
            .map_err(|why| match why {
                AccessError::Killed(_) => StartError::Killed,
                AccessError::NoMemory => StartError::NoMemory,
                AccessError::Fault { .. } => StartError::BadProgram,
            })?;
    }
    if its != at_first {
        memory::becomes_ready(cx, part.pages, its)?
    }
    Ok(())
}
