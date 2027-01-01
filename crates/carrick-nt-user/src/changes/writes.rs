//! Where a program's bytes go, where the handle is afterwards, and what the program hears (`write_rules.json`). Also which lengths a file can have, and who may flush it.
//!
//! **Nobody here is told where the handle is, or where the file ends.** Both can have changed by the time that the bytes go in. So [`Writes`] names the place, and whoever writes looks it up in the
//! same turn: that of the handle for [`AtTheHandle`](Writes::AtTheHandle), and that of the file for [`AtTheEnd`](Writes::AtTheEnd). Then two threads lose no line, with a handle each or with one for
//! both.
//!
//! Between the old end and the first new byte there are zeros, also where the file had other bytes before somebody made it shorter.
//!
//! Citations:
//! - Microsoft Learn: WriteFile, NtWriteFile, SetEndOfFile and FlushFileBuffers functions, OVERLAPPED structure
use carrick_nt_abi::{FileLen, FileRights, NtStatus};
use carrick_wire::wrong;

/// A place in a file, or behind its end.
///
/// Bare: a count of bytes before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilePlace(pub u64);
/// The place in a program's `OVERLAPPED`, or the one that `NtWriteFile` gets.
///
/// Bare: as the program says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaidPlace(pub i64);
/// Whether a write by this handle is over when the call comes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waits {
    /// The handle has a place of its own.
    Yes,
    /// `FILE_FLAG_OVERLAPPED`. Each call says its place, and nothing that is written moves the handle.
    No,
}
/// Where the bytes of one call go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writes {
    /// There are none. The file stays as it is, also its length and its times, and the handle stays where it is.
    Nothing,
    /// To wherever the handle is by then.
    AtTheHandle,
    /// To the place that the call says.
    At(FilePlace),
    /// To wherever the file ends by then.
    AtTheEnd,
}
impl Writes {
    /// What a call asks for. The right comes first, also for no bytes at all.
    ///
    /// Nobody has asked Windows about two mistakes at once in what the program says after that.
    pub fn of(
        rights: FileRights,
        waits: Waits,
        says: Option<SaidPlace>,
        bytes: FileLen,
    ) -> Result<Writes, NtStatus> {
        if !rights.has_one_of(FileRights::WRITE.with(FileRights::APPEND)) {
            return Err(NtStatus::STATUS_ACCESS_DENIED);
        }
        let place = match says {
            None if waits == Waits::No => return Err(NtStatus::STATUS_INVALID_PARAMETER),
            None => Writes::AtTheHandle,
            // Microsoft's pages have a meaning for both: the end, and the handle's place. Nobody on our way says them, and nobody has asked Windows.
            Some(SaidPlace(-2 | -1)) => return Err(NtStatus::STATUS_NOT_IMPLEMENTED),
            Some(SaidPlace(at)) => {
                let at = u64::try_from(at).map_err(|_| NtStatus::STATUS_INVALID_PARAMETER)?;
                Writes::At(FilePlace(at))
            }
        };
        if bytes == FileLen(0) && !wrong!(NothingIsWrittenSomewhere) {
            return Ok(Writes::Nothing);
        }
        // Whoever may write anywhere isn't sent to the end. `GENERIC_WRITE` has the right to append in it too.
        let only_appends = if wrong!(WhoeverMayAppendAlwaysDoes) {
            rights.has(FileRights::APPEND)
        } else {
            !rights.has(FileRights::WRITE)
        };
        Ok(if only_appends && !wrong!(AnAppendGoesWhereItSays) {
            Writes::AtTheEnd
        } else {
            place
        })
    }
}
/// How much of the program's bytes could be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Came {
    /// Every one of them.
    Whole,
    /// Some weren't there, or none was.
    InPart,
}
/// Where the handle is now, for a last byte that went in before `end`, or `None` if it stays where it was. Also if the call has said a place, the handle is behind what it wrote.
///
/// **A program whose bytes are only partly there hears that nothing is written:** error 1784 and a count of 0. The handle stays, and the file is as long as before. What lies before the old end may have
/// changed, and Windows promises nothing about how much of it.
///
/// So whoever keeps the files has to have this: a write that says how long the file is to be if not all bytes come, and goes back to that in the same turn in which it writes. The core's `write`
/// doesn't have it yet. It makes the file longer by what is in, and gives the turn back. If we made it shorter after that, we could take away what somebody else has written behind it meanwhile.
pub fn written(waits: Waits, came: Came, end: FilePlace) -> Result<Option<FilePlace>, NtStatus> {
    if came == Came::InPart && !wrong!(SomeBytesAreEnough) {
        return Err(NtStatus::STATUS_INVALID_USER_BUFFER);
    }
    let moves = waits == Waits::Yes;
    Ok(moves.then_some(end))
}
/// The length that a program says, by `SetEndOfFile`, `FileEndOfFileInfo` or `NtSetInformationFile`. All three are one to the file: the first one says the handle's place. None of them moves a handle, and
/// so one can be behind the end afterwards.
///
/// The right is that to [write](super::Sets::may), and the right to append isn't enough. [`cuts`](super::cuts) has the last word.
pub fn new_length(said: FileLen) -> Result<FileLen, NtStatus> {
    // It's a number with a sign for Windows.
    let is_one = i64::try_from(said.0).is_ok();
    is_one
        .then_some(said)
        .ok_or(NtStatus::STATUS_INVALID_PARAMETER)
}
/// `FlushFileBuffers`. Whoever may append may do it too.
pub fn may_flush(rights: FileRights) -> Result<(), NtStatus> {
    let may = rights.has_one_of(FileRights::WRITE.with(FileRights::APPEND));
    (may || wrong!(AnybodyFlushes))
        .then_some(())
        .ok_or(NtStatus::STATUS_ACCESS_DENIED)
}
