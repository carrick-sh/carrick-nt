//! Another name for a file (`rename_rules.json`): what a program says, the way to the new folder, and the one question to the tree.
//!
//! **The look and the change are one hold.** The tree finds both names and asks, and our table answers in there. So nobody opens the file that is replaced between the two, and nobody makes one of the
//! new name.
//!
//! A folder with something in it gets another name if nothing below it is open. The table knows that in the same hold.
use super::{
    asked::here_is,
    made::{are, in_bytes, kept, no_change, us},
    *,
};
use crate::open_names::{now_is, the_name};
use carrick_files::{Change, ChangeEnd, IfThere, Refused, SeenMove, SeenThere, Stamps, Target};
use carrick_nt_abi::{RenameFlags, RenameHead, UserLength};
use carrick_nt_user::{
    changes::{Event, Renames, Sets, What, touches},
    open_names::{There, To, renames},
};
use carrick_wire::WallTime;

/// Where a program says it, and how long that is.
///
/// Bare: an address as the program has written it.
pub(super) type Said = (u64, UserLength);
/// Where the name comes.
struct Way<S: Sys> {
    folder: Node<S>,
    /// Where the path below a root has ended. `None` without one: then it's the folder where the file is now, as far as its handle knows.
    stands: Option<Stands>,
}
/// The file or the folder of this handle gets another name.
#[inline(never)]
pub(super) fn gets_a_name<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    what: Sets,
    said: Said,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let (asked, path) = is_said(cx, what, said)?;
    let mut name = OneName::NONE;
    goes_there(cx, me, file, (path, &mut name, asked))?;
    if file.is_folder() {
        return Ok(());
    }
    is_unsaved(cx, me.stops(), file)
}
/// The way to the new folder, the move, and then the folder isn't needed any more.
#[inline(never)]
fn goes_there<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    (path, name, asked): (UserRange, &mut OneName, Renames),
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let to = match asked.root {
        Some(root) => below(cx, me, root, (path, &mut *name), asked)?,
        None => beside(cx, file, (path, &mut *name))?,
    };
    let moved = moves(cx, me, file, (&to, name, asked));
    if let Some(stands) = to.stands {
        stands.ends(&mut me.process.session.table(&mut cx.at))
    }
    moved
}
/// The head of the record, and where its name is.
#[inline(never)]
fn is_said<S: Sys>(
    cx: &mut Cx<'_, S>,
    what: Sets,
    (record, len): Said,
) -> Result<(Renames, UserRange), Early> {
    let head: RenameHead = asked::copied(cx, record)?;
    let asked = if what == Sets::Name {
        Renames::of_the_old(len, head)?
    } else {
        Renames::of(len, head)?
    };
    let at = record.checked_add(RenameHead::NAME_AT as u64);
    let bytes = asked.units.saturating_mul(size_of::<u16>());
    let path = at.and_then(|at| range(at, bytes));
    Ok((asked, path.ok_or(NtStatus::STATUS_ACCESS_VIOLATION)?))
}
/// A name alone, in the folder where the file is.
#[inline(never)]
fn beside<S: Sys>(
    cx: &mut Cx<'_, S>,
    file: &File<S>,
    (path, name): (UserRange, &mut OneName),
) -> Result<Way<S>, Early> {
    Path::of(path).next_name(cx, name)?;
    if name.goes_on {
        // A whole path is for nobody on our way.
        return Err(if name.len == 0 {
            Early::Unwritten
        } else {
            NtStatus::STATUS_OBJECT_NAME_INVALID.into()
        });
    }
    let above = file.listed.as_ref().map(|its| its.above.clone());
    // Only a folder has none.
    Ok(Way {
        folder: above.ok_or(Early::Unwritten)?,
        stands: None,
    })
}
/// A path below the folder of this handle.
#[inline(never)]
fn below<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    root: NtHandle,
    (path, name): (UserRange, &mut OneName),
    asked: Renames,
) -> Result<Way<S>, Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let refused = NtStatus::STATUS_INVALID_PARAMETER;
    let session = &me.process.session;
    // It's large, so it's in our stack once.
    let mut here = here_is(cx, me, root);
    let here = match here {
        Ok(ref mut here) => here,
        Err(why) => return Err(why),
    };
    let went = walks(cx, (session, me.stops()), (&mut *here, name), path, refused);
    match is_right((went, here), name, asked) {
        Ok(()) => Ok(Way {
            folder: here.node.clone(),
            stands: Some(mem::replace(&mut here.stands, Stands::AtTheTop)),
        }),
        Err(why) => {
            here.stands_nowhere(cx, session);
            Err(why)
        }
    }
}
/// Whether a name can come where the way has ended.
fn is_right<S: Sys>(
    (went, here): (Result<Went, Early>, &Here<S>),
    name: &OneName,
    asked: Renames,
) -> Result<(), Early> {
    let refused = NtStatus::STATUS_INVALID_PARAMETER;
    if here.attr.kind != Kind::Folder {
        // The root is a file, or one is on the way.
        return Err(refused.into());
    }
    let nowhere = NtStatus::STATUS_OBJECT_NAME_NOT_FOUND;
    match went {
        Ok(Went::ToTheLastName) if name.goes_on => {
            // A backslash at the end is for folders only.
            Err(NtStatus::STATUS_OBJECT_NAME_INVALID.into())
        }
        Ok(Went::ToTheLastName) => Ok(()),
        // It's outside of the folder in memory, and nothing changes there.
        Ok(Went::ToItsEnd) if asked.flags.has(RenameFlags::REPLACES) => {
            Err(NtStatus::STATUS_ACCESS_DENIED.into())
        }
        Ok(Went::ToItsEnd) => Err(NtStatus::STATUS_OBJECT_NAME_COLLISION.into()),
        Err(Early::Refused(why)) if why == nowhere => Err(NtStatus::STATUS_ACCESS_DENIED.into()),
        Err(why) => Err(why),
    }
}
/// One question to the tree.
#[inline(never)]
fn moves<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    (to, name, asked): (&Way<S>, &OneName, Renames),
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let no_name = NtStatus::STATUS_OBJECT_NAME_INVALID;
    let units = name.units().ok_or(no_name)?;
    may_name(units, Comes::AtTheEnd)?;
    let mut bytes = [0; Name::LONGEST];
    let name = in_bytes(units, &mut bytes).ok_or(no_name)?;
    // Another thread has closed it meanwhile.
    let open = file
        .open(&mut cx.at)
        .ok_or(NtStatus::STATUS_INVALID_HANDLE)?;
    let stamps = it_is_renamed(file.keeps(&mut cx.at), cx.kernel().now().wall);
    let session = &me.process.session;
    // A name that has gone gets no other one, and then the tree asks nobody.
    let mut said = Err(NtStatus::STATUS_ACCESS_DENIED);
    let done = asks(cx, me.stops(), |cx, until| {
        let look = &mut |at: &mut At<'_, _>, seen: SeenMove<'_>| {
            let has_moved = seen.from.is_none_or(|from| from.id != seen.to.id);
            if to.stands.is_none() && has_moved && !wrong!(AFileGoesBackToItsOldFolder) {
                // Somebody has put it into another folder since it was opened. Nobody here can find that one yet.
                said = Err(NtStatus::STATUS_NOT_IMPLEMENTED);
                return Err(Refused);
            }
            let now = now_is(&seen.node)?;
            let there = is_there(&seen)?;
            let way = to.stands.as_ref().map_or(To::Beside, To::Where);
            let to = (the_file(seen.to.id), way, there);
            said = renames(&mut session.table(at), (open, now), to, asked);
            said.as_ref().map(drop).map_err(|_| Refused)
        };
        let target = Target {
            folder: &to.folder,
            name,
            there: IfThere::Replace,
            stamps,
        };
        let by = &us(&cx.me);
        match (file.node).rename(&mut cx.at, by, None, target, until, look) {
            Err(ChangeEnd::File(why)) => Err(why),
            done => Ok(done),
        }
    })?;
    match done {
        Ok(()) => {
            said?.ends(&mut session.table(&mut cx.at));
            Ok(())
        }
        Err(ChangeEnd::Refused(_) | ChangeEnd::Missing) => Ok(said.map(drop)?),
        Err(ChangeEnd::IntoItself) => Err(NtStatus::STATUS_INVALID_PARAMETER.into()),
        Err(why) => Err(no_change(why)),
    }
}
fn is_there(seen: &SeenMove<'_>) -> Result<There, Refused> {
    Ok(match &seen.there {
        None => There::Nothing,
        Some(SeenThere::ItIsTheSame(_)) => There::Itself,
        Some(SeenThere::Another(its)) => There::Another(the_name(its)?, now_is(its)?),
    })
}
/// Both folders have another list, and the file has changed.
fn it_is_renamed(keeps: Keeps, now: WallTime) -> Stamps {
    let of_a_folder = touches(What::FullFolder, Event::ItsNamesChange).times;
    // For a folder too: nobody has asked Windows about that one's own times.
    let of_it = touches(What::File, Event::HasANewName).times;
    Stamps {
        folder: are(of_a_folder, now),
        node: are(keeps.of(of_it), now),
    }
}
/// Nobody has saved it under this name.
#[inline(never)]
fn is_unsaved<S: Sys>(cx: &mut Cx<'_, S>, mine: &Stops<S>, file: &File<S>) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let changed = asks(cx, mine, |cx, until| {
        let by = &us(&cx.me);
        let changed = file.node.change(&mut cx.at, by, until, &mut |_, seen| {
            let attr = seen.node.as_ref().ok_or(Refused)?.attr;
            let old = FileMarks::of(Kept::of(&attr.owner).marks);
            let others = old.only(FileMarks::of(!FileMarks::NONE.as_u32()));
            Ok(Change {
                owner: Some(kept(others.with(FileMarks::UNSAVED))),
                ..Change::default()
            })
        });
        match changed {
            Err(ChangeEnd::File(why)) => Err(why),
            done => Ok(done),
        }
    })?;
    match changed {
        // Somebody has deleted it since. It did get its new name, and nobody looks for a mark any more.
        Err(ChangeEnd::Missing) => Ok(()),
        changed => changed.map_err(no_change),
    }
}
