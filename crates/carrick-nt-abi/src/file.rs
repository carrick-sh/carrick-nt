//! What our kernel says of files, and how a program asks for one.
//!
//! Citations:
//! - Microsoft Learn: FILE_FULL_DIR_INFORMATION structure (ntifs.h)
//! - Microsoft Learn: File Attribute Constants
//! - Microsoft Learn: File Access Rights Constants; Generic Access Rights
//! - Microsoft Learn: NtCreateFile function (ntifs.h)
//! - Microsoft Learn: FILE_RENAME_INFORMATION, FILE_DISPOSITION_INFORMATION_EX and FILE_BASIC_INFORMATION structures (ntifs.h, ntddk.h, wdm.h)
use crate::NtHandle;
use carrick_wire::record;

/// `FILE_ATTRIBUTE_READONLY`. It says nothing about a folder, so none has it.
pub const READ_ONLY: u32 = 1;
/// `FILE_ATTRIBUTE_DIRECTORY`.
pub const FOLDER: u32 = 0x10;

/// Our own: how a program opens `NUL` (`CreateFileW`). A file knows more than that: `FileAsked` in `carrick-nt-user`.
///
/// Bare: bits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opens(u32);
impl Opens {
    /// Nobody wants to read it.
    pub const TO_ASK: Opens = Opens(0);
    /// `FILE_READ_DATA`.
    pub const TO_READ: Opens = Opens(1);
    /// `FILE_FLAG_OVERLAPPED`: each read says from where, and the file has no place of its own.
    pub const WITHOUT_A_PLACE: Opens = Opens(4);
    /// `FILE_WRITE_DATA`.
    pub const TO_WRITE: Opens = Opens(8);
    /// Both.
    #[must_use]
    pub const fn with(self, other: Opens) -> Opens {
        Opens(self.0 | other.0)
    }
    pub const fn has(self, other: Opens) -> bool {
        self.0 & other.0 == other.0
    }
    /// Bare: as a program or our `kernel32` has written it.
    pub const fn from_u32(bits: u32) -> Opens {
        Opens(bits)
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// Our own: all that is known of an open file.
///
/// Bare: numbers for programs.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileFacts {
    /// In bytes. A folder has none.
    pub len: u64,
    /// The same for all handles of this file, and for no other one of this program.
    pub number: u64,
    /// When it was made, in units of 100 ns since 1601.
    pub made: u64,
    /// When it was last read.
    pub read: u64,
    /// When it was last written to.
    pub changed: u64,
    /// When anything of it was changed, also its name or its marks.
    pub touched: u64,
    /// [`READ_ONLY`] or [`FOLDER`].
    pub attributes: u32,
    pub links: u32,
}
impl FileFacts {
    /// Whether its last name goes or has gone, as `DeletePending` says it. A folder always has one link, so of that nobody hears it.
    #[must_use]
    pub const fn has_no_name(&self) -> bool {
        self.links == 0
    }
}

/// `FILE_FULL_DIR_INFORMATION`: one name in a folder. The name follows, in UTF-16 and without a zero, and then the next of these, at a multiple of 8.
///
/// Bare: numbers for programs, as the page has them.
#[repr(C, packed(4))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderEntry {
    /// How far it is to the next one, or 0.
    pub next: u32,
    pub place: u32,
    pub made: u64,
    pub read: u64,
    pub changed: u64,
    pub touched: u64,
    pub len: u64,
    pub takes: u64,
    pub attributes: u32,
    /// In bytes.
    pub name_len: u32,
    pub more_len: u32,
}
const _: () = assert!(size_of::<FolderEntry>() == 68);

/// The number of the volume that has all of our files. It says "NT" and is ours.
pub const VOLUME_NUMBER: u32 = 0x4e54_0001;

/// Our own: how a program wants the names of a folder.
///
/// Bare: bits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lists(u32);
impl Lists {
    /// From the place where the list before has ended, each as a [`FolderEntry`].
    pub const ON: Lists = Lists(0);
    /// From the first name on.
    pub const ANEW: Lists = Lists(1);
    /// Each as a `FILE_DIRECTORY_INFORMATION`: that is a [`FolderEntry`] without its last number, and the name follows at once.
    pub const PLAIN: Lists = Lists(2);
    /// Bare: as our `ntdll` has written it.
    pub const fn from_u32(bits: u32) -> Lists {
        Lists(bits)
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
    /// Both.
    #[must_use]
    pub const fn with(self, other: Lists) -> Lists {
        Lists(self.0 | other.0)
    }
    /// Whether it says so.
    pub const fn has(self, other: Lists) -> bool {
        self.0 & other.0 == other.0
    }
    /// Bare: where the name begins in an entry, in bytes.
    pub const fn name_at(self) -> usize {
        if self.has(Lists::PLAIN) {
            64
        } else {
            size_of::<FolderEntry>()
        }
    }
}

/// What a program wants to do with a file or a folder, or may do with a handle: `ACCESS_MASK`.
///
/// Bare: bits, as a program says them.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileRights(u32);
impl FileRights {
    /// `FILE_READ_DATA`.
    pub const READ: FileRights = FileRights(0x1);
    /// `FILE_WRITE_DATA`.
    pub const WRITE: FileRights = FileRights(0x2);
    /// `FILE_APPEND_DATA`.
    pub const APPEND: FileRights = FileRights(0x4);
    /// `FILE_EXECUTE`.
    pub const EXECUTE: FileRights = FileRights(0x20);
    /// `FILE_WRITE_ATTRIBUTES`: to set the marks and the times.
    pub const WRITE_MARKS: FileRights = FileRights(0x100);
    /// `DELETE`.
    pub const DELETE: FileRights = FileRights(0x1_0000);
    /// `SYNCHRONIZE`: to wait for the file, and so for what is done with it.
    pub const WAIT: FileRights = FileRights(0x10_0000);
    /// `SYNCHRONIZE` and `FILE_READ_ATTRIBUTES`, which `CreateFileW` always adds.
    pub const TO_ASK: FileRights = FileRights(0x10_0080);
    /// `FILE_GENERIC_READ`.
    pub const TO_READ: FileRights = FileRights(0x12_0089);
    /// `FILE_GENERIC_READ` and `FILE_GENERIC_EXECUTE`.
    const TO_READ_AND_RUN: FileRights = FileRights(0x12_00a9);
    /// Whoever has one of these can change something: the bytes, the marks, the name, or who may do what.
    pub const TO_CHANGE: FileRights = FileRights(0x0d_0156);
    /// Those of them that nobody gets here: `FILE_DELETE_CHILD`, `WRITE_DAC` and `WRITE_OWNER`.
    pub const TO_SAY_WHO_MAY: FileRights = FileRights(0x0c_0040);
    /// `FILE_ALL_ACCESS`.
    pub const ALL: FileRights = FileRights(0x1f_01ff);
    /// `MAXIMUM_ALLOWED`: whatever this program may.
    pub const AS_MUCH_AS_IT_MAY: FileRights = FileRights(0x0200_0000);
    /// Both.
    #[must_use]
    pub const fn with(self, other: FileRights) -> FileRights {
        FileRights(self.0 | other.0)
    }
    /// What these are for something that nobody can change. [`AS_MUCH_AS_IT_MAY`](Self::AS_MUCH_AS_IT_MAY) stands for the rights that are left then.
    #[must_use]
    pub const fn for_what_stays(self) -> FileRights {
        if self.has(FileRights::AS_MUCH_AS_IT_MAY) {
            let others = self.0 & !FileRights::AS_MUCH_AS_IT_MAY.0;
            FileRights(others | FileRights::TO_READ_AND_RUN.0)
        } else {
            self
        }
    }
    /// Whether at least one of these is among them.
    pub const fn has_one_of(self, these: FileRights) -> bool {
        self.0 & these.0 != 0
    }
    /// Whether all of these are.
    pub const fn has(self, these: FileRights) -> bool {
        self.0 & these.0 == these.0
    }
    /// Whether there is anything among them that no file has.
    pub const fn has_unknown(self) -> bool {
        self.0 & !(FileRights::ALL.0 | FileRights::AS_MUCH_AS_IT_MAY.0) != 0
    }
    /// A program wants nothing at all.
    pub const fn is_nothing(self) -> bool {
        self.0 == 0
    }
    /// The four generic ones stand for others: `FILE_GENERIC_READ`, `FILE_GENERIC_WRITE`, `FILE_GENERIC_EXECUTE` and `FILE_ALL_ACCESS`.
    ///
    /// Bare: as a program has said it.
    pub const fn of(said: u32) -> FileRights {
        let mut its = said & 0x0fff_ffff;
        if said & 0x8000_0000 != 0 {
            its |= 0x12_0089
        }
        if said & 0x4000_0000 != 0 {
            its |= 0x12_0116
        }
        if said & 0x2000_0000 != 0 {
            its |= 0x12_00a0
        }
        if said & 0x1000_0000 != 0 {
            its |= FileRights::ALL.0
        }
        FileRights(its)
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// What others may do with a file while somebody has it open: `ShareAccess`.
///
/// Bare: bits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileShares(u32);
impl FileShares {
    pub const NOTHING: FileShares = FileShares(0);
    /// `FILE_SHARE_READ`.
    pub const READING: FileShares = FileShares(1);
    /// `FILE_SHARE_WRITE`.
    pub const WRITING: FileShares = FileShares(2);
    /// `FILE_SHARE_DELETE`.
    pub const DELETING: FileShares = FileShares(4);
    /// All three.
    pub const ALL: FileShares = FileShares(7);
    /// Both.
    #[must_use]
    pub const fn with(self, other: FileShares) -> FileShares {
        FileShares(self.0 | other.0)
    }
    pub const fn has(self, other: FileShares) -> bool {
        self.0 & other.0 == other.0
    }
    /// `None` if there is another bit.
    ///
    /// Bare: as a program has said it.
    pub const fn of(said: u32) -> Option<FileShares> {
        if said & !FileShares::ALL.0 == 0 {
            Some(FileShares(said))
        } else {
            None
        }
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// What becomes of a name that is there, and of one that isn't: `CreateDisposition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Disposition {
    /// `FILE_SUPERSEDE`: a new file takes its place.
    Supersede = 0,
    /// `FILE_OPEN`
    Open = 1,
    /// `FILE_CREATE`
    Create = 2,
    /// `FILE_OPEN_IF`
    OpenOrCreate = 3,
    /// `FILE_OVERWRITE`
    Overwrite = 4,
    /// `FILE_OVERWRITE_IF`
    OverwriteOrCreate = 5,
}
impl Disposition {
    /// Bare: as a program has said it.
    pub const fn of(said: u32) -> Option<Disposition> {
        Some(match said {
            0 => Disposition::Supersede,
            1 => Disposition::Open,
            2 => Disposition::Create,
            3 => Disposition::OpenOrCreate,
            4 => Disposition::Overwrite,
            5 => Disposition::OverwriteOrCreate,
            _ => return None,
        })
    }
}

/// How a file is opened, whatever it's for: `CreateOptions`.
///
/// Bare: bits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenOptions(u32);
impl OpenOptions {
    /// None of them.
    pub const NONE: OpenOptions = OpenOptions(0);
    /// `FILE_DIRECTORY_FILE`: it has to be a folder.
    pub const A_FOLDER: OpenOptions = OpenOptions(0x1);
    /// `FILE_SYNCHRONOUS_IO_ALERT`.
    pub const WAITS_ALERTED: OpenOptions = OpenOptions(0x10);
    /// `FILE_SYNCHRONOUS_IO_NONALERT`: a read is done when it comes back.
    pub const WAITS: OpenOptions = OpenOptions(0x20);
    /// `FILE_NON_DIRECTORY_FILE`: it may be no folder.
    pub const NO_FOLDER: OpenOptions = OpenOptions(0x40);
    /// `FILE_OPEN_FOR_BACKUP_INTENT`. It changes nothing here: nobody may read more with it.
    pub const FOR_A_BACKUP: OpenOptions = OpenOptions(0x4000);
    /// `FILE_DELETE_ON_CLOSE`.
    pub const GOES_WITH_ITS_HANDLE: OpenOptions = OpenOptions(0x1000);
    /// Those that the page names.
    const KNOWN: OpenOptions = OpenOptions(0x00ff_ffff);
    /// Both.
    #[must_use]
    pub const fn with(self, other: OpenOptions) -> OpenOptions {
        OpenOptions(self.0 | other.0)
    }
    pub const fn has(self, other: OpenOptions) -> bool {
        self.0 & other.0 == other.0
    }
    /// `None` if there is another bit.
    ///
    /// Bare: as a program has said it.
    pub const fn of(said: u32) -> Option<OpenOptions> {
        if said & !OpenOptions::KNOWN.0 == 0 {
            Some(OpenOptions(said))
        } else {
            None
        }
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}

/// The marks of a file: `FILE_ATTRIBUTE_READONLY` and others.
///
/// Bare: bits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMarks(u32);
impl FileMarks {
    /// [`READ_ONLY`].
    pub const READ_ONLY: FileMarks = FileMarks(READ_ONLY);
    /// `FILE_ATTRIBUTE_HIDDEN`.
    pub const HIDDEN: FileMarks = FileMarks(0x2);
    /// `FILE_ATTRIBUTE_SYSTEM`.
    pub const SYSTEM: FileMarks = FileMarks(0x4);
    /// [`FOLDER`].
    pub const FOLDER: FileMarks = FileMarks(FOLDER);
    /// `FILE_ATTRIBUTE_ARCHIVE`: it has changed since somebody took this mark away.
    pub const UNSAVED: FileMarks = FileMarks(0x20);
    /// `FILE_ATTRIBUTE_NORMAL`: none of the others.
    pub const NONE: FileMarks = FileMarks(0x80);
    /// `FILE_ATTRIBUTE_TEMPORARY`: only for a while.
    pub const FOR_A_WHILE: FileMarks = FileMarks(0x100);
    /// Bare: as a program has said it, or as a file has them.
    pub const fn of(said: u32) -> FileMarks {
        FileMarks(said)
    }
    /// Both.
    #[must_use]
    pub const fn with(self, other: FileMarks) -> FileMarks {
        FileMarks(self.0 | other.0)
    }
    /// Those of them that are among the others.
    #[must_use]
    pub const fn only(self, others: FileMarks) -> FileMarks {
        FileMarks(self.0 & others.0)
    }
    pub const fn has(self, other: FileMarks) -> bool {
        self.0 & other.0 == other.0
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
    /// Whether there is one that nobody can give a file. Only the highest bit has been asked for (`open_rules.json`).
    pub const fn has_unknown(self) -> bool {
        self.0 & 0x8000_0000 != 0
    }
}

record! {
    /// How something gets another name: `Flags` of `FILE_RENAME_INFORMATION`.
    ///
    /// Bare: bits, as a program says them.
    pub struct RenameFlags(pub u32);
}
impl RenameFlags {
    /// `FILE_RENAME_REPLACE_IF_EXISTS`.
    pub const REPLACES: RenameFlags = RenameFlags(1);
    /// `FILE_RENAME_POSIX_SEMANTICS`: what is replaced may be open.
    pub const AT_ONCE: RenameFlags = RenameFlags(2);
    /// `FILE_RENAME_IGNORE_READONLY_ATTRIBUTE`.
    pub const EVEN_READ_ONLY: RenameFlags = RenameFlags(0x40);
    /// Those that the page names.
    const KNOWN: RenameFlags = RenameFlags(0x1ff);
}
record! {
    /// How something goes: `Flags` of `FILE_DISPOSITION_INFORMATION_EX`.
    ///
    /// Bare: bits, as a program says them.
    pub struct DeleteFlags(pub u32);
}
impl DeleteFlags {
    /// `FILE_DISPOSITION_DELETE`.
    pub const GOES: DeleteFlags = DeleteFlags(1);
    /// `FILE_DISPOSITION_POSIX_SEMANTICS`: its name goes with this handle, whoever else has it open.
    pub const AT_ONCE: DeleteFlags = DeleteFlags(2);
    /// `FILE_DISPOSITION_ON_CLOSE`.
    pub const ON_CLOSE: DeleteFlags = DeleteFlags(8);
    /// `FILE_DISPOSITION_IGNORE_READONLY_ATTRIBUTE`.
    pub const EVEN_READ_ONLY: DeleteFlags = DeleteFlags(0x10);
    /// Those that Windows takes. `FILE_DISPOSITION_FORCE_IMAGE_SECTION_CHECK` changes nothing here.
    const KNOWN: DeleteFlags = DeleteFlags(0x1f);
}
macro_rules! flags {
    ($($name:ident),*) => {$(
        impl $name {
            /// None of them.
            pub const NOTHING: $name = $name(0);
            /// Both.
            #[must_use]
            pub const fn with(self, other: $name) -> $name {
                $name(self.0 | other.0)
            }
            pub const fn has(self, other: $name) -> bool {
                self.0 & other.0 == other.0
            }
            pub const fn has_unknown(self) -> bool {
                self.0 & !$name::KNOWN.0 != 0
            }
            /// Only the first byte. The older class has no more.
            #[must_use]
            pub const fn first_byte(self) -> $name {
                $name(self.0 & 0xff)
            }
        }
    )*};
}
flags!(RenameFlags, DeleteFlags);

record! {
    /// `FILE_RENAME_INFORMATION`. The name follows at once, at [`NAME_AT`](Self::NAME_AT), and its first two letters are in here.
    pub struct RenameHead {
        pub flags: RenameFlags,
        /// Bare: of no meaning.
        pub unused: u32,
        /// The folder in which the name is, or 0.
        pub root: NtHandle,
        /// Bare: how long the name is, in bytes.
        pub len: u32,
        /// Bare: letters in UTF-16.
        pub begins: u32,
    }
}
impl RenameHead {
    /// Bare: a place in bytes.
    pub const NAME_AT: usize = 20;
}
record! {
    /// `FILE_NOTIFY_INFORMATION`: what has happened to something in a folder. Its name follows at once, in UTF-16 and without a zero.
    pub struct NewsHead {
        /// Bare: how many bytes it is from here to the next one, or 0.
        pub next: u32,
        /// Bare: `FILE_ACTION_ADDED` and so on.
        pub action: u32,
        /// Bare: how long the name is, in bytes.
        pub len: u32,
    }
}
record! {
    /// A time of a file, in units of 100 ns since 1601. 0 and less aren't times, and say what a handle does with one.
    ///
    /// Bare: as a program says it, and as the clock does.
    pub struct FileTime(pub i64);
}
record! {
    /// How long a file is.
    ///
    /// Bare: a count of bytes.
    pub struct FileLen(pub u64);
}
record! {
    /// `FILE_BASIC_INFORMATION`: the times and the marks of a file.
    pub struct BasicInfo {
        pub made: FileTime,
        /// `LastAccessTime`.
        pub read: FileTime,
        pub written: FileTime,
        /// `ChangeTime`: that anything of the file was changed, also its name and its marks.
        pub changed: FileTime,
        /// Bare: [marks](FileMarks).
        pub marks: u32,
        /// Bare: of no meaning.
        pub unused: u32,
    }
}
