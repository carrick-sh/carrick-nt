//! What a program says and hears of pipes with a name.
//!
//! Citations:
//! - Microsoft Learn: Named Pipe Security and Access Rights
//! - Microsoft Learn: File Access Rights Constants
//! - Microsoft Learn: CreateNamedPipeW function
use crate::GuestVa;
use carrick_wire::record;

record! {
    /// What a handle of such a pipe is good for: an "Access Mask".
    ///
    /// Bare: bits, as Windows' pages have them.
    pub struct PipeRights(u32);
}
record! {
    /// Ours: what a program says that makes a pipe with a name ([`MakesNamedPipe`](crate::NtServiceId::MakesNamedPipe)).
    ///
    /// Bare: counts of units, pipes, milliseconds and bytes, and each yes or no is 1 or 0.
    pub struct NewNamedPipe {
        /// Without `\\.\pipe\`.
        pub name: GuestVa,
        pub units: u64,
        /// Those of the server's handle. Which way the bytes go is in them too.
        pub rights: PipeRights,
        /// A read or a write may go on after its call.
        pub goes_on: u32,
        /// Nobody else may have the name.
        pub is_first: u32,
        /// How many pipes may have the name, or 0 for as many as there are.
        pub most: u32,
        /// How long somebody waits for the name who doesn't say it. All ones is for ever.
        pub patience: u32,
        /// How many bytes to the server may be left to read as a write ends.
        pub to_server: u32,
        /// The same for those from it.
        pub from_server: u32,
        pub unused: u32,
    }
}
impl PipeRights {
    /// `FILE_GENERIC_READ`.
    pub const TO_READ: PipeRights = PipeRights(0x12_0089);
    /// `FILE_GENERIC_WRITE`.
    pub const TO_WRITE: PipeRights = PipeRights(0x12_0116);
    /// `SYNCHRONIZE` and `FILE_READ_ATTRIBUTES`, which everybody has who has opened something.
    pub const TO_ASK: PipeRights = PipeRights(0x10_0080);
    /// Both.
    #[must_use]
    pub const fn with(self, other: PipeRights) -> PipeRights {
        PipeRights(self.0 | other.0)
    }
    /// `FILE_READ_DATA`.
    pub const fn reads(self) -> bool {
        self.0 & 1 != 0
    }
    /// `FILE_WRITE_DATA`.
    pub const fn writes(self) -> bool {
        self.0 & 2 != 0
    }
    /// Bare: as a program or our `kernel32` has written it.
    pub const fn from_u32(bits: u32) -> PipeRights {
        PipeRights(bits)
    }
    /// Bare: as above.
    pub const fn as_u32(self) -> u32 {
        self.0
    }
}
