//! Clean-room NT wire structure definitions with stable `repr(C)` layouts.
//!
//! Citations:
//! - Microsoft Learn: `IO_STATUS_BLOCK` (WDK)
//!   <https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/wdm/ns-wdm-_io_status_block>
//! - Microsoft Learn: `UNICODE_STRING` (Subauth)
//!   <https://learn.microsoft.com/en-us/windows/win32/api/subauth/ns-subauth-unicode_string>
//! - Microsoft Learn: `OBJECT_ATTRIBUTES` (WDK)
//!   <https://learn.microsoft.com/en-us/windows/win32/api/ntdef/ns-ntdef-_object_attributes>
//! - Microsoft Learn: `CLIENT_ID` (Winternl.h)
//!   <https://learn.microsoft.com/en-us/windows/win32/api/winternl/ns-winternl-teb>

use crate::error::Win32Error;
use crate::handle::NtHandle;
use crate::image::Rva;
use crate::name::MachineName;
use crate::pointer::GuestVa;
use crate::status::NtStatus;
use carrick_wire::record;
use core::mem::{align_of, offset_of, size_of};

/// Clean-room NT `IO_STATUS_BLOCK` wire structure.
///
/// On x86_64 Windows:
/// - Offset 0: `Status` (NTSTATUS, 4 bytes)
/// - Offset 4: Padding (4 bytes)
/// - Offset 8: `Information` (ULONG_PTR, 8 bytes)
/// - Size: 16 bytes, Align: 8 bytes
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct IoStatusBlock {
    /// Completion status of the I/O operation.
    pub status: NtStatus,
    /// Explicit padding aligning `information` to 8 bytes.
    pub _padding: u32,
    /// Number of bytes transferred or request-dependent status information.
    pub information: u64,
}

impl IoStatusBlock {
    /// Creates a new successful `IoStatusBlock` with the given transferred byte count.
    #[inline]
    pub const fn success(bytes_transferred: u64) -> Self {
        Self {
            status: NtStatus::STATUS_SUCCESS,
            _padding: 0,
            information: bytes_transferred,
        }
    }

    /// Creates an `IoStatusBlock` reporting an error status code.
    #[inline]
    pub const fn error(status: NtStatus) -> Self {
        Self {
            status,
            _padding: 0,
            information: 0,
        }
    }
}

record! {
    /// Clean-room NT `UNICODE_STRING` wire structure.
    ///
    /// On x86_64 Windows:
    /// - Offset 0: `Length` (USHORT, 2 bytes)
    /// - Offset 2: `MaximumLength` (USHORT, 2 bytes)
    /// - Offset 4: Padding (4 bytes)
    /// - Offset 8: `Buffer` (PWSTR, 8 bytes)
    /// - Size: 16 bytes, Align: 8 bytes
    #[derive(Default)]
    pub struct UnicodeString {
        /// Length of the string in bytes (not UTF-16 code units), excluding any null terminator.
        pub length: u16,
        /// Total allocation size of the buffer in bytes.
        pub maximum_length: u16,
        /// Explicit padding aligning `buffer` to 8 bytes.
        pub _padding: u32,
        /// Guest virtual address of the UTF-16 buffer.
        pub buffer: GuestVa,
    }
}

impl UnicodeString {
    /// Creates an empty `UnicodeString`.
    #[inline]
    pub const fn empty() -> Self {
        Self {
            length: 0,
            maximum_length: 0,
            _padding: 0,
            buffer: GuestVa::NULL,
        }
    }

    /// Creates a `UnicodeString` with explicit length, capacity, and buffer pointer.
    #[inline]
    pub const fn new(length: u16, maximum_length: u16, buffer: GuestVa) -> Self {
        Self {
            length,
            maximum_length,
            _padding: 0,
            buffer,
        }
    }
}

/// Clean-room NT `OBJECT_ATTRIBUTES` wire structure.
///
/// On x86_64 Windows:
/// - Offset 0: `Length` (ULONG, 4 bytes)
/// - Offset 4: Padding (4 bytes)
/// - Offset 8: `RootDirectory` (HANDLE, 8 bytes)
/// - Offset 16: `ObjectName` (PUNICODE_STRING, 8 bytes)
/// - Offset 24: `Attributes` (ULONG, 4 bytes)
/// - Offset 28: Padding (4 bytes)
/// - Offset 32: `SecurityDescriptor` (PVOID, 8 bytes)
/// - Offset 40: `SecurityQualityOfService` (PVOID, 8 bytes)
/// - Size: 48 bytes, Align: 8 bytes
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectAttributes {
    /// Size of this structure in bytes (must be 48 on x86_64).
    pub length: u32,
    /// Explicit padding aligning `root_directory` to 8 bytes.
    pub _padding1: u32,
    /// Optional root directory handle for relative path opens.
    pub root_directory: NtHandle,
    /// Guest virtual address of `UnicodeString` object path.
    pub object_name: GuestVa,
    /// Object attribute flags (OBJ_CASE_INSENSITIVE, OBJ_INHERIT, etc.).
    pub attributes: u32,
    /// Explicit padding aligning `security_descriptor` to 8 bytes.
    pub _padding2: u32,
    /// Optional security descriptor pointer.
    pub security_descriptor: GuestVa,
    /// Optional security quality-of-service pointer.
    pub security_quality_of_service: GuestVa,
}

impl ObjectAttributes {
    /// Creates a minimal `ObjectAttributes` specifying only an object name.
    #[inline]
    pub const fn with_name(object_name: GuestVa, attributes: u32) -> Self {
        Self {
            length: size_of::<Self>() as u32,
            _padding1: 0,
            root_directory: NtHandle::NULL,
            object_name,
            attributes,
            _padding2: 0,
            security_descriptor: GuestVa::NULL,
            security_quality_of_service: GuestVa::NULL,
        }
    }
}

record! {
    /// Where a process finds its command line, and what our libraries need beside it.
    ///
    /// Microsoft's page for `RTL_USER_PROCESS_PARAMETERS` (winternl.h) has the first four fields, and calls the first two reserved:
    /// <https://learn.microsoft.com/en-us/windows/win32/api/winternl/ns-winternl-rtl_user_process_parameters>.
    /// The rest is [`OurParameters`].
    #[derive(Default)]
    pub struct RtlUserProcessParameters {
        pub reserved1: [u8; 16],
        pub reserved2: [GuestVa; 10],
        pub image_path_name: UnicodeString,
        pub command_line: UnicodeString,
        pub ours: OurParameters,
    }
}

record! {
    /// Ours. Our loader writes them and our `kernel32` reads them, and nobody else may. No public page says where Windows keeps
    /// such things, so they lie behind everything that a page has, and the order is our own.
    #[derive(Default)]
    pub struct OurParameters {
        pub standard_input: NtHandle,
        pub standard_output: NtHandle,
        pub standard_error: NtHandle,
        /// The variables, as `GetEnvironmentStringsW` gives them.
        pub environment: GuestVa,
        /// The folder in which it begins: what is behind `C:\`, without a backslash at its end. Our `ntdll` goes there before anything of the program's
        /// runs.
        pub folder: UnicodeString,
        /// The list of all parts of the program that each launch has. Whoever starts the program once more gives it to our kernel.
        pub list: GuestVa,
        /// Bare: a count of bytes.
        pub list_len: u64,
        /// The program, and behind it each library that is there from the start: a list of [`LoadedImage`]. Its pages can only be read, until the program itself changes that.
        pub images: GuestVa,
        /// Bare: a count.
        pub images_count: u64,
        /// How long a thread's stack is if its maker doesn't say. The program's file says so (`SizeOfStackReserve`).
        ///
        /// Bare: a count of bytes.
        pub stack_len: u64,
        pub above_stacks: AboveStacks,
        /// Those that hear of something: a list of [`HearingFile`], in the order in which they hear that the program begins. Nobody can write to it.
        pub hears: GuestVa,
        /// Bare: a count.
        pub hears_count: u64,
        /// Where the region of the process's heap begins. It's there before the first thread, and all of it is zeros.
        pub heap: GuestVa,
        pub missing: MissingFunctions,
        pub left: LeftForLibraries,
        pub base: BaseList,
        /// Whoever is started by this program has the same.
        pub name: MachineName,
        pub start: StartsLike,
    }
    /// Ours: what whoever started the program has said of the start in `STARTUPINFOW`, as [`StartupInfo`](crate::StartupInfo) shows it to the program. For the first program it's
    /// what the host says.
    ///
    /// Bare: as in `STARTUPINFOW`.
    #[derive(Default)]
    pub struct StartsLike {
        pub window: [u32; 7],
        pub flags: u32,
        pub show: u16,
        /// A count of bytes.
        pub block_len: u16,
        pub _gap: u32,
        /// The block for the program's C library. Null if there is none.
        pub block: GuestVa,
    }
    /// Ours: what the files that are there from the start have left of the limits for all files of a program. Libraries that come later take from that. `carrick-pe-loader` has the limits.
    ///
    /// Bare: counts, and one of bytes.
    #[derive(Default)]
    pub struct LeftForLibraries {
        pub libraries: u64,
        pub bytes: u64,
        pub imports: u64,
        pub exports: u64,
    }
    /// Ours: the list of parts that a program from another file begins with: our libraries, an empty place for the program in the list of images, a heap, and a short stack. The new
    /// program's own file isn't in it. Our `ntdll` reads that there ([`NewProgram::file`]), and makes the stack that the file wants.
    ///
    /// Each program has this list, and it's the same in each.
    ///
    /// Bare: counts, and two of them are of bytes.
    #[derive(Default)]
    pub struct BaseList {
        pub list: GuestVa,
        pub list_len: u64,
        /// In the new program: its list of images. The program itself is the first one there, and its `ntdll` fills that in.
        pub images: GuestVa,
        pub images_count: u64,
        /// Behind that list: room for one [`HearingFile`], the program.
        pub hears: GuestVa,
        /// Until the last byte that only our `ntdll` writes.
        pub images_len: u64,
        /// In the new program: where its stack's place begins, with the 64 KiB that nobody may touch.
        pub stack: GuestVa,
        /// With the data of the thread above it.
        pub longest_stack: u64,
    }
    /// Ours: the functions that the program's files name and nobody has, if whoever started it has let it start all the same.
    ///
    /// Each has a page of its own that nobody may touch, one behind the other. So whatever the program does with one of them, it gets no answer.
    #[derive(Default)]
    pub struct MissingFunctions {
        /// The page of the first one. It's there without any too, for a program from another file. Whether that one may lack something isn't here: its maker could write something else. Our kernel tells
        /// its first thread.
        pub pages: GuestVa,
        /// What the program says as it ends: a list of [`LastWords`], one for each page. Nobody can write to it.
        pub words: GuestVa,
        /// Bare: a count.
        pub count: u64,
    }
}
record! {
    /// Ours: what a program says as it ends, in UTF-8: one text right behind the other.
    pub struct LastWords {
        /// All functions of one library have the same one.
        pub library: LastWord,
        pub rest: LastWord,
    }
}
record! {
    /// Ours: one of the two texts of [`LastWords`].
    pub struct LastWord {
        pub at: GuestVa,
        /// Bare: a count of bytes.
        pub len: u64,
    }
}
record! {
    /// Ours: a program's times, as `GetProcessTimes` gives them. Each is in units of 100 ns.
    ///
    /// Bare: numbers for the program.
    #[derive(Default)]
    pub struct ProgramTimes {
        /// Since 1601.
        pub began: u64,
        /// Since 1601, or 0 while it runs.
        pub ended: u64,
        /// How long the kernel has worked for it.
        pub kernel: u64,
        /// How long its own instructions have run.
        pub user: u64,
    }
    /// Ours: the same for a thread, as `GetThreadTimes` and `QueryThreadCycleTime` give them.
    ///
    /// Bare: a number for the program.
    #[derive(Default)]
    pub struct ThreadTimes {
        pub times: ProgramTimes,
        /// The kernel's part and its own together, in ticks of the clock that the kernel counts by.
        pub cycles: u64,
    }
    /// Ours: what a program says to our kernel that starts another one ([`NtServiceId::StartsProgram`](crate::NtServiceId::StartsProgram)).
    ///
    /// The kernel believes nothing of it. Which file the new program is, which container it's in and what it may do isn't here: all of that is its
    /// maker's.
    pub struct NewProgram {
        /// A list of parts, as our loader writes one, with what the new program is told.
        pub payload: GuestVa,
        /// Bare: a count of bytes.
        pub len: u64,
        pub along: GoesAlong,
        /// The new program's own file, which the maker has open to read, if the list is the one for another file ([`BaseList`]). The new program gets a handle of its own for the same open,
        /// and its first thread reads the file with that. Null: all of the program is in the list.
        pub file: NtHandle,
    }
    /// Which of the maker's handles go along.
    ///
    /// Bare: a word of our own, and a count of handles.
    pub struct GoesAlong {
        which: u64,
        list: GuestVa,
        count: u64,
    }
}
/// The same, as whoever reads it wants it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    Nothing,
    /// All that are marked.
    Marked,
    /// Those in a list, and each has to be marked.
    ///
    /// Bare: a count of handles.
    Only {
        list: GuestVa,
        count: u64,
    },
}
impl GoesAlong {
    const NONE: u64 = 0;
    const ALL: u64 = 1;
    const SOME: u64 = 2;
    pub const NOTHING: GoesAlong = Self::new(Self::NONE, GuestVa::NULL, 0);
    pub const MARKED: GoesAlong = Self::new(Self::ALL, GuestVa::NULL, 0);
    const fn new(which: u64, list: GuestVa, count: u64) -> GoesAlong {
        GoesAlong { which, list, count }
    }
    /// Bare: a count of handles.
    pub fn only(list: GuestVa, count: u64) -> GoesAlong {
        Self::new(Self::SOME, list, count)
    }
    /// `None` if a program has written something else.
    pub fn along(self) -> Option<Along> {
        let GoesAlong { which, list, count } = self;
        match which {
            Self::NONE => Some(Along::Nothing),
            Self::ALL => Some(Along::Marked),
            Self::SOME => Some(Along::Only { list, count }),
            _ => None,
        }
    }
}
record! {
    /// Ours: what each thread has above its stack because files ask for it (their `.tls` sections). All zeros if no file has such data or a function that hears of
    /// anything.
    #[derive(Default)]
    pub struct AboveStacks {
        /// So much room is there.
        ///
        /// Bare: a count of bytes.
        pub takes: u64,
        /// Bare: a count of files with data.
        pub files: u64,
    }
}
record! {
    /// Ours: a file with data for each thread, or with functions that hear of the beginning and end of threads and of the program.
    #[derive(Default)]
    pub struct HearingFile {
        /// Where the file lies. Each of its functions is told that.
        pub image: GuestVa,
        /// A library's entry point. Null if it has none, and for the program: its entry point is no such function.
        pub entry: GuestVa,
        /// The other functions: a list with a zero behind it, in the file itself. Null if there is none.
        pub functions: GuestVa,
        /// What each thread's data begins with, in the file itself.
        pub first: GuestVa,
        /// So much of it is copied from there. The rest is zeros.
        ///
        /// Bare: a count of bytes.
        pub copied: u64,
        /// Where the data is.
        ///
        /// Bare: a count of bytes from the stack's end.
        pub at: u64,
        pub number: DataNumber,
    }
}
record! {
    /// Which place in a thread's list is a file's. The file itself has this number too, and finds its data by it.
    ///
    /// Bare: a word of our own.
    #[derive(Default)]
    pub struct DataNumber(pub u64);
}
impl DataNumber {
    /// The file has no data.
    pub const NONE: DataNumber = DataNumber(u64::MAX);
}
record! {
    /// Ours: where a program or a library lies, its list of functions with unwind data, and what it offers to others. A length of 0 says that there is
    /// none.
    pub struct LoadedImage {
        pub base: GuestVa,
        /// Bare: a count of bytes.
        pub len: u32,
        pub functions: Rva,
        /// Bare: a count of bytes.
        pub functions_len: u32,
        pub exports: Rva,
        /// Bare: a count of bytes.
        pub exports_len: u32,
        pub numbers: Numbers,
        /// The whole path of its file. The program has none here: whoever starts it says one.
        pub path: UnicodeString,
    }
}
record! {
    /// Ours: what the numbers of a library's functions are worth.
    ///
    /// Bare: a word of our own.
    pub struct Numbers(pub u32);
}
impl Numbers {
    /// It's one of our own libraries, and Windows has other numbers for the same functions.
    pub const OURS: Numbers = Numbers(0);
    /// Whoever has made the file has chosen them.
    pub const OF_ITS_FILE: Numbers = Numbers(1);
}
impl Default for LoadedImage {
    /// None.
    fn default() -> Self {
        LoadedImage {
            base: GuestVa::NULL,
            len: 0,
            functions: Rva(0),
            functions_len: 0,
            exports: Rva(0),
            exports_len: 0,
            numbers: Numbers::OURS,
            path: UnicodeString::empty(),
        }
    }
}

record! {
    /// The beginning of the block of a process.
    ///
    /// All of it is from Microsoft's page for `PEB` (winternl.h):
    /// <https://learn.microsoft.com/en-us/windows/win32/api/winternl/ns-winternl-peb>. What the page calls reserved is zero here.
    #[derive(Default)]
    pub struct Peb {
        pub reserved1: [u8; 2],
        pub being_debugged: u8,
        pub reserved2: [u8; 1],
        /// The compiler would leave this gap too, because a pointer comes next.
        pub _gap: u32,
        pub reserved3: [GuestVa; 2],
        pub ldr: GuestVa,
        pub process_parameters: GuestVa,
    }
}

record! {
    /// The beginning of the block of a thread. GS points to it.
    ///
    /// Microsoft's page for `TEB` (winternl.h) has twelve reserved pointers, and then the one to the [`Peb`]:
    /// <https://learn.microsoft.com/en-us/windows/win32/api/winternl/ns-winternl-teb>. That GS points to it is in the table of
    /// registers in "Overview of ARM64EC ABI conventions".
    ///
    /// The first seven are the `NT_TIB` of Microsoft's header `winnt.h`, where programs find their stack.
    #[derive(Default)]
    pub struct Teb {
        pub exceptions: GuestVa,
        /// The first address above the stack.
        pub stack_base: GuestVa,
        /// The lowest address of the stack. All of it is there from the first step on.
        pub stack_limit: GuestVa,
        pub sub_system: GuestVa,
        pub fiber: GuestVa,
        /// Programs may have something of their own here.
        pub arbitrary: GuestVa,
        /// Where this block is.
        pub itself: GuestVa,
        pub reserved1: [GuestVa; 2],
        /// Ours, in one of the pointers that the page calls reserved: the number that `GetCurrentThreadId` says.
        pub number: u64,
        pub reserved2: GuestVa,
        /// Where the thread's own data is, for each file that has some: a list, and the program has the first place in it if it has data. Our `ntdll` makes it on the heap. The page calls this
        /// reserved too. Programs built with LLVM read it here by themselves (`llvm/lib/Target/X86/X86ISelLowering.cpp`, Apache-2.0 with
        /// LLVM exceptions).
        pub thread_local: GuestVa,
        pub process_environment_block: GuestVa,
        /// What `GetLastError` says. The page calls this reserved too. Programs built by Go read it here by themselves, without a call
        /// (its runtime for Windows on x86-64, which has a BSD licence).
        pub last_error: Win32Error,
        pub _gap: u32,
    }
}

// ============================================================================
// Compile-Time Size, Alignment, and Offset Assertions (x86_64 NT ABI)
// ============================================================================

const _: () = {
    // IO_STATUS_BLOCK
    assert!(size_of::<IoStatusBlock>() == 16);
    assert!(align_of::<IoStatusBlock>() == 8);
    assert!(offset_of!(IoStatusBlock, status) == 0);
    assert!(offset_of!(IoStatusBlock, information) == 8);

    // UNICODE_STRING
    assert!(size_of::<UnicodeString>() == 16);
    assert!(align_of::<UnicodeString>() == 8);
    assert!(offset_of!(UnicodeString, length) == 0);
    assert!(offset_of!(UnicodeString, maximum_length) == 2);
    assert!(offset_of!(UnicodeString, buffer) == 8);

    // OBJECT_ATTRIBUTES
    assert!(size_of::<ObjectAttributes>() == 48);
    assert!(align_of::<ObjectAttributes>() == 8);
    assert!(offset_of!(ObjectAttributes, length) == 0);
    assert!(offset_of!(ObjectAttributes, root_directory) == 8);
    assert!(offset_of!(ObjectAttributes, object_name) == 16);
    assert!(offset_of!(ObjectAttributes, attributes) == 24);
    assert!(offset_of!(ObjectAttributes, security_descriptor) == 32);
    assert!(offset_of!(ObjectAttributes, security_quality_of_service) == 40);

    // RTL_USER_PROCESS_PARAMETERS, and ours behind it
    assert!(align_of::<RtlUserProcessParameters>() == 8);
    assert!(offset_of!(RtlUserProcessParameters, image_path_name) == 16 + 10 * 8);
    assert!(offset_of!(RtlUserProcessParameters, command_line) == 16 + 10 * 8 + 16);
    assert!(offset_of!(RtlUserProcessParameters, ours) == 16 + 10 * 8 + 2 * 16);

    // PEB
    assert!(align_of::<Peb>() == 8);
    assert!(offset_of!(Peb, being_debugged) == 2);
    assert!(offset_of!(Peb, ldr) == 8 + 2 * 8);
    assert!(offset_of!(Peb, process_parameters) == 8 + 3 * 8);

    // TEB
    assert!(align_of::<Teb>() == 8);
    assert!(offset_of!(Teb, stack_base) == 8);
    assert!(offset_of!(Teb, stack_limit) == 2 * 8);
    assert!(offset_of!(Teb, itself) == 6 * 8);
    assert!(offset_of!(Teb, thread_local) == 11 * 8);
    assert!(offset_of!(Teb, process_environment_block) == 12 * 8);
    assert!(offset_of!(Teb, last_error) == 13 * 8);
};
