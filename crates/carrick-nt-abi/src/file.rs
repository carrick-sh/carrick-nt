//! What our kernel says of files, and how a program asks for one.
//!
//! Citations:
//! - Microsoft Learn: FILE_FULL_DIR_INFORMATION structure (ntifs.h)
//! - Microsoft Learn: File Attribute Constants

/// `FILE_ATTRIBUTE_READONLY`. It says nothing about a folder, so none has it.
pub const READ_ONLY: u32 = 1;
/// `FILE_ATTRIBUTE_DIRECTORY`.
pub const FOLDER: u32 = 0x10;

/// Our own: how a program opens a file.
///
/// Bare: bits.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opens(u32);
impl Opens {
    /// Nobody wants to read it, only to hear of it.
    pub const TO_ASK: Opens = Opens(0);
    /// `FILE_READ_DATA`.
    pub const TO_READ: Opens = Opens(1);
    /// `FILE_FLAG_BACKUP_SEMANTICS`: it can be a folder.
    pub const FOLDERS_TOO: Opens = Opens(2);
    /// `FILE_FLAG_OVERLAPPED`: each read says from where, and the file has no place of its own.
    pub const WITHOUT_A_PLACE: Opens = Opens(4);
    /// `FILE_WRITE_DATA`. Only [`NtServiceId::OpensNothing`](crate::NtServiceId::OpensNothing) knows it: nobody can write to a file yet.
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
    /// When it was changed, in units of 100 ns since 1601.
    pub changed: u64,
    /// [`READ_ONLY`] or [`FOLDER`].
    pub attributes: u32,
    pub links: u32,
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
