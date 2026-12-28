//! How a program gets into its space. The host has laid it out: here is only a list of parts.
use crate::{door::range, regs::NtRegs, threads::ThreadNr};
use carrick_arch::{Arch, Rights, VaRange};
use carrick_kernel::{Cx, Launch};
use carrick_mem::{AccessError, Allowed, MapError, Mapped, Mark, NewMapping, Sys, Transfer};
use carrick_nt_payload::{Image, Part};
use carrick_wire::StartError;

const WRITE: Rights = Rights {
    write: true,
    execute: false,
};
/// The kernel copies so many bytes, and then a kill is heard.
const IN_A_STEP: usize = 512;

/// If it fails, some of the program may be there already. It goes with its space.
pub(crate) fn load<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: &Launch<S>,
    number: ThreadNr,
) -> Result<(), StartError>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let image = Image::read(&what.payload).ok_or(StartError::BadProgram)?;
    for part in image.parts() {
        put(cx, &part)?
    }
    let start = image.start();
    cx.extra(|extra| <S::A as Arch>::Regs::begins_with(extra, start.thread));
    *cx.regs() = NtRegs::begins(start, number);
    Ok(())
}
/// Its bytes go there while it can be written to, and then it gets its own rights.
fn put<S: Sys>(cx: &mut Cx<'_, S>, part: &Part<'_>) -> Result<(), StartError> {
    let at_first = if part.bytes.is_empty() {
        part.rights
    } else {
        Some(WRITE)
    };
    map(cx, part.pages, at_first)?;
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
    if part.rights == at_first {
        return Ok(());
    }
    allow(cx, part.pages, part.rights)?;
    Ok(())
}
/// New pages, all of them zero.
fn map<S: Sys>(cx: &mut Cx<'_, S>, pages: VaRange, rights: Option<Rights>) -> Result<(), MapError> {
    let (at, me) = (&mut cx.at, &cx.me);
    let new = NewMapping {
        rights,
        mark: Mark::default(),
        what: Mapped::Private(None),
    };
    cx.space
        .change(at, me, |all, at| all.map(at, me, pages, new))
}
fn allow<S: Sys>(
    cx: &mut Cx<'_, S>,
    pages: VaRange,
    rights: Option<Rights>,
) -> Result<(), MapError> {
    let (at, me) = (&mut cx.at, &cx.me);
    cx.space.change(at, me, |all, at| {
        all.protect(at, me, pages, |part| {
            let mark = part.mark;
            Some(Allowed { rights, mark })
        })
    })
}
