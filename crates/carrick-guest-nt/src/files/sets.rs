//! `NtSetInformationFile`: what a program sets by a handle: how long a file is, its times and its marks, that its name goes, and [another name](renamed).
use super::made::{kept, no_change, us};
use super::*;
use crate::{
    door::{fifth, says_how},
    life::{from_1601, since_1601},
    open_names::now_is,
};
use carrick_files::{Change, ChangeEnd, Keeps as Asks, NewTimes, Refused, Seen};
use carrick_nt_abi::{BasicInfo, DeleteFlags, FileLen, FileTime, UserLength};
use carrick_nt_user::{
    changes::{By, Deletes, Event, Keeps, SetTimes, Sets, Times, What, marks, touches},
    open_names::says,
};
use carrick_wire::WallTime;

/// `NtSetInformationFile`. Whoever is refused finds nothing in the status block.
pub(super) fn sets<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early>
where
    <S::A as Arch>::Regs: NtRegs<Extra = <S::A as Arch>::Extra>,
{
    let [handle, block, record, len] = call.first;
    let class = low_half(fifth(cx, call)?);
    let what = Sets::of(class, UserLength::new(low_half(len)))?;
    let handle = NtHandle::from_raw(handle);
    let its = (me.process.handles).with(&mut cx.at, |all, _| all.get(handle))?;
    let file = match its {
        // On Windows they are files too, and nobody has written what can be set there.
        Object::Nothing(_)
        | Object::Input(_)
        | Object::Output(_)
        | Object::ReadEnd(_)
        | Object::WriteEnd(_)
        | Object::Named(_) => return Err(Early::Unwritten),
        Object::File(file) => file,
        Object::Waitable(..)
        | Object::Process(..)
        | Object::Thread(..)
        | Object::Port(_)
        | Object::Socket(_)
        | Object::Job(_) => return Err(NtStatus::STATUS_OBJECT_TYPE_MISMATCH.into()),
    };
    what.may(file.rights)?;
    let block = probe_writable(cx, block, size_of::<IoStatusBlock>())?;
    is_done(
        cx,
        me,
        &file,
        what,
        (record, UserLength::new(low_half(len))),
    )?;
    says_how(cx, block, 0)
}
/// What the record says.
#[inline(never)]
fn is_done<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    what: Sets,
    (record, len): renamed::Said,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    match what {
        Sets::Length => {
            let len = asked::copied(cx, record)?;
            if file.is_folder() {
                return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
            }
            let keeps = file.keeps(&mut cx.at);
            bytes::has_length(cx, me.stops(), &file.node, (FileLen(len), keeps))
        }
        Sets::Basics => {
            let info = asked::copied(cx, record)?;
            has_basics(cx, me.stops(), file, &info)
        }
        Sets::Goes => {
            let said: u8 = asked::copied(cx, record)?;
            goes(cx, me, file, Deletes::of_the_old(DeleteFlags(said.into())))
        }
        Sets::GoesByFlags => {
            let flags = asked::copied(cx, record)?;
            goes(cx, me, file, Deletes::of(flags)?)
        }
        Sets::Name | Sets::NameByFlags => renamed::gets_a_name(cx, me, file, what, (record, len)),
    }
}
/// What a program says of the times and the marks.
type Basics = (SetTimes, Option<FileMarks>);
/// Both in one hold of the tree, and with them what the handle leaves alone from now on.
#[inline(never)]
fn has_basics<S: Sys>(
    cx: &mut Cx<'_, S>,
    mine: &Stops<S>,
    file: &File<S>,
    info: &BasicInfo,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    let times = SetTimes::of(info)?;
    let what = if file.is_folder() {
        What::EmptyFolder
    } else {
        What::File
    };
    let says = (times, marks(what, By::AHandle, FileMarks::of(info.marks))?);
    let now = cx.kernel().now().wall;
    let done = mine.waits(cx, Until::default(), |cx, until| {
        let by = &us(&cx.me);
        let changed = file.node.change(&mut cx.at, by, until, &mut |at, seen| {
            let attr = seen.node.as_ref().ok_or(Refused)?.attr;
            Ok((file.keeps).with(at, |its, _| becomes(attr, (what, says), &mut its.0, now)))
        });
        match changed {
            Err(ChangeEnd::File(FileEnd::Ended(why))) => Err(why),
            done => Ok(done),
        }
    });
    done.map_err(|_: Over| Early::Dying)?.map_err(no_change)
}
fn becomes(
    attr: &Attr,
    (what, (says, marks)): (What, Basics),
    keeps: &mut Keeps,
    now: WallTime,
) -> Change {
    let units = |time| FileTime(since_1601(time).cast_signed());
    let was = Times {
        made: units(attr.times.made),
        read: units(attr.times.read),
        written: units(attr.times.written),
        changed: units(attr.times.changed),
    };
    let old = FileMarks::of(Kept::of(&attr.owner).marks);
    let new = marks.unwrap_or(old);
    let mut its = was;
    let touched = touches(what, Event::HasMarks { old, new }).times;
    its.are(keeps.of(touched), units(now));
    says.sets(keeps, &mut its, units(now));
    // Our clock is finer than a program's. So a time that stays isn't written back.
    let other = |was, is| (was != is).then(|| from_1601(is));
    Change {
        owner: (new != old).then(|| kept(new)),
        times: NewTimes {
            made: other(was.made, its.made),
            read: other(was.read, its.read),
            written: other(was.written, its.written),
            changed: other(was.changed, its.changed),
        },
        ..Change::default()
    }
}
/// The name by which the handle was opened goes, or stays after all. It's only said here: the name goes with a handle.
#[inline(never)]
fn goes<S: Sys>(
    cx: &mut Cx<'_, S>,
    me: &NtThread<S>,
    file: &File<S>,
    what: Deletes,
) -> Result<(), Early>
where
    <S::A as Arch>::Regs: AskedRegs<Extra = <S::A as Arch>::Extra>,
{
    // Another thread has closed it meanwhile.
    let open = file
        .open(&mut cx.at)
        .ok_or(NtStatus::STATUS_INVALID_HANDLE)?;
    let session = &me.process.session;
    // The tree doesn't have the name any more, and so it asks nobody.
    let mut said = Err(NtStatus::STATUS_FILE_DELETED);
    let asked = asks(cx, me.stops(), |cx, until| {
        let by = &us(&cx.me);
        let look = &mut |at: &mut At<'_, _>, seen: Seen<'_>| {
            let now = now_is(seen.node.as_ref().ok_or(Refused)?)?;
            said = says(&mut session.table(at), open, now, what);
            said.map_err(|_| Refused)
        };
        let asked = (file.node).ask(&mut cx.at, by, None, Asks::File, until, look);
        match asked {
            Err(ChangeEnd::File(why)) => Err(why),
            done => Ok(done),
        }
    })?;
    match asked {
        Ok(_) | Err(ChangeEnd::Refused(_) | ChangeEnd::Missing) => Ok(said?),
        Err(why) => Err(no_change(why)),
    }
}
