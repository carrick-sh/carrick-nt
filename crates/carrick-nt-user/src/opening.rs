//! What a program wants as it opens a file (`CreateFileW`). Files can only be read here, so whoever wants anything else hears that.
use carrick_nt_abi::{Opens, Win32Error};
use carrick_wire::wrong;

/// `GENERIC_READ`, `GENERIC_ALL`, `MAXIMUM_ALLOWED` and `FILE_READ_DATA`.
const READS: u32 = 0x8000_0000 | 0x1000_0000 | 0x0200_0000 | 1;
/// `GENERIC_WRITE`, `GENERIC_ALL`, `WRITE_OWNER`, `WRITE_DAC`, `DELETE`, and all of `FILE_WRITE_DATA`, `FILE_APPEND_DATA`, `FILE_WRITE_EA`,
/// `FILE_DELETE_CHILD` and `FILE_WRITE_ATTRIBUTES`.
const WRITES: u32 = 0x4000_0000 | 0x1000_0000 | 0x000d_0000 | 0x0156;
/// Those of them with which a handle can write: `GENERIC_WRITE`, `GENERIC_ALL`, `FILE_WRITE_DATA` and `FILE_APPEND_DATA`. Go's `O_APPEND` asks
/// for the last one, and not for all writing.
const WRITES_BYTES: u32 = 0x4000_0000 | 0x1000_0000 | 0x0006;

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
/// All that a program has said as it opened a file, but for its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opening {
    how: How,
    changes_it: bool,
    /// What our kernel has to know.
    pub opens: Opens,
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
        let mut opens = Opens::TO_ASK;
        for (is_so, more) in [
            (access & READS != 0, Opens::TO_READ),
            (writes, Opens::TO_WRITE),
            (flags & FOLDERS_TOO != 0, Opens::FOLDERS_TOO),
            (flags & OVERLAPPED != 0, Opens::WITHOUT_A_PLACE),
        ] {
            if is_so {
                opens = opens.with(more)
            }
        }
        Ok(Opening {
            how,
            changes_it: changes || flags & GOES_AT_THE_END != 0,
            opens,
        })
    }
    /// The file is there. What a program finds as the last error if it gets a handle, or why it gets none.
    pub fn is_there(self) -> Result<Win32Error, Win32Error> {
        let may = !self.changes_it || wrong!(AWriterMayOpen);
        match self.how {
            How::New => Err(Win32Error::FILE_EXISTS),
            How::There if may => Ok(Win32Error::NONE),
            How::ThereOrNew if may => Ok(Win32Error::ALREADY_EXISTS),
            How::There | How::ThereOrNew | How::Emptied | How::ThereAndEmptied => {
                Err(Win32Error::ACCESS_DENIED)
            }
        }
    }
    /// It's the device that has nothing and takes everything. It's always there, and whoever wants a new one gets it too, with no word about that
    /// (`null_device.json`). Nobody can empty it.
    ///
    /// A program that wants to say with each read where it begins hears that nobody has written that: none on our way opens the device so.
    pub fn is_the_device(self) -> Result<Win32Error, Win32Error> {
        let its_own_place = self.opens.has(Opens::WITHOUT_A_PLACE);
        match self.how {
            How::ThereAndEmptied => Err(Win32Error::INVALID_FUNCTION),
            _ if its_own_place => Err(Win32Error::INVALID_FUNCTION),
            How::New if wrong!(NobodyMakesANewNul) => Err(Win32Error::FILE_EXISTS),
            How::There | How::New | How::Emptied | How::ThereOrNew => Ok(Win32Error::NONE),
        }
    }
    /// It can't be opened for this reason. If only its name isn't there, the program may want a new one, and that can't be.
    pub fn is_missing(self, why: Win32Error) -> Win32Error {
        match self.how {
            How::New | How::Emptied | How::ThereOrNew if why == Win32Error::FILE_NOT_FOUND => {
                Win32Error::ACCESS_DENIED
            }
            How::New | How::Emptied | How::There | How::ThereOrNew | How::ThereAndEmptied => why,
        }
    }
}
