//! A program starts another one.
//!
//! **What the program says is only a wish.** It names a list of parts and which of its handles go along, and nothing else: which file the parts come
//! from, the container and every right are those of the caller's own process, and there is no field in which it could say something else. Each number
//! is checked before anybody works by it.
use crate::{
    budget::Budget,
    door::{Early, not_copied, range},
    jobs, load,
    mutexes::Session,
    nt::{BeginsWith, Begun, NtThread},
    objects::{
        self, Allows, Handles, Object, Room,
        children::{Goes, goes_along},
    },
    regs::{Call, NtRegs},
    stops::{Over, Starts},
};
use carrick_arch::{Arch, UserVa};
use carrick_kernel::{Cx, Description, Forked};
use carrick_mem::{Bytes, Held, NoFork, NotTaken, Ref, Sys, Transfer, UserRange};
use carrick_nt_abi::{Along, NewProgram, NtHandle, NtStatus};
use carrick_nt_payload::Image;
use carrick_sync::{Killed, Locked, SignalsL, Until};
use carrick_wire::{StartError, received, stop, wrong};

/// What a caller has said, and only the numbers in it make sense by now.
struct Asked {
    list: UserRange,
    along: Along,
    file: NtHandle,
    starts: Starts,
}
/// Which list the caller names, and which of its handles go along.
#[inline(never)]
fn asked<S: Sys>(cx: &mut Cx<'_, S>, call: &Call) -> Result<Asked, Early> {
    let nowhere = NtStatus::STATUS_ACCESS_VIOLATION;
    let [at, suspended, ..] = call.first;
    let starts = match suspended {
        0 => Starts::AtOnce,
        1 if wrong!(ASuspendedProgramRuns) => Starts::AtOnce,
        1 => Starts::Later,
        _ => return Err(NtStatus::STATUS_INVALID_PARAMETER.into()),
    };
    let from = range(at, size_of::<NewProgram>()).ok_or(nowhere)?;
    let mut from = Transfer::new(&cx.space, from);
    let asks: Result<NewProgram, _> = received(|to| from.get(&mut cx.at, &cx.me, to));
    let asks = asks.map_err(|why| not_copied(cx, why))?;
    // Before a single byte of it is copied, or any memory is taken for that.
    let len = usize::try_from(asks.len).ok();
    let len = len.filter(|len| *len <= Image::MOST_LEN || wrong!(ADescriptionHasNoLimit));
    let len = len.ok_or(NtStatus::STATUS_NO_MEMORY)?;
    let list = range(asks.payload.as_u64(), len).ok_or(nowhere)?;
    let along = asks.along.along();
    let along = along.ok_or(NtStatus::STATUS_INVALID_PARAMETER)?;
    Ok(Asked {
        list,
        along,
        file: asks.file,
        starts,
    })
}
/// `CreateProcessW`: the last step, after our `kernel32` has put the list together.
#[inline(never)]
pub(crate) fn starts<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let Asked {
        list,
        along,
        file,
        starts,
    } = asked(cx, call)?;
    let mut its = Handles::none();
    let gone = handles(
        cx,
        &me.process.handles,
        along,
        (&mut its, &me.process.session.records),
    );
    // Behind all others, because those keep their numbers.
    let file = gone.and_then(|()| reads(cx, me, file, &mut its));
    let made = file.and_then(|file| makes(cx, me, (list, starts, file), &mut its));
    // What nobody has taken goes here, and others get a turn meanwhile.
    leaves(cx, its);
    let child = made?;
    comes(cx, me, child)
}
/// A handle of its own for the file that the new program reads itself. The open is the caller's, so a file that somebody puts under the same name meanwhile is another one. Null stays null.
#[inline(never)]
fn reads<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: NtHandle,
    its: &mut Handles<S>,
) -> Result<NtHandle, Early> {
    if file.is_null() {
        return Ok(file);
    }
    let open = me
        .process
        .handles
        .with(&mut cx.at, |all, _| all.get(file))?;
    let is_good = matches!(&open, Object::File(file) if file.may_be_a_program());
    if !is_good && !wrong!(AnyHandleIsAProgram) {
        return Err(NtStatus::STATUS_INVALID_HANDLE.into());
    }
    let room = Room::new(&mut cx.at, &me.process.session.records)?;
    open.one_more(&mut cx.at)?;
    let added = its.add(room, open.clone());
    if added.is_err() {
        objects::let_go(cx, open)?
    }
    Ok(added?)
}
/// A new program that nobody can see yet, and room for the caller's two handles. Nothing after this needs memory.
struct Child<S: Sys> {
    ready: Begun<S>,
    what: Description<S>,
    rooms: [Room<S>; 2],
}
/// The caller's list, copied once. The caller may change its own from now on.
struct Copied<S: Sys> {
    bytes: Bytes<S>,
    exceptions: UserVa,
    /// It counts for the container before anybody takes its pages, and until the description counts for itself.
    held: Held<S>,
}
/// All of it is looked at before anybody makes a program of it.
fn copied<S: Sys>(cx: &mut Cx<'_, S>, list: UserRange) -> Result<Copied<S>, Early> {
    let mut held = Held::nothing(cx.process().container().tally().clone());
    if !wrong!(ACopyCountsForNobody) {
        held.more(Bytes::<S>::pages_of(list.len()))
    }
    let bytes = cx.bytes_from(list).map_err(|why| match why {
        NotTaken::Access(why) => not_copied(cx, why),
        NotTaken::TooLong | NotTaken::NoRoom => NtStatus::STATUS_NO_MEMORY.into(),
    })?;
    let exceptions = match load::list_of(cx, &bytes) {
        Ok(image) => image.start().exceptions,
        Err(why) => return Err(not_loaded(why)),
    };
    Ok(Copied {
        bytes,
        exceptions,
        held,
    })
}
/// What the core gets of it, and what the new program does with an exception.
#[inline(never)]
fn described<S: Sys>(
    cx: &mut Cx<'_, S>,
    list: UserRange,
) -> Result<(Description<S>, UserVa), Early> {
    let Copied {
        bytes,
        exceptions,
        held,
    } = copied(cx, list)?;
    let what = Description::of(cx, bytes)?;
    drop(held);
    Ok((what, exceptions))
}
/// Copies the list, looks at all of it, and makes the program. If any of that fails, `its` handles are still there.
#[inline(never)]
fn makes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    (list, starts, file): (UserRange, Starts, NtHandle),
    its: &mut Handles<S>,
) -> Result<Child<S>, Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let (what, exceptions) = described(cx, list)?;
    let at = &mut cx.at;
    let ours = &me.process;
    let among = &ours.session.records;
    let rooms = [Room::new(at, among)?, Room::new(at, among)?];
    let ready = begins(cx, me, (exceptions, starts, file), its)?;
    Ok(Child { ready, what, rooms })
}
/// What it has from its maker, and its own first things.
#[inline(never)]
fn begins<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    (exceptions, starts, file): (UserVa, Starts, NtHandle),
    its: &mut Handles<S>,
) -> Result<Begun<S>, Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let at = &mut cx.at;
    let ours = &me.process;
    let has = BeginsWith {
        clock: ours.clock.clone(),
        session: if wrong!(NamesAreForOneProgram) {
            Session::new(ours.kind, at)?
        } else {
            ours.session.clone()
        },
        maker: Some(ours.object.clone()),
        image: ours.image.clone(),
        memory: ours.memory.with(at, |its, _| its.along()),
        exceptions: if wrong!(AFailureGoesToTheMakersPlace) {
            ours.exceptions
        } else {
            exceptions
        },
        file,
        starts,
    };
    Ok(ours.kind.begins(at, has, its)?)
}
/// **Nobody in the calling program knows of the new one before it has loaded.** Only the two places for its handles are kept free. If it can't load, the
/// caller hears why, and by then nothing of the new one is left.
///
/// **Who waits for whom.** The caller waits for the first thread of the new program, which needs nothing of the caller's: it has its own memory, its
/// own handles and its own copy of the list. The core wakes the caller. If the caller is ended meanwhile, the new program goes on, as on Windows
/// (`child_rules.json`).
#[inline(never)]
fn comes<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, child: Child<S>) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let Child { ready, what, rooms } = child;
    let Begun {
        process,
        thread,
        roles,
    } = ready;
    let handles = &me.process.handles;
    // It's in its maker's jobs before it takes a step, so none of them closes without it.
    let joined = jobs::goes_along(cx, me, &process.object);
    let launched = joined.and_then(|()| {
        cx.launch_inside(roles, what).map_err(|why| match why {
            NoFork::NoMemory => NtStatus::STATUS_NO_MEMORY.into(),
            NoFork::Killed(_) => Early::Dying,
        })
    });
    let there = launched.and_then(|ready| {
        handles.with(&mut cx.at, |all, at| {
            all.promises::<2>()?;
            // It fails only if this process is ending, or the container.
            let there = ready.commit(at, |_| Ok::<_, Killed>(()));
            there.map_err(|_: Killed| Early::Dying)
        })
    });
    let there = match there {
        Ok(Forked { process, .. }) => process,
        Err(why) => {
            // It never was, so nobody else takes its handles away, or takes it out of its jobs.
            jobs::leaves(cx, &process.object);
            let its = (process.handles).with(&mut cx.at, |its, _| {
                core::mem::replace(its, Handles::none())
            });
            leaves(cx, its);
            return Err(why);
        }
    };
    let loaded = me.stops().waits(cx, Until::default(), |cx, until| {
        if wrong!(NobodyWaitsForTheLoad) {
            return Ok(Ok(()));
        }
        there.loaded_or_gone(&mut cx.at, &cx.me, until)
    });
    let loaded = loaded.map_err(|why| match why {
        Over::Dying => Early::Dying,
        Over::Time => stop("a wait without an end is over"),
    })?;
    let two = handles.with(&mut cx.at, |all, _| {
        if let Err(why) = loaded {
            all.drops::<2>();
            return Err(not_loaded(why));
        }
        let [first, second] = rooms;
        Ok(all.keeps([
            (first, Object::Process(process.object.clone(), Allows::ALL)),
            (second, Object::Thread(thread, Allows::ALL)),
        ]))
    })?;
    cx.regs().gives(two.map(NtHandle::as_u64));
    Ok(())
}
/// What the caller hears if its list is wrong, or the program can't load.
fn not_loaded(why: StartError) -> Early {
    match why {
        StartError::NoMemory => NtStatus::STATUS_NO_MEMORY.into(),
        StartError::BadProgram
        | StartError::NoPersonality
        | StartError::NotFound
        | StartError::SharedPage => NtStatus::STATUS_INVALID_IMAGE_FORMAT.into(),
        // Only what ends the whole container, and so the caller too, or a kill of the caller itself.
        StartError::Killed => NtStatus::STATUS_PROCESS_IS_TERMINATING.into(),
    }
}
/// So many handles go before others get a turn.
const IN_ONE_STRETCH: usize = 64;
/// The handles of a program that never was.
fn leaves<S: Sys>(cx: &mut Cx<'_, S>, its: Handles<S>) {
    for (nth, held) in its.apart().enumerate() {
        let (Ok(()) | Err(_)) = objects::let_go(cx, held.object);
        if nth % IN_ONE_STRETCH == IN_ONE_STRETCH - 1 {
            // If this thread is ended meanwhile, the others still have to go.
            let (Ok(()) | Err(_)) = cx.breathe();
        }
    }
}
/// Those that the new program begins with. A handle of a list is looked at as soon as it's there, and others get a turn after each.
#[inline(never)]
fn handles<S: Sys>(
    cx: &mut Cx<'_, S>,
    ours: &Locked<Handles<S>, SignalsL, S>,
    along: Along,
    (its, among): (&mut Handles<S>, &Ref<Budget<S>>),
) -> Result<(), Early> {
    match along {
        Along::Nothing if wrong!(MarkedHandlesGoUnasked) => {
            goes_along(cx, ours, Goes::Marked, (its, among))?
        }
        Along::Nothing => {}
        Along::Marked => goes_along(cx, ours, Goes::Marked, (its, among))?,
        Along::Only { list, count } => {
            for nth in 0..count {
                let at = nth.checked_mul(size_of::<NtHandle>() as u64);
                let at = at.and_then(|at| list.as_u64().checked_add(at));
                let one = listed(cx, at.ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?)?;
                goes_along(cx, ours, Goes::These(&[one]), (its, among))?
            }
        }
    }
    Ok(())
}
/// Bare: an address, as the program has said it.
fn listed<S: Sys>(cx: &mut Cx<'_, S>, at: u64) -> Result<NtHandle, Early> {
    let from = range(at, size_of::<NtHandle>()).ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?;
    let mut from = Transfer::new(&cx.space, from);
    let its = received(|to| from.get(&mut cx.at, &cx.me, to));
    its.map_err(|why| not_copied(cx, why))
}
#[cfg(test)]
mod tests;
