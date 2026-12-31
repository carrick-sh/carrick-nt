//! Which of its handles a program gives to one that it starts.
use super::*;
use carrick_kernel::Cx;
use carrick_sync::{Locked, SignalsL};

/// So many handles are looked at before others get a turn.
const IN_ONE_STRETCH: usize = 64;
/// Which handles a new program gets. The numbers stay the same, and so does the mark.
#[derive(Clone, Copy)]
pub(crate) enum Goes<'a> {
    /// All that are marked.
    Marked,
    /// These, and each has to be marked. Null means nothing.
    These(&'a [NtHandle]),
}
/// Adds handles to those that a new program begins with, and counts them among these records. Meanwhile other threads can open and close some, and Windows doesn't say either which of
/// them the new program gets then. After an error the new ones are good for nothing.
///
/// Each round of a loop here is a step, and breathes at its end. A null in the list counts as a step like any other.
pub(crate) fn goes_along<S: Sys>(
    cx: &mut Cx<'_, S>,
    ours: &Locked<Handles<S>, SignalsL, S>,
    goes: Goes<'_>,
    (its, among): (&mut Handles<S>, &Ref<Budget<S>>),
) -> Result<(), Early> {
    let mut add = |cx: &mut Cx<'_, S>, slot, object| -> Result<(), Early> {
        // Only a list can name one twice.
        if its.all.get(&slot).is_some() && !wrong!(AListNamesOneTwice) {
            return Err(NtStatus::STATUS_INVALID_PARAMETER.into());
        }
        let room = Room::new(&mut cx.at, among)?;
        let object = if let Object::Waitable(its, Some(_)) = &object
            && wrong!(ACopyHasNoName)
        {
            Object::Waitable(its.clone(), None)
        } else {
            object
        };
        if let Object::Job(job) = &object {
            // Another thread has closed the last handle since we have looked. So there is none that could go along.
            if job.one_more(&mut cx.at).is_err() {
                return Ok(());
            }
        }
        its.puts(room, slot, object, GoesAlong::Yes);
        Ok(())
    };
    match goes {
        Goes::Marked => {
            let mut from = Some(Slot::FIRST);
            while let Some(first) = from {
                from = match ours.with(&mut cx.at, |all, _| all.next_along(first)) {
                    Ok(None) => break,
                    Ok(Some((slot, object))) => {
                        add(cx, slot, object)?;
                        slot.after()
                    }
                    Err(next) => Some(next),
                };
                if wrong!(OnlyANullIsAStep) {
                    continue;
                }
                cx.breathe().map_err(|_| Early::Dying)?
            }
        }
        Goes::These(list) => {
            for &handle in list {
                // Windows starts the program, and nothing goes along for it (`child_lists.json`).
                if !handle.is_null() || wrong!(NullInAListIsAHandle) {
                    let (slot, object) = ours.with(&mut cx.at, |all, _| all.listed(handle))?;
                    add(cx, slot, object)?;
                    if wrong!(OnlyANullIsAStep) {
                        continue;
                    }
                } else if wrong!(ANullIsNoStep) {
                    continue;
                }
                cx.breathe().map_err(|_| Early::Dying)?
            }
        }
    }
    Ok(())
}
impl<S: Sys> Handles<S> {
    /// One that a list for a new program names. "Each handle must be inheritable" (`UpdateProcThreadAttribute`).
    fn listed(&self, handle: NtHandle) -> Result<(Slot, Object<S>), NtStatus> {
        let refused = NtStatus::STATUS_INVALID_PARAMETER;
        let (slot, its) = self.held(handle).map_err(|_| refused)?;
        let goes = its.goes_along == GoesAlong::Yes || wrong!(AListNeedsNoMarks);
        if !goes || matches!(its.object, Object::Port(_)) {
            return Err(refused);
        }
        Ok((slot, its.object.clone()))
    }
    /// The first handle from this place on that goes along to a new program. `Err` says from where to look next, if many before that place
    /// don't. A port has one handle only, so it never goes along.
    fn next_along(&self, mut from: Slot) -> Result<Option<(Slot, Object<S>)>, Slot> {
        for _ in 0..IN_ONE_STRETCH {
            let Some((&slot, its)) = self.all.starting_at(&from) else {
                return Ok(None);
            };
            let is_port = matches!(its.object, Object::Port(_));
            let goes = its.goes_along == GoesAlong::Yes || wrong!(EveryHandleGoesAlong);
            if goes && (!is_port || wrong!(AMarkedPortGoesAlong)) {
                return Ok(Some((slot, its.object.clone())));
            }
            let Some(next) = slot.after() else {
                return Ok(None);
            };
            from = next
        }
        Err(from)
    }
}
