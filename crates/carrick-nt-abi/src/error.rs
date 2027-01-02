//! What `GetLastError` says.
//!
//! Citations:
//! - Microsoft Learn: "System Error Codes (0-499)" and "(500-999)"
use crate::NtStatus;

carrick_wire::record! {
    /// An error as Win32 names it.
    #[derive(Default)]
    pub struct Win32Error(u32);
}

impl Win32Error {
    /// ERROR_SUCCESS (0).
    pub const NONE: Self = Self(0);
    /// ERROR_INVALID_FUNCTION (1): nobody has written this call yet, or this case of it.
    pub const INVALID_FUNCTION: Self = Self(1);
    /// ERROR_FILE_NOT_FOUND (2).
    pub const FILE_NOT_FOUND: Self = Self(2);
    /// ERROR_PATH_NOT_FOUND (3): a folder on the way isn't there.
    pub const PATH_NOT_FOUND: Self = Self(3);
    /// ERROR_ACCESS_DENIED (5).
    pub const ACCESS_DENIED: Self = Self(5);
    /// ERROR_INVALID_HANDLE (6).
    pub const INVALID_HANDLE: Self = Self(6);
    /// ERROR_NOT_ENOUGH_MEMORY (8).
    pub const NOT_ENOUGH_MEMORY: Self = Self(8);
    /// ERROR_COMMITMENT_LIMIT (1455): more memory than there can be.
    pub const COMMITMENT_LIMIT: Self = Self(1455);
    /// ERROR_NO_MORE_FILES (18): a list of a folder is at its end.
    pub const NO_MORE_FILES: Self = Self(18);
    /// ERROR_BAD_LENGTH (24): a program has no room for all of an answer.
    pub const BAD_LENGTH: Self = Self(24);
    /// ERROR_GEN_FAILURE (31): something else, which has no error of its own here yet.
    pub const GEN_FAILURE: Self = Self(31);
    /// ERROR_HANDLE_EOF (38).
    pub const HANDLE_EOF: Self = Self(38);
    /// ERROR_DISK_FULL (112).
    pub const DISK_FULL: Self = Self(112);
    /// ERROR_SHARING_VIOLATION (32): somebody else has the file open, and doesn't share it so.
    pub const SHARING_VIOLATION: Self = Self(32);
    /// ERROR_NOT_SUPPORTED (50).
    pub const NOT_SUPPORTED: Self = Self(50);
    /// ERROR_BAD_NETPATH (53): there is no such machine.
    pub const BAD_NETPATH: Self = Self(53);
    /// ERROR_FILE_EXISTS (80).
    pub const FILE_EXISTS: Self = Self(80);
    /// ERROR_ENVVAR_NOT_FOUND (203).
    pub const ENVVAR_NOT_FOUND: Self = Self(203);
    /// ERROR_INVALID_PARAMETER (87).
    pub const INVALID_PARAMETER: Self = Self(87);
    /// ERROR_BROKEN_PIPE (109): nobody writes into the pipe any more, and all of it has been read.
    pub const BROKEN_PIPE: Self = Self(109);
    /// ERROR_BAD_PATHNAME (161): no key can be called so.
    pub const BAD_PATHNAME: Self = Self(161);
    /// ERROR_SIGNAL_REFUSED (156): what a thread says that is suspended too often.
    pub const SIGNAL_REFUSED: Self = Self(156);
    /// ERROR_NO_DATA (232): nobody reads the pipe any more, or there is no network adapter.
    pub const NO_DATA: Self = Self(232);
    /// ERROR_INSUFFICIENT_BUFFER (122): a program gets the beginning of a text.
    pub const INSUFFICIENT_BUFFER: Self = Self(122);
    /// ERROR_INVALID_NAME (123): no file can be called so.
    pub const INVALID_NAME: Self = Self(123);
    /// ERROR_MOD_NOT_FOUND (126): there is no library of this name, or none begins there.
    pub const MOD_NOT_FOUND: Self = Self(126);
    /// ERROR_SEM_TIMEOUT (121): no pipe of a name was free in time.
    pub const SEM_TIMEOUT: Self = Self(121);
    /// ERROR_BAD_PIPE (230): nobody can look into a pipe yet.
    pub const BAD_PIPE: Self = Self(230);
    /// ERROR_PIPE_BUSY (231): every pipe of a name is taken, or the name has as many as it may.
    pub const PIPE_BUSY: Self = Self(231);
    /// ERROR_PIPE_CONNECTED (535): whoever a server waits for has come already.
    pub const PIPE_CONNECTED: Self = Self(535);
    /// ERROR_PIPE_LISTENING (536): nobody has come to a pipe yet.
    pub const PIPE_LISTENING: Self = Self(536);
    /// ERROR_PROC_NOT_FOUND (127): the library has no function of this name.
    pub const PROC_NOT_FOUND: Self = Self(127);
    /// ERROR_CHILD_NOT_COMPLETE (129): what Windows says of a program for a subsystem that it doesn't have (`other_files.json`).
    pub const CHILD_NOT_COMPLETE: Self = Self(129);
    /// ERROR_EXE_MACHINE_TYPE_MISMATCH (216): the file is a program for another CPU.
    pub const EXE_MACHINE_TYPE_MISMATCH: Self = Self(216);
    /// ERROR_BAD_EXE_FORMAT (193): the file is no program for this machine, or no library that this program could use.
    pub const BAD_EXE_FORMAT: Self = Self(193);
    /// ERROR_DLL_INIT_FAILED (1114): a library has said no as it began.
    pub const DLL_INIT_FAILED: Self = Self(1114);
    /// ERROR_INVALID_ORDINAL (182): a function by a number that none has.
    pub const INVALID_ORDINAL: Self = Self(182);
    /// ERROR_NEGATIVE_SEEK (131): nobody can read from before a file's beginning.
    pub const NEGATIVE_SEEK: Self = Self(131);
    /// ERROR_ALREADY_EXISTS (183).
    pub const ALREADY_EXISTS: Self = Self(183);
    /// ERROR_MORE_DATA (234): there is more than there is room for.
    pub const MORE_DATA: Self = Self(234);
    /// ERROR_TIMEOUT (1460): the time of a call is over.
    pub const TIMEOUT: Self = Self(1460);
    /// WAIT_TIMEOUT (258).
    pub const WAIT_TIMEOUT: Self = Self(258);
    /// ERROR_MR_MID_NOT_FOUND (317): there are no words for an error with this number.
    pub const MR_MID_NOT_FOUND: Self = Self(317);
    /// ERROR_DIRECTORY (267): a file isn't a folder.
    pub const DIRECTORY: Self = Self(267);
    /// ERROR_INVALID_ADDRESS (487): the program has nothing there that the call could work with.
    pub const INVALID_ADDRESS: Self = Self(487);
    /// ERROR_INVALID_FLAGS (1004).
    pub const INVALID_FLAGS: Self = Self(1004);
    /// ERROR_NO_UNICODE_TRANSLATION (1113): a text has letters that can't be any.
    pub const NO_UNICODE_TRANSLATION: Self = Self(1113);
    /// ERROR_NOT_OWNER (288): a thread lets a mutex go that it doesn't have.
    pub const NOT_OWNER: Self = Self(288);
    /// ERROR_TOO_MANY_POSTS (298): a semaphore would let more waits through than it ever may.
    pub const TOO_MANY_POSTS: Self = Self(298);
    /// ERROR_FILENAME_EXCED_RANGE (206): a name is too long.
    pub const FILENAME_EXCED_RANGE: Self = Self(206);
    /// ERROR_MUTANT_LIMIT_EXCEEDED (587): a thread has a mutex as often as it can.
    pub const MUTANT_LIMIT_EXCEEDED: Self = Self(587);
    /// ERROR_ABANDONED_WAIT_0 (735).
    pub const ABANDONED_WAIT_0: Self = Self(735);
    /// ERROR_NOACCESS (998): the kernel may not read or write there.
    pub const NOACCESS: Self = Self(998);
    /// ERROR_FILE_CORRUPT (1392).
    pub const FILE_CORRUPT: Self = Self(1392);
    /// ERROR_NO_SYSTEM_RESOURCES (1450).
    pub const NO_SYSTEM_RESOURCES: Self = Self(1450);
    /// ERROR_OPERATION_ABORTED (995): somebody has cancelled it.
    pub const OPERATION_ABORTED: Self = Self(995);
    /// ERROR_IO_INCOMPLETE (996): an operation goes on.
    pub const IO_INCOMPLETE: Self = Self(996);
    /// ERROR_IO_PENDING (997): it goes on after its call.
    pub const IO_PENDING: Self = Self(997);
    /// ERROR_NOT_FOUND (1168): there is nothing to cancel.
    pub const NOT_FOUND: Self = Self(1168);
    /// ERROR_CALL_NOT_IMPLEMENTED (120).
    pub const CALL_NOT_IMPLEMENTED: Self = Self(120);
    /// ERROR_BAD_ARGUMENTS (160).
    pub const BAD_ARGUMENTS: Self = Self(160);
    /// ERROR_OLD_WIN_VERSION (1150): this isn't the Windows that a program wants.
    pub const OLD_WIN_VERSION: Self = Self(1150);
    /// WSAEAFNOSUPPORT (10047): there are no sockets of this address family.
    pub const SOCKETS_NO_FAMILY: Self = Self(10047);
    /// WSAEWOULDBLOCK (10035): it would have to wait, and the program wants an answer at once.
    pub const SOCKETS_WOULD_WAIT: Self = Self(10035);
    /// WSAEACCES (10013): the socket may not do that. Somebody has the address, and the program wanted to share it.
    pub const SOCKETS_ACCESS: Self = Self(10013);
    /// WSAEADDRINUSE (10048): another socket has this address and this port.
    pub const SOCKETS_ADDRESS_IN_USE: Self = Self(10048);
    /// WSAEADDRNOTAVAIL (10049): the socket can't get to such an address.
    pub const SOCKETS_NO_ADDRESS: Self = Self(10049);
    /// WSAECONNABORTED (10053): this side has given the connection up.
    pub const SOCKETS_ABORTED: Self = Self(10053);
    /// WSAECONNRESET (10054): the other side has broken off.
    pub const SOCKETS_RESET: Self = Self(10054);
    /// WSAEISCONN (10056): the socket has a connection already.
    pub const SOCKETS_CONNECTED: Self = Self(10056);
    /// WSAENOTCONN (10057): the socket has no connection.
    pub const SOCKETS_NOT_CONNECTED: Self = Self(10057);
    /// WSAESHUTDOWN (10058): the program has shut this direction itself.
    pub const SOCKETS_SHUT: Self = Self(10058);
    /// WSAECONNREFUSED (10061): nobody lets the connection in.
    pub const SOCKETS_REFUSED: Self = Self(10061);
    /// WSAENOTSOCK (10038): no socket has this number.
    pub const NO_SOCKET: Self = Self(10038);
    /// WSAEFAULT (10014): there is no place for the answer.
    pub const SOCKETS_FAULT: Self = Self(10014);
    /// WSAVERNOTSUPPORTED (10092): a program wants an older version of sockets than there is.
    pub const SOCKETS_VERSION: Self = Self(10092);
    /// WSANOTINITIALISED (10093): the program hasn't called `WSAStartup`.
    pub const SOCKETS_NOT_BEGUN: Self = Self(10093);
    /// WSAEINVAL (10022): two things that a program wants don't go together.
    pub const SOCKETS_INVALID: Self = Self(10022);
    /// WSAESOCKTNOSUPPORT (10044): there are no sockets of this kind.
    pub const SOCKETS_NO_KIND: Self = Self(10044);
    /// WSAENOPROTOOPT (10042): nobody knows this option of a socket.
    pub const SOCKETS_NO_OPTION: Self = Self(10042);
    /// WSAEPROTONOSUPPORT (10043): there is no such protocol, or this kind of sockets doesn't have it.
    pub const SOCKETS_NO_PROTOCOL: Self = Self(10043);
    /// WSAEOPNOTSUPP (10045): this socket can't do that.
    pub const SOCKETS_UNWRITTEN: Self = Self(10045);
    /// WSAENOBUFS (10055): there is no room for it, or no port is left.
    pub const SOCKETS_NO_ROOM: Self = Self(10055);
    /// WSATYPE_NOT_FOUND (10109): nobody knows this service.
    pub const NO_SUCH_SERVICE: Self = Self(10109);
    /// WSAHOST_NOT_FOUND (11001): nobody has this name.
    pub const NO_SUCH_HOST: Self = Self(11001);
    /// WSANO_RECOVERY (11003): a name can't be looked for in this way.
    pub const NAMES_REFUSED: Self = Self(11003);
    /// NTE_BAD_FLAGS (0x80090009): a provider of random bytes doesn't know the flag.
    pub const BAD_PROVIDER_FLAGS: Self = Self(0x8009_0009);
    /// CRYPT_E_NOT_FOUND (0x80092004): a store has no more certificates.
    pub const NO_MORE_CERTIFICATES: Self = Self(0x8009_2004);
    /// NTE_PROV_TYPE_NOT_DEF (0x80090017): nobody has such a kind of provider.
    pub const NO_SUCH_PROVIDER_TYPE: Self = Self(0x8009_0017);
    /// NTE_KEYSET_NOT_DEF (0x80090019): this machine has no provider with that name.
    pub const NO_SUCH_PROVIDER: Self = Self(0x8009_0019);
    /// ERROR_MUI_FILE_NOT_FOUND (15100): there are no words in this language.
    pub const MUI_FILE_NOT_FOUND: Self = Self(15100);
    /// ERROR_MUI_FILE_NOT_LOADED (15105): nor would there be any in another one.
    pub const MUI_FILE_NOT_LOADED: Self = Self(15105);

    /// What an answer hits that lies in a guard page. It has no number of its own, and Windows gives that of the status (`memory_pages.json`).
    pub const GUARD_PAGE: Self = Self(NtStatus::STATUS_GUARD_PAGE_VIOLATION.as_u32());

    /// What Win32 says for a status. `None` if the call has done what it should.
    ///
    /// Two of them look like success and aren't: the time is over, and what a thread waited for has gone.
    pub const fn of(status: NtStatus) -> Option<Self> {
        match status {
            NtStatus::STATUS_TIMEOUT => Some(Self::WAIT_TIMEOUT),
            NtStatus::STATUS_ABANDONED_WAIT_0 => Some(Self::ABANDONED_WAIT_0),
            _ if status.is_success() => None,
            _ => match Self::known(status) {
                Some(its) => Some(its),
                None => Some(Self::GEN_FAILURE),
            },
        }
    }
    /// `RtlNtStatusToDosError`: what belongs to any status, whether a call of ours gives it or not. If nobody knows, it's [`MR_MID_NOT_FOUND`].
    ///
    /// [`MR_MID_NOT_FOUND`]: Self::MR_MID_NOT_FOUND
    pub const fn told_for(status: NtStatus) -> Self {
        if let Some(its) = Self::inside(status) {
            return its;
        }
        match Self::known(status) {
            Some(its) => its,
            None => Self::MR_MID_NOT_FOUND,
        }
    }
    /// `FACILITY_WIN32`, with "it has failed" (`HRESULT_FROM_WIN32`). The error is in the lower half.
    const FROM_WIN32: u32 = 0x8007_0000;
    /// The error that a status was [made of](Self::as_status).
    const fn inside(status: NtStatus) -> Option<Self> {
        let raw = status.as_u32();
        if raw & 0xffff_0000 == Self::FROM_WIN32 {
            Some(Self(raw & 0xffff))
        } else {
            None
        }
    }
    /// A status for an error that has none. [`told_for`](Self::told_for) gives the error back.
    pub const fn as_status(self) -> NtStatus {
        NtStatus::from_raw(Self::FROM_WIN32 | self.0 & 0xffff)
    }
    /// What a function for sockets says for a status of our kernel's. The numbers are those of Microsoft's pages for `socket`, `bind` and `listen`, but for two: what nobody has written is an
    /// operation that the socket doesn't support, and for whatever nobody expects there is no room.
    pub const fn of_a_socket(status: NtStatus) -> Self {
        if let Some(its) = Self::inside(status) {
            return its;
        }
        match status {
            NtStatus::STATUS_INVALID_HANDLE | NtStatus::STATUS_OBJECT_TYPE_MISMATCH => {
                Self::NO_SOCKET
            }
            NtStatus::STATUS_ACCESS_VIOLATION
            | NtStatus::STATUS_GUARD_PAGE_VIOLATION
            | NtStatus::STATUS_DATATYPE_MISALIGNMENT => Self::SOCKETS_FAULT,
            NtStatus::STATUS_NOT_IMPLEMENTED => Self::SOCKETS_UNWRITTEN,
            _ => Self::SOCKETS_NO_ROOM,
        }
    }
    /// The pairs that Windows has said (`rust_asks.json`, `first_calls.json`), and some of our own that it wasn't asked about:
    /// `STATUS_INVALID_DEVICE_REQUEST`, `STATUS_FILE_CORRUPT_ERROR`, `STATUS_PROCESS_IS_TERMINATING`, `STATUS_MUTANT_LIMIT_EXCEEDED`,
    /// `STATUS_NAME_TOO_LONG` and those of pipes with a name. For these `named_pipes.json` has what the calls say, and not the status.
    const fn known(status: NtStatus) -> Option<Self> {
        Some(match status {
            NtStatus::STATUS_SUCCESS => Self::NONE,
            NtStatus::STATUS_INVALID_HANDLE | NtStatus::STATUS_OBJECT_TYPE_MISMATCH => {
                Self::INVALID_HANDLE
            }
            NtStatus::STATUS_NO_MEMORY => Self::NOT_ENOUGH_MEMORY,
            NtStatus::STATUS_COMMITMENT_LIMIT => Self::COMMITMENT_LIMIT,
            NtStatus::STATUS_INVALID_IMAGE_FORMAT => Self::BAD_EXE_FORMAT,
            NtStatus::STATUS_INVALID_PARAMETER
            | NtStatus::STATUS_UNABLE_TO_FREE_VM
            | NtStatus::STATUS_INVALID_PAGE_PROTECTION
            | NtStatus::STATUS_INVALID_INFO_CLASS => Self::INVALID_PARAMETER,
            NtStatus::STATUS_CONFLICTING_ADDRESSES
            | NtStatus::STATUS_NOT_COMMITTED
            | NtStatus::STATUS_FREE_VM_NOT_AT_BASE
            | NtStatus::STATUS_MEMORY_NOT_ALLOCATED => Self::INVALID_ADDRESS,
            NtStatus::STATUS_ACCESS_DENIED
            | NtStatus::STATUS_THREAD_IS_TERMINATING
            | NtStatus::STATUS_PROCESS_IS_TERMINATING => Self::ACCESS_DENIED,
            NtStatus::STATUS_SUSPEND_COUNT_EXCEEDED => Self::SIGNAL_REFUSED,
            NtStatus::STATUS_ACCESS_VIOLATION | NtStatus::STATUS_DATATYPE_MISALIGNMENT => {
                Self::NOACCESS
            }
            NtStatus::STATUS_INSUFFICIENT_RESOURCES => Self::NO_SYSTEM_RESOURCES,
            NtStatus::STATUS_MUTANT_NOT_OWNED => Self::NOT_OWNER,
            NtStatus::STATUS_SEMAPHORE_LIMIT_EXCEEDED => Self::TOO_MANY_POSTS,
            NtStatus::STATUS_MUTANT_LIMIT_EXCEEDED => Self::MUTANT_LIMIT_EXCEEDED,
            NtStatus::STATUS_NAME_TOO_LONG => Self::FILENAME_EXCED_RANGE,
            NtStatus::STATUS_PIPE_CLOSING => Self::NO_DATA,
            NtStatus::STATUS_INSTANCE_NOT_AVAILABLE | NtStatus::STATUS_PIPE_NOT_AVAILABLE => {
                Self::PIPE_BUSY
            }
            NtStatus::STATUS_INVALID_PIPE_STATE => Self::BAD_PIPE,
            NtStatus::STATUS_PIPE_CONNECTED => Self::PIPE_CONNECTED,
            NtStatus::STATUS_PIPE_LISTENING => Self::PIPE_LISTENING,
            NtStatus::STATUS_IO_TIMEOUT => Self::SEM_TIMEOUT,
            NtStatus::STATUS_GUARD_PAGE_VIOLATION => Self::GUARD_PAGE,
            NtStatus::STATUS_PIPE_BROKEN => Self::BROKEN_PIPE,
            NtStatus::STATUS_CANCELLED => Self::OPERATION_ABORTED,
            NtStatus::STATUS_NOT_FOUND => Self::NOT_FOUND,
            NtStatus::STATUS_END_OF_FILE => Self::HANDLE_EOF,
            NtStatus::STATUS_NOT_IMPLEMENTED | NtStatus::STATUS_INVALID_DEVICE_REQUEST => {
                Self::INVALID_FUNCTION
            }
            NtStatus::STATUS_OBJECT_NAME_NOT_FOUND => Self::FILE_NOT_FOUND,
            NtStatus::STATUS_OBJECT_PATH_NOT_FOUND => Self::PATH_NOT_FOUND,
            NtStatus::STATUS_OBJECT_NAME_INVALID => Self::INVALID_NAME,
            NtStatus::STATUS_FILE_IS_A_DIRECTORY => Self::ACCESS_DENIED,
            NtStatus::STATUS_NOT_A_DIRECTORY => Self::DIRECTORY,
            NtStatus::STATUS_NO_MORE_FILES => Self::NO_MORE_FILES,
            NtStatus::STATUS_BUFFER_OVERFLOW => Self::MORE_DATA,
            NtStatus::STATUS_FILE_CORRUPT_ERROR => Self::FILE_CORRUPT,
            NtStatus::STATUS_BUFFER_TOO_SMALL => Self::INSUFFICIENT_BUFFER,
            NtStatus::STATUS_INFO_LENGTH_MISMATCH => Self::BAD_LENGTH,
            NtStatus::STATUS_UNSUCCESSFUL => Self::GEN_FAILURE,
            _ => return Self::known_by_number(status.as_u32()),
        })
    }
    /// Those that no call of ours gives. The names are those of "[MS-ERREF]: NTSTATUS Values".
    const fn known_by_number(status: u32) -> Option<Self> {
        Some(Self(match status {
            0x80 => 128,           // STATUS_ABANDONED_WAIT_0
            0x102 => 1460,         // STATUS_TIMEOUT
            0x103 => 997,          // STATUS_PENDING
            0x4000_0000 => 698,    // STATUS_OBJECT_NAME_EXISTS
            0x8000_0002 => 998,    // STATUS_DATATYPE_MISALIGNMENT
            0x8000_001a => 259,    // STATUS_NO_MORE_ENTRIES
            0xc000_0006 => 999,    // STATUS_IN_PAGE_ERROR
            0xc000_000e => 433,    // STATUS_NO_SUCH_DEVICE
            0xc000_000f => 2,      // STATUS_NO_SUCH_FILE
            0xc000_001d => status, // STATUS_ILLEGAL_INSTRUCTION
            0xc000_0035 => 183,    // STATUS_OBJECT_NAME_COLLISION
            0xc000_003b => 161,    // STATUS_OBJECT_PATH_SYNTAX_BAD
            0xc000_0043 => 32,     // STATUS_SHARING_VIOLATION
            0xc000_0044 => 1816,   // STATUS_QUOTA_EXCEEDED
            0xc000_0054 => 33,     // STATUS_FILE_LOCK_CONFLICT
            0xc000_0055 => 33,     // STATUS_LOCK_NOT_GRANTED
            0xc000_0056 => 5,      // STATUS_DELETE_PENDING
            0xc000_007e => 158,    // STATUS_RANGE_NOT_LOCKED
            0xc000_007f => 112,    // STATUS_DISK_FULL
            0xc000_00a2 => 19,     // STATUS_MEDIA_WRITE_PROTECTED
            0xc000_00b0 => 233,    // STATUS_PIPE_DISCONNECTED
            0xc000_00bb => 50,     // STATUS_NOT_SUPPORTED
            0xc000_00e8 => 1784,   // STATUS_INVALID_USER_BUFFER
            0xc000_0101 => 145,    // STATUS_DIRECTORY_NOT_EMPTY
            0xc000_0121 => 5,      // STATUS_CANNOT_DELETE
            0xc000_0135 => 126,    // STATUS_DLL_NOT_FOUND
            0xc000_0139 => 127,    // STATUS_ENTRYPOINT_NOT_FOUND
            0xc000_0194 => 1131,   // STATUS_POSSIBLE_DEADLOCK
            0xc000_01a1 => 307,    // STATUS_INVALID_LOCK_RANGE
            0xc000_0243 => 1224,   // STATUS_USER_MAPPED_FILE
            0xc000_0602 => 1653,   // STATUS_FAIL_FAST_EXCEPTION
            _ => return None,
        }))
    }
    /// Bare: `GetLastError` returns it, and `SetLastError` takes anything.
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}
