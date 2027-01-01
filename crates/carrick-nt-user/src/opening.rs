//! What a program says to `CreateFileW`, and what it hears (`open_rules.json`). A file or a folder is opened as `NtCreateFile` does it, and here is what `CreateFileW` makes of the program's words.
//! `NUL` has rules of its own.
//!
//! [`opens_again`] is `ReOpenFile`, which has a handle where the others have a name (`copy_rules.json`).
use crate::{FileAsked, FileDone};
use carrick_nt_abi::{
    Disposition, FileMarks, FileRights, FileShares, OpenOptions, Opens, Win32Error,
};
use carrick_wire::wrong;

/// `GENERIC_READ`, `GENERIC_ALL`, `MAXIMUM_ALLOWED` and `FILE_READ_DATA`.
const READS: u32 = 0x8000_0000 | 0x1000_0000 | 0x0200_0000 | 1;
/// `GENERIC_WRITE`, `GENERIC_ALL`, `WRITE_OWNER`, `WRITE_DAC`, `DELETE`, and all of `FILE_WRITE_DATA`, `FILE_APPEND_DATA`, `FILE_WRITE_EA`,
/// `FILE_DELETE_CHILD` and `FILE_WRITE_ATTRIBUTES`.
const WRITES: u32 = 0x4000_0000 | 0x1000_0000 | 0x000d_0000 | 0x0156;
/// Those of them with which a handle can write: `GENERIC_WRITE`, `GENERIC_ALL`, `FILE_WRITE_DATA` and `FILE_APPEND_DATA`. Go's `O_APPEND` asks
/// for the last one, and not for all writing.
const WRITES_BYTES: u32 = 0x4000_0000 | 0x1000_0000 | 0x0006;

/// `GENERIC_WRITE`. `TRUNCATE_EXISTING` needs just this one: "The calling process must open the file with the `GENERIC_WRITE` bit set".
const WRITES_ALL: u32 = 0x4000_0000;

/// The marks of a new file. The flags are above them.
const MARKS: u32 = 0xffff;
/// `FILE_FLAG_OVERLAPPED`.
const OVERLAPPED: u32 = 0x4000_0000;
/// `FILE_FLAG_BACKUP_SEMANTICS`.
const FOLDERS_TOO: u32 = 0x0200_0000;
/// `FILE_FLAG_DELETE_ON_CLOSE`.
const GOES_AT_THE_END: u32 = 0x0400_0000;
/// `FILE_FLAG_POSIX_SEMANTICS`, `FILE_FLAG_SESSION_AWARE` and `FILE_FLAG_OPEN_NO_RECALL`. All other flags only say how the program will read.
const UNKNOWN: u32 = 0x0100_0000 | 0x0080_0000 | 0x0010_0000;

/// What to do if the file is there, and if it isn't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    /// `CREATE_NEW`
    New,
    /// `CREATE_ALWAYS`
    Emptied,
    /// `OPEN_EXISTING`
    There,
    /// `OPEN_ALWAYS`
    ThereOrNew,
    /// `TRUNCATE_EXISTING`
    ThereAndEmptied,
}
/// All that a program has said as it opened a file, but for its name and what others may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    how: How,
    /// Bare: as the program has said them.
    access: u32,
    flags: u32,
    /// What our kernel has to know if it's `NUL`.
    pub device: Opens,
}
impl Opening {
    /// Bare: three arguments of `CreateFileW`: the access, how to open, and the flags.
    pub fn of(access: u32, how: u32, flags: u32) -> Result<Opening, Win32Error> {
        let changes = access & WRITES != 0;
        let writes = access & WRITES_BYTES != 0 || (changes && wrong!(WhoeverDeletesItWrites));
        let how = match how {
            1 => How::New,
            2 => How::Emptied,
            3 => How::There,
            4 => How::ThereOrNew,
            5 if changes => How::ThereAndEmptied,
            _ => return Err(Win32Error::INVALID_PARAMETER),
        };
        if flags & UNKNOWN != 0 {
            // Nobody has written it.
            return Err(Win32Error::INVALID_FUNCTION);
        }
        let mut device = Opens::TO_ASK;
        for (is_so, more) in [
            (access & READS != 0, Opens::TO_READ),
            (writes, Opens::TO_WRITE),
            (flags & OVERLAPPED != 0, Opens::WITHOUT_A_PLACE),
        ] {
            if is_so {
                device = device.with(more)
            }
        }
        Ok(Opening {
            how,
            access,
            flags,
            device,
        })
    }
    /// It's a file or a folder, or there is nothing. What `NtCreateFile` would be asked then.
    ///
    /// Bare: what others may do meanwhile, as the program has said it.
    pub fn of_a_file(self, shares: u32) -> Result<FileAsked, Win32Error> {
        let refused = Win32Error::INVALID_PARAMETER;
        let how = match self.how {
            How::New => Disposition::Create,
            How::Emptied => Disposition::OverwriteOrCreate,
            How::There => Disposition::Open,
            How::ThereOrNew => Disposition::OpenOrCreate,
            How::ThereAndEmptied if self.access & WRITES_ALL == 0 => return Err(refused),
            How::ThereAndEmptied => Disposition::Overwrite,
        };
        let kind = if self.flags & FOLDERS_TOO != 0 {
            OpenOptions::FOR_A_BACKUP
        } else {
            OpenOptions::NO_FOLDER
        };
        let (rights, options) = by_flags(self.access, kind, self.flags);
        let mut marks = FileMarks::of(self.flags & MARKS);
        if self.how == How::ThereAndEmptied {
            // The file keeps its marks, and nobody has to say them again. `NtCreateFile` would want that.
            marks = marks.with(FileMarks::HIDDEN).with(FileMarks::SYSTEM)
        }
        let shares = if wrong!(NobodyHearsOfShares) {
            FileShares::ALL.as_u32()
        } else {
            shares
        };
        FileAsked::of(
            rights.as_u32(),
            marks.as_u32(),
            shares,
            how as u32,
            options.as_u32(),
        )
        .map_err(|_| refused)
    }
    /// The program has its handle. This is the last error that it finds then.
    pub fn is_done(self, done: FileDone) -> Win32Error {
        match (self.how, done) {
            (How::ThereOrNew, FileDone::Opened) | (How::Emptied, FileDone::Overwritten) => {
                Win32Error::ALREADY_EXISTS
            }
            (How::New | How::Emptied | How::There | How::ThereOrNew | How::ThereAndEmptied, _) => {
                Win32Error::NONE
            }
        }
    }
    /// It gets none, for this reason. `CreateFileW` has another word than the other calls for a name that is there already.
    pub fn is_refused(self, why: Win32Error) -> Win32Error {
        match self.how {
            _ if why != Win32Error::ALREADY_EXISTS => why,
            // Nobody can empty a folder.
            How::ThereAndEmptied => Win32Error::INVALID_PARAMETER,
            How::New | How::Emptied | How::There | How::ThereOrNew => Win32Error::FILE_EXISTS,
        }
    }
    /// It's the device that has nothing and takes everything. It's always there, and whoever wants a new one gets it too, with no word about that
    /// (`null_device.json`). Nobody can empty it.
    ///
    /// A program that wants to say with each read where it begins hears that nobody has written that: none on our way opens the device so.
    pub fn is_the_device(self) -> Result<Win32Error, Win32Error> {
        let its_own_place = self.device.has(Opens::WITHOUT_A_PLACE);
        match self.how {
            How::ThereAndEmptied => Err(Win32Error::INVALID_FUNCTION),
            _ if its_own_place => Err(Win32Error::INVALID_FUNCTION),
            How::New if wrong!(NobodyMakesANewNul) => Err(Win32Error::FILE_EXISTS),
            How::There | How::New | How::Emptied | How::ThereOrNew => Ok(Win32Error::NONE),
        }
    }
}
/// What the handle shall be good for, and how it's opened.
///
/// Bare: as the program has said them.
fn by_flags(access: u32, kind: OpenOptions, flags: u32) -> (FileRights, OpenOptions) {
    let mut rights = FileRights::of(access).with(FileRights::TO_ASK);
    if wrong!(AWriterMayOpen) {
        rights = FileRights::TO_READ
    }
    let mut options = kind;
    if flags & OVERLAPPED == 0 {
        options = options.with(OpenOptions::WAITS)
    }
    if flags & GOES_AT_THE_END != 0 {
        rights = rights.with(FileRights::DELETE);
        options = options.with(OpenOptions::GOES_WITH_ITS_HANDLE)
    }
    (rights, options)
}
/// `ReOpenFile`: one more open of what a handle is for. What the first handle may do says nothing about the second one, and neither does a name that goes or has gone.
///
/// It's for files only. A folder is refused also with the flag that lets `CreateFileW` open one. Marks are refused, and so are two flags (`copy_rules.json`).
///
/// Bare: three arguments of the call.
pub fn opens_again(rights: u32, shares: u32, flags: u32) -> Result<FileAsked, Win32Error> {
    /// All from `FILE_FLAG_OPEN_REPARSE_POINT` on, but for 0x0040_0000. So `FILE_FLAG_OPEN_NO_RECALL` isn't among them.
    const KNOWN: u32 = 0xffa0_0000;
    let refused = Win32Error::INVALID_PARAMETER;
    if flags & !KNOWN != 0 {
        return Err(refused);
    }
    let shares = FileShares::of(shares).ok_or(refused)?;
    let kind = if wrong!(AFolderOpensAgain) {
        OpenOptions::FOR_A_BACKUP
    } else {
        OpenOptions::NO_FOLDER
    };
    let (rights, options) = by_flags(rights, kind, flags);
    Ok(FileAsked::to_open(rights, shares, options))
}
