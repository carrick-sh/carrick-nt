//! NTSTATUS typed domain newtype and standard NT status codes.
//!
//! Citations:
//! - Microsoft Learn: [NTSTATUS values](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-erref/87f04b9f-0975-4277-a629-87f667db8a00)
//! - Microsoft WDK: `ntstatus.h`

use core::fmt;

/// NTSTATUS status code typed newtype.
///
/// In the Windows NT architecture, NTSTATUS is a 32-bit signed integer where:
/// - Bit 31..30: Severity (00 = Success, 01 = Informational, 10 = Warning, 11 = Error)
/// - Bit 29: Customer / Microsoft flag (0 = Microsoft, 1 = Customer)
/// - Bit 28: Reserved
/// - Bit 27..16: Facility
/// - Bit 15..0: Code
#[repr(transparent)]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct NtStatus(pub u32);

impl NtStatus {
    /// STATUS_SUCCESS (0x00000000): The operation completed successfully.
    pub const STATUS_SUCCESS: Self = Self(0x0000_0000);

    /// STATUS_ABANDONED_WAIT_0 (0x00000080): What a thread waited for has gone.
    pub const STATUS_ABANDONED_WAIT_0: Self = Self(0x0000_0080);

    /// STATUS_TIMEOUT (0x00000102): A time limit is over.
    pub const STATUS_TIMEOUT: Self = Self(0x0000_0102);

    /// STATUS_UNSUCCESSFUL (0xC0000001): The requested operation was unsuccessful.
    pub const STATUS_UNSUCCESSFUL: Self = Self(0xC000_0001);

    /// STATUS_NOT_IMPLEMENTED (0xC0000002): The requested operation is not implemented.
    pub const STATUS_NOT_IMPLEMENTED: Self = Self(0xC000_0002);

    /// STATUS_INVALID_INFO_CLASS (0xC0000003): Nobody can ask by this number.
    pub const STATUS_INVALID_INFO_CLASS: Self = Self(0xC000_0003);

    /// STATUS_INFO_LENGTH_MISMATCH (0xC0000004): The answer is longer than the room for it.
    pub const STATUS_INFO_LENGTH_MISMATCH: Self = Self(0xC000_0004);

    /// STATUS_ACCESS_VIOLATION (0xC0000005): The instruction at 0x%p referenced memory at 0x%p. The memory could not be %s.
    pub const STATUS_ACCESS_VIOLATION: Self = Self(0xC000_0005);

    /// STATUS_IN_PAGE_ERROR (0xC0000006): The required data was not placed into memory because of an I/O error.
    pub const STATUS_IN_PAGE_ERROR: Self = Self(0xC000_0006);

    /// STATUS_DLL_NOT_FOUND (0xC0000135): a program names a library that isn't there.
    pub const STATUS_DLL_NOT_FOUND: Self = Self(0xC000_0135);

    /// STATUS_ENTRYPOINT_NOT_FOUND (0xC0000139): a library doesn't have a function that a program names.
    pub const STATUS_ENTRYPOINT_NOT_FOUND: Self = Self(0xC000_0139);

    /// STATUS_STACK_BUFFER_OVERRUN (0xC0000409): a program has said with `int 0x29` that it's broken.
    pub const STATUS_STACK_BUFFER_OVERRUN: Self = Self(0xC000_0409);

    /// STATUS_FAIL_FAST_EXCEPTION (0xC0000602): a program has ended itself, and nobody was asked.
    pub const STATUS_FAIL_FAST_EXCEPTION: Self = Self(0xC000_0602);

    /// STATUS_NOTIFY_CLEANUP (0x0000010B): the folder's handle has been closed while a read of its news waited.
    pub const STATUS_NOTIFY_CLEANUP: Self = Self(0x0000_010B);

    /// STATUS_NOTIFY_ENUM_DIR (0x0000010C): something has changed in the folder, and there was no room to say what.
    pub const STATUS_NOTIFY_ENUM_DIR: Self = Self(0x0000_010C);

    /// STATUS_PENDING (0x00000103): It isn't over yet. `STILL_ACTIVE` is the same number.
    pub const STATUS_PENDING: Self = Self(0x0000_0103);

    /// STATUS_NO_MEMORY (0xC0000017): There isn't enough memory, or not enough addresses.
    pub const STATUS_NO_MEMORY: Self = Self(0xC000_0017);

    /// STATUS_COMMITMENT_LIMIT (0xC000012D): A program wants more memory than there can be.
    pub const STATUS_COMMITMENT_LIMIT: Self = Self(0xC000_012D);

    /// STATUS_GUARD_PAGE_VIOLATION (0x80000001): A page that marks the end of something was touched, and is a normal page from now on.
    pub const STATUS_GUARD_PAGE_VIOLATION: Self = Self(0x8000_0001);

    /// STATUS_CONFLICTING_ADDRESSES (0xC0000018): The addresses belong to something else.
    pub const STATUS_CONFLICTING_ADDRESSES: Self = Self(0xC000_0018);

    /// STATUS_UNABLE_TO_FREE_VM (0xC000001A): This memory can't be given back like that.
    pub const STATUS_UNABLE_TO_FREE_VM: Self = Self(0xC000_001A);

    /// STATUS_NOT_COMMITTED (0xC000002D): There are no pages, only addresses.
    pub const STATUS_NOT_COMMITTED: Self = Self(0xC000_002D);

    /// STATUS_INVALID_PAGE_PROTECTION (0xC0000045): No page can have this protection.
    pub const STATUS_INVALID_PAGE_PROTECTION: Self = Self(0xC000_0045);

    /// STATUS_FREE_VM_NOT_AT_BASE (0xC000009F): Only a whole region can be given back, from its first page on.
    pub const STATUS_FREE_VM_NOT_AT_BASE: Self = Self(0xC000_009F);

    /// STATUS_MEMORY_NOT_ALLOCATED (0xC00000A0): Nobody has allocated anything there.
    pub const STATUS_MEMORY_NOT_ALLOCATED: Self = Self(0xC000_00A0);

    /// STATUS_MUTANT_NOT_OWNED (0xC0000046): a thread lets a mutex go that it doesn't have.
    pub const STATUS_MUTANT_NOT_OWNED: Self = Self(0xC000_0046);

    /// STATUS_SEMAPHORE_LIMIT_EXCEEDED (0xC0000047): a semaphore would let more waits through than it ever may.
    pub const STATUS_SEMAPHORE_LIMIT_EXCEEDED: Self = Self(0xC000_0047);

    /// STATUS_MUTANT_LIMIT_EXCEEDED (0xC0000191): a thread has a mutex as often as it can.
    pub const STATUS_MUTANT_LIMIT_EXCEEDED: Self = Self(0xC000_0191);

    /// STATUS_NAME_TOO_LONG (0xC0000106): no object can have a name of so many letters.
    pub const STATUS_NAME_TOO_LONG: Self = Self(0xC000_0106);

    /// STATUS_NO_MORE_ENTRIES (0x8000001A): There is no next one.
    pub const STATUS_NO_MORE_ENTRIES: Self = Self(0x8000_001A);

    /// STATUS_QUOTA_EXCEEDED (0xC0000044): there are as many as there may be.
    pub const STATUS_QUOTA_EXCEEDED: Self = Self(0xC000_0044);

    /// STATUS_INSUFFICIENT_RESOURCES (0xC000009A): The kernel has no room for it.
    pub const STATUS_INSUFFICIENT_RESOURCES: Self = Self(0xC000_009A);

    /// STATUS_FILE_LOCK_CONFLICT (0xC0000054): somebody has locked these bytes, and they can't be read or written.
    pub const STATUS_FILE_LOCK_CONFLICT: Self = Self(0xC000_0054);

    /// STATUS_LOCK_NOT_GRANTED (0xC0000055): somebody has some of this part of a file.
    pub const STATUS_LOCK_NOT_GRANTED: Self = Self(0xC000_0055);

    /// STATUS_RANGE_NOT_LOCKED (0xC000007E): nobody has locked this very part, or somebody else has.
    pub const STATUS_RANGE_NOT_LOCKED: Self = Self(0xC000_007E);

    /// STATUS_INVALID_LOCK_RANGE (0xC00001A1): the last byte of this part would have no number.
    pub const STATUS_INVALID_LOCK_RANGE: Self = Self(0xC000_01A1);

    /// STATUS_INVALID_HANDLE (0xC0000008): An invalid handle was specified.
    pub const STATUS_INVALID_HANDLE: Self = Self(0xC000_0008);

    /// STATUS_INVALID_PARAMETER (0xC000000D): An invalid parameter was passed.
    pub const STATUS_INVALID_PARAMETER: Self = Self(0xC000_000D);

    /// STATUS_END_OF_FILE (0xC0000011): The end-of-file marker was reached.
    pub const STATUS_END_OF_FILE: Self = Self(0xC000_0011);

    /// STATUS_ILLEGAL_INSTRUCTION (0xC000001D): An attempt was made to execute an illegal instruction.
    pub const STATUS_ILLEGAL_INSTRUCTION: Self = Self(0xC000_001D);

    /// STATUS_ACCESS_DENIED (0xC0000022): Access is denied.
    pub const STATUS_ACCESS_DENIED: Self = Self(0xC000_0022);

    /// STATUS_OBJECT_NAME_COLLISION (0xC0000035): Something has this name already.
    pub const STATUS_OBJECT_NAME_COLLISION: Self = Self(0xC000_0035);

    /// STATUS_OBJECT_PATH_SYNTAX_BAD (0xC000003B): No folder is given, and the name doesn't begin with a backslash.
    pub const STATUS_OBJECT_PATH_SYNTAX_BAD: Self = Self(0xC000_003B);

    /// STATUS_SHARING_VIOLATION (0xC0000043): Somebody has the file open, and it isn't shared like that.
    pub const STATUS_SHARING_VIOLATION: Self = Self(0xC000_0043);

    /// STATUS_BUFFER_TOO_SMALL (0xC0000023): The specified buffer is too small.
    pub const STATUS_BUFFER_TOO_SMALL: Self = Self(0xC000_0023);

    /// STATUS_OBJECT_TYPE_MISMATCH (0xC0000024): There is a mismatch between the type of object required by the requested operation and the type of object that is specified in the request.
    pub const STATUS_OBJECT_TYPE_MISMATCH: Self = Self(0xC000_0024);

    /// STATUS_OBJECT_NAME_NOT_FOUND (0xC0000034): The object name does not exist.
    pub const STATUS_OBJECT_NAME_NOT_FOUND: Self = Self(0xC000_0034);

    /// STATUS_NONCONTINUABLE_EXCEPTION (0xC0000025): A program wants to go on after an exception that is final.
    pub const STATUS_NONCONTINUABLE_EXCEPTION: Self = Self(0xC000_0025);

    /// STATUS_BAD_FUNCTION_TABLE (0xC00000FF): a program has left all of its frames, and there's nowhere to go on.
    pub const STATUS_BAD_FUNCTION_TABLE: Self = Self(0xC000_00FF);

    /// STATUS_BAD_STACK (0xC0000028): A program wants to go on in a frame that isn't there.
    pub const STATUS_BAD_STACK: Self = Self(0xC000_0028);

    /// STATUS_INVALID_DISPOSITION (0xC0000026): An exception handler gave an answer that isn't one.
    pub const STATUS_INVALID_DISPOSITION: Self = Self(0xC000_0026);

    /// STATUS_UNWIND (0xC0000027): A program leaves its frames without an exception.
    pub const STATUS_UNWIND: Self = Self(0xC000_0027);
    /// STATUS_UNWIND_CONSOLIDATE (0x80000029): A program leaves its frames, and calls a function before they have gone.
    pub const STATUS_UNWIND_CONSOLIDATE: Self = Self(0x8000_0029);

    /// STATUS_FLOAT_DENORMAL_OPERAND (0xC000008D): Floating-point denormal operand.
    pub const STATUS_FLOAT_DENORMAL_OPERAND: Self = Self(0xC000_008D);

    /// STATUS_FLOAT_DIVIDE_BY_ZERO (0xC000008E): Floating-point division by zero.
    pub const STATUS_FLOAT_DIVIDE_BY_ZERO: Self = Self(0xC000_008E);

    /// STATUS_FLOAT_INEXACT_RESULT (0xC000008F): Floating-point inexact result.
    pub const STATUS_FLOAT_INEXACT_RESULT: Self = Self(0xC000_008F);

    /// STATUS_FLOAT_INVALID_OPERATION (0xC0000090): Floating-point invalid operation.
    pub const STATUS_FLOAT_INVALID_OPERATION: Self = Self(0xC000_0090);

    /// STATUS_FLOAT_OVERFLOW, STATUS_FLOAT_STACK_CHECK and STATUS_FLOAT_UNDERFLOW (0xC0000091 to 0xC0000093).
    pub const STATUS_FLOAT_OVERFLOW: Self = Self(0xC000_0091);
    pub const STATUS_FLOAT_STACK_CHECK: Self = Self(0xC000_0092);
    pub const STATUS_FLOAT_UNDERFLOW: Self = Self(0xC000_0093);

    /// STATUS_INTEGER_OVERFLOW (0xC0000095): Integer overflow, also of a division.
    pub const STATUS_INTEGER_OVERFLOW: Self = Self(0xC000_0095);

    /// STATUS_PRIVILEGED_INSTRUCTION (0xC0000096): Privileged instruction.
    pub const STATUS_PRIVILEGED_INSTRUCTION: Self = Self(0xC000_0096);

    /// STATUS_INTEGER_DIVIDE_BY_ZERO (0xC0000094): Integer division by zero.
    pub const STATUS_INTEGER_DIVIDE_BY_ZERO: Self = Self(0xC000_0094);

    /// STATUS_SUSPEND_COUNT_EXCEEDED (0xC000004A): a thread is suspended as often as it can be.
    pub const STATUS_SUSPEND_COUNT_EXCEEDED: Self = Self(0xC000_004A);

    /// STATUS_THREAD_IS_TERMINATING (0xC000004B): it has ended, or is about to.
    pub const STATUS_THREAD_IS_TERMINATING: Self = Self(0xC000_004B);

    /// STATUS_PIPE_CLOSING (0xC00000B1): The specified named pipe is in the closing state.
    pub const STATUS_PIPE_CLOSING: Self = Self(0xC000_00B1);

    /// STATUS_LOCAL_DISCONNECT (0xC000013B): this side of a connection is closed.
    pub const STATUS_LOCAL_DISCONNECT: Self = Self(0xC000_013B);

    /// STATUS_REMOTE_DISCONNECT (0xC000013C): the other side of a connection is closed.
    pub const STATUS_REMOTE_DISCONNECT: Self = Self(0xC000_013C);

    /// STATUS_INVALID_ADDRESS_COMPONENT (0xC0000207): a part of an address can't be right.
    pub const STATUS_INVALID_ADDRESS_COMPONENT: Self = Self(0xC000_0207);

    /// STATUS_CONNECTION_RESET (0xC000020D): the other side has broken a connection off.
    pub const STATUS_CONNECTION_RESET: Self = Self(0xC000_020D);

    /// STATUS_CONNECTION_REFUSED (0xC0000236): nobody lets a connection in.
    pub const STATUS_CONNECTION_REFUSED: Self = Self(0xC000_0236);

    /// STATUS_CONNECTION_ABORTED (0xC0000241): this side has given a connection up.
    pub const STATUS_CONNECTION_ABORTED: Self = Self(0xC000_0241);

    /// STATUS_PIPE_BROKEN (0xC000014B): The pipe operation has failed because the other end of the pipe has been closed.
    pub const STATUS_PIPE_BROKEN: Self = Self(0xC000_014B);

    /// STATUS_INSTANCE_NOT_AVAILABLE (0xC00000AB): a pipe's name has as many pipes as it may.
    pub const STATUS_INSTANCE_NOT_AVAILABLE: Self = Self(0xC000_00AB);

    /// STATUS_PIPE_NOT_AVAILABLE (0xC00000AC): every pipe of a name is taken.
    pub const STATUS_PIPE_NOT_AVAILABLE: Self = Self(0xC000_00AC);

    /// STATUS_INVALID_PIPE_STATE (0xC00000AD): nobody has come to a pipe, so nobody can look what is in it.
    pub const STATUS_INVALID_PIPE_STATE: Self = Self(0xC000_00AD);

    /// STATUS_PIPE_CONNECTED (0xC00000B2): a server waits for somebody who has come already.
    pub const STATUS_PIPE_CONNECTED: Self = Self(0xC000_00B2);

    /// STATUS_PIPE_LISTENING (0xC00000B3): nobody has come to a pipe, so nobody can read or write there.
    pub const STATUS_PIPE_LISTENING: Self = Self(0xC000_00B3);

    /// STATUS_IO_TIMEOUT (0xC00000B5): no pipe of a name was free in time.
    pub const STATUS_IO_TIMEOUT: Self = Self(0xC000_00B5);

    /// STATUS_CANCELLED (0xC0000120): somebody has ended a read or a write before it was done.
    pub const STATUS_CANCELLED: Self = Self(0xC000_0120);

    /// STATUS_NOT_FOUND (0xC0000225): there is nothing to cancel.
    pub const STATUS_NOT_FOUND: Self = Self(0xC000_0225);

    /// STATUS_DATATYPE_MISALIGNMENT (0x80000002): A data type misalignment was detected in a load or store instruction.
    pub const STATUS_DATATYPE_MISALIGNMENT: Self = Self(0x8000_0002);

    /// STATUS_BREAKPOINT (0x80000003): A breakpoint has been reached.
    pub const STATUS_BREAKPOINT: Self = Self(0x8000_0003);

    /// STATUS_SINGLE_STEP (0x80000004): A single step or trace operation has just been completed.
    pub const STATUS_SINGLE_STEP: Self = Self(0x8000_0004);

    /// STATUS_NO_MORE_FILES (0x80000006): a list of a folder is at its end.
    pub const STATUS_NO_MORE_FILES: Self = Self(0x8000_0006);

    /// STATUS_BUFFER_OVERFLOW (0x80000005): not even one entry has room.
    pub const STATUS_BUFFER_OVERFLOW: Self = Self(0x8000_0005);

    /// STATUS_INVALID_DEVICE_REQUEST (0xC0000010): nothing of this kind can do that.
    pub const STATUS_INVALID_DEVICE_REQUEST: Self = Self(0xC000_0010);

    /// STATUS_OBJECT_NAME_INVALID (0xC0000033): no file can have this name.
    pub const STATUS_OBJECT_NAME_INVALID: Self = Self(0xC000_0033);

    /// STATUS_OBJECT_PATH_NOT_FOUND (0xC000003A): a folder on the way to it isn't there.
    pub const STATUS_OBJECT_PATH_NOT_FOUND: Self = Self(0xC000_003A);

    /// STATUS_DLL_INIT_FAILED (0xC0000142): a library has said no as its program began.
    pub const STATUS_DLL_INIT_FAILED: Self = Self(0xC000_0142);
    /// STATUS_INVALID_FILE_FOR_SECTION (0xC0000020): a library's file is empty.
    pub const STATUS_INVALID_FILE_FOR_SECTION: Self = Self(0xC000_0020);
    /// STATUS_INVALID_IMAGE_NOT_MZ (0xC000012F): a library's file is something else, such as a text.
    pub const STATUS_INVALID_IMAGE_NOT_MZ: Self = Self(0xC000_012F);
    /// STATUS_INVALID_IMAGE_FORMAT (0xC000007B): what should become a program is none.
    pub const STATUS_INVALID_IMAGE_FORMAT: Self = Self(0xC000_007B);
    /// STATUS_PROCESS_IS_TERMINATING (0xC000010A): the program is ending, and nothing new begins in it.
    pub const STATUS_PROCESS_IS_TERMINATING: Self = Self(0xC000_010A);

    /// STATUS_FILE_IS_A_DIRECTORY (0xC00000BA).
    pub const STATUS_FILE_IS_A_DIRECTORY: Self = Self(0xC000_00BA);

    /// STATUS_NOT_A_DIRECTORY (0xC0000103): a file has a backslash behind its name.
    pub const STATUS_NOT_A_DIRECTORY: Self = Self(0xC000_0103);

    /// STATUS_FILE_CORRUPT_ERROR (0xC0000102): what somebody has stored makes no sense.
    pub const STATUS_FILE_CORRUPT_ERROR: Self = Self(0xC000_0102);

    /// STATUS_DISK_FULL (0xC000007F): there is no room for one more file.
    pub const STATUS_DISK_FULL: Self = Self(0xC000_007F);
    /// STATUS_DELETE_PENDING (0xC0000056): somebody has said that the file goes, and it's still open.
    pub const STATUS_DELETE_PENDING: Self = Self(0xC000_0056);

    /// STATUS_NOT_SUPPORTED (0xC00000BB): a flag that nobody knows.
    pub const STATUS_NOT_SUPPORTED: Self = Self(0xC000_00BB);

    /// STATUS_INVALID_USER_BUFFER (0xC00000E8): some of the program's bytes aren't there.
    pub const STATUS_INVALID_USER_BUFFER: Self = Self(0xC000_00E8);

    /// STATUS_DIRECTORY_NOT_EMPTY (0xC0000101).
    pub const STATUS_DIRECTORY_NOT_EMPTY: Self = Self(0xC000_0101);

    /// STATUS_CANNOT_DELETE (0xC0000121): the file is read-only, or a program has it in its memory.
    pub const STATUS_CANNOT_DELETE: Self = Self(0xC000_0121);

    /// STATUS_FILE_DELETED (0xC0000123): the handle is good, and its name has gone.
    pub const STATUS_FILE_DELETED: Self = Self(0xC000_0123);

    /// STATUS_USER_MAPPED_FILE (0xC0000243): a program has it in its memory, so it can't be made shorter.
    pub const STATUS_USER_MAPPED_FILE: Self = Self(0xC000_0243);

    /// Creates an `NtStatus` from a raw `u32`.
    #[inline]
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// Returns the raw status code as `u32`.
    #[inline]
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// Returns the status code as a signed 32-bit integer (`i32`), matching native NTSTATUS.
    #[inline]
    pub const fn as_i32(self) -> i32 {
        self.0 as i32
    }

    /// Returns `true` if this status indicates success (Severity 0 or positive signed value).
    ///
    /// Corresponds to standard macro `NT_SUCCESS(Status) ((NTSTATUS)(Status) >= 0)`.
    #[inline]
    pub const fn is_success(self) -> bool {
        self.as_i32() >= 0
    }

    /// Returns `true` if this status code represents an error (Severity 11b, bit 31 set).
    #[inline]
    pub const fn is_error(self) -> bool {
        (self.0 >> 30) == 3
    }

    /// Returns `true` if this status code represents a warning (Severity 10b).
    #[inline]
    pub const fn is_warning(self) -> bool {
        (self.0 >> 30) == 2
    }

    /// Returns `true` if this status code represents informational status (Severity 01b).
    #[inline]
    pub const fn is_informational(self) -> bool {
        (self.0 >> 30) == 1
    }
}

impl fmt::Debug for NtStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::STATUS_SUCCESS => write!(f, "STATUS_SUCCESS (0x{:08X})", self.0),
            Self::STATUS_UNSUCCESSFUL => write!(f, "STATUS_UNSUCCESSFUL (0x{:08X})", self.0),
            Self::STATUS_NOT_IMPLEMENTED => write!(f, "STATUS_NOT_IMPLEMENTED (0x{:08X})", self.0),
            Self::STATUS_ACCESS_VIOLATION => {
                write!(f, "STATUS_ACCESS_VIOLATION (0x{:08X})", self.0)
            }
            Self::STATUS_INVALID_HANDLE => write!(f, "STATUS_INVALID_HANDLE (0x{:08X})", self.0),
            Self::STATUS_INVALID_PARAMETER => {
                write!(f, "STATUS_INVALID_PARAMETER (0x{:08X})", self.0)
            }
            Self::STATUS_END_OF_FILE => write!(f, "STATUS_END_OF_FILE (0x{:08X})", self.0),
            Self::STATUS_ACCESS_DENIED => write!(f, "STATUS_ACCESS_DENIED (0x{:08X})", self.0),
            Self::STATUS_BUFFER_TOO_SMALL => {
                write!(f, "STATUS_BUFFER_TOO_SMALL (0x{:08X})", self.0)
            }
            Self::STATUS_OBJECT_TYPE_MISMATCH => {
                write!(f, "STATUS_OBJECT_TYPE_MISMATCH (0x{:08X})", self.0)
            }
            Self::STATUS_OBJECT_NAME_NOT_FOUND => {
                write!(f, "STATUS_OBJECT_NAME_NOT_FOUND (0x{:08X})", self.0)
            }
            _ => write!(f, "NtStatus(0x{:08X})", self.0),
        }
    }
}

impl fmt::Display for NtStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:08X}", self.0)
    }
}

impl From<u32> for NtStatus {
    #[inline]
    fn from(val: u32) -> Self {
        Self(val)
    }
}

impl From<NtStatus> for u32 {
    #[inline]
    fn from(status: NtStatus) -> Self {
        status.0
    }
}
