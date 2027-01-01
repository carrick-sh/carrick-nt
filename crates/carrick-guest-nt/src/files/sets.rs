//! `NtSetInformationFile`: what a program sets by a handle. No handle here may change anything yet, so nobody comes further than to the look at its rights.
use super::*;
use crate::door::fifth;
use carrick_nt_abi::UserLength;
use carrick_nt_user::changes::Sets;

/// `NtSetInformationFile`. Whoever is refused finds nothing in the status block.
pub(super) fn sets<S: Sys>(cx: &mut Cx<'_, S>, me: &NtThread<S>, call: &Call) -> Result<(), Early> {
    let [handle, _, _, len] = call.first;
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
    // Only a handle that may change something comes here, and `FileAsked::only_reads` gives nobody one.
    Err(Early::Unwritten)
}
