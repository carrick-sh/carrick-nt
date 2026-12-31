//! What a program wants that makes a pipe with a name (`CreateNamedPipeW`), or comes to one (`CreateFileW`). A pipe carries bytes here, and each call waits.
use carrick_nt_abi::{PipeRights, Win32Error};
use carrick_wire::wrong;

/// `FILE_FLAG_OVERLAPPED`.
const OVERLAPPED: u32 = 0x4000_0000;

/// All that a program has said as it made a pipe, but for its name and how large it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Making {
    /// Those of its handle.
    pub rights: PipeRights,
    /// A read or a write may go on after its call.
    pub goes_on: bool,
    /// Nobody else may have the name.
    pub is_first: bool,
    /// How many pipes may have the name, or 0 for as many as there are.
    ///
    /// Bare: a count.
    pub most: u32,
    /// How long somebody waits for the name who doesn't say it.
    ///
    /// Bare: milliseconds, and all ones is for ever.
    pub patience: u32,
}
impl Making {
    /// Bare: four arguments of `CreateNamedPipeW`: how to open, how the pipe is, how many may have its name, and how long somebody waits for it.
    pub fn of(open: u32, mode: u32, most: u32, patience: u32) -> Result<Making, Win32Error> {
        /// `PIPE_ACCESS_INBOUND` and `PIPE_ACCESS_OUTBOUND`. Both are `PIPE_ACCESS_DUPLEX`.
        const TO_THE_SERVER: u32 = 1;
        const FROM_THE_SERVER: u32 = 2;
        /// `FILE_FLAG_FIRST_PIPE_INSTANCE`. The same bit is the right `WRITE_OWNER`.
        const IS_FIRST: u32 = 0x0008_0000;
        /// `WRITE_DAC`.
        const CHANGES_WHO_MAY: u32 = 0x0004_0000;
        /// `FILE_FLAG_WRITE_THROUGH`: only for a pipe between two machines.
        const AT_ONCE: u32 = 0x8000_0000;
        /// `ACCESS_SYSTEM_SECURITY`.
        const CHANGES_WHO_IS_WATCHED: u32 = 0x0100_0000;
        /// `PIPE_REJECT_REMOTE_CLIENTS`. Nobody comes from another machine anyway.
        const ONLY_FROM_HERE: u32 = 8;
        /// `PIPE_NOWAIT`, `PIPE_READMODE_MESSAGE` and `PIPE_TYPE_MESSAGE`.
        const UNWRITTEN: u32 = 1 | 2 | 4;
        /// `PIPE_UNLIMITED_INSTANCES`.
        const ANY: u32 = 255;
        /// What Windows takes if a program says 0 ("CreateNamedPipeW function").
        const USUAL: u32 = 50;

        let ways = [
            (TO_THE_SERVER, PipeRights::TO_READ),
            (FROM_THE_SERVER, PipeRights::TO_WRITE),
        ];
        let known = TO_THE_SERVER | FROM_THE_SERVER | OVERLAPPED | IS_FIRST | CHANGES_WHO_MAY;
        let known = known | AT_ONCE | CHANGES_WHO_IS_WATCHED;
        let is_wrong = open & !known != 0
            || open & (TO_THE_SERVER | FROM_THE_SERVER) == 0
            || mode & !(ONLY_FROM_HERE | UNWRITTEN) != 0
            || !(1..=ANY).contains(&most);
        if is_wrong {
            return Err(Win32Error::INVALID_PARAMETER);
        }
        // Nobody has written these.
        let is_strange = open & CHANGES_WHO_IS_WATCHED != 0 || mode & UNWRITTEN != 0;
        if is_strange && !wrong!(APipeOfMessagesIsOneOfBytes) {
            return Err(Win32Error::INVALID_FUNCTION);
        }
        /// `SYNCHRONIZE`. Reading brings `FILE_READ_ATTRIBUTES` too, and writing doesn't.
        const WAITS: PipeRights = PipeRights::from_u32(0x0010_0000);
        let mut rights = if wrong!(AServerMayAlwaysAsk) {
            PipeRights::TO_ASK
        } else {
            WAITS
        };
        for (way, right) in ways {
            if open & way != 0 {
                rights = rights.with(right)
            }
        }
        if !wrong!(AServerHasOnlyItsDirection) {
            rights = rights.with(PipeRights::from_u32(open & (IS_FIRST | CHANGES_WHO_MAY)))
        }
        Ok(Making {
            rights,
            goes_on: open & OVERLAPPED != 0,
            is_first: open & IS_FIRST != 0,
            most: if most == ANY { 0 } else { most },
            patience: if patience == 0 && !wrong!(NobodyWaitsForANameByItself) {
                USUAL
            } else {
                patience
            },
        })
    }
}

/// What a program has said that comes to a pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coming {
    /// Those of its handle.
    pub rights: PipeRights,
    /// As in [`Making`].
    pub goes_on: bool,
}
impl Coming {
    /// Bare: three arguments of `CreateFileW`: the access, how to open, and the flags.
    pub fn of(access: u32, how: u32, flags: u32) -> Result<Coming, Win32Error> {
        /// `OPEN_EXISTING`.
        const THERE: u32 = 3;
        /// `ACCESS_SYSTEM_SECURITY`.
        const CHANGES_WHO_IS_WATCHED: u32 = 0x0100_0000;
        /// `MAXIMUM_ALLOWED`: all that the program may have. Nobody forbids it anything.
        const ALL_THAT_IT_MAY: u32 = 0x0200_0000;
        /// `STANDARD_RIGHTS_ALL` and `SPECIFIC_RIGHTS_ALL`: what is a right as it is.
        const AS_IT_IS: u32 = 0x001f_ffff;
        /// `FILE_ALL_ACCESS`.
        const ALL: PipeRights = PipeRights::from_u32(0x001f_01ff);
        /// `FILE_GENERIC_EXECUTE`.
        const TO_RUN: PipeRights = PipeRights::from_u32(0x0012_00a0);
        match how {
            THERE => {}
            // Nobody has asked Windows what it says of a pipe then.
            1 | 2 | 4 | 5 => return Err(Win32Error::INVALID_FUNCTION),
            _ => return Err(Win32Error::INVALID_PARAMETER),
        }
        if access & CHANGES_WHO_IS_WATCHED != 0 {
            return Err(Win32Error::INVALID_FUNCTION);
        }
        let mut rights = PipeRights::TO_ASK.with(PipeRights::from_u32(access & AS_IT_IS));
        for (generic, right) in [
            (0x8000_0000, PipeRights::TO_READ),
            (0x4000_0000, PipeRights::TO_WRITE),
            (0x2000_0000, TO_RUN),
            (0x1000_0000, ALL),
            (ALL_THAT_IT_MAY, ALL),
        ] {
            if access & generic != 0 && !wrong!(AGenericRightIsNone) {
                rights = rights.with(right)
            }
        }
        // The other flags say how a file is read, or what the server may do in the name of whoever comes. Here it may do nothing.
        Ok(Coming {
            rights,
            goes_on: flags & OVERLAPPED != 0,
        })
    }
}
