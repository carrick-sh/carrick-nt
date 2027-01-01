//! `NtSetInformationFile`: what a program sets by a handle. How long a file is can be set. The times, the marks and the name can't yet.
use super::*;
use crate::door::{fifth, says_how};
use carrick_nt_abi::{FileLen, UserLength};
use carrick_nt_user::changes::Sets;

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
    match what {
        Sets::Length => {
            let block = probe_writable(cx, block, size_of::<IoStatusBlock>())?;
            let len = asked::copied(cx, record)?;
            if file.is_folder() {
                return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
            }
            bytes::has_length(cx, me.stops(), &file.node, FileLen(len))?;
            says_how(cx, block, 0)
        }
        // Whoever may write has the right to these two as well.
        Sets::Basics => Err(Early::Unwritten),
        // `FileAsked::may_here` gives nobody the right to these.
        Sets::Name | Sets::NameByFlags | Sets::Goes | Sets::GoesByFlags => Err(Early::Unwritten),
    }
}
