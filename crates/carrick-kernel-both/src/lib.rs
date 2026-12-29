//! One kernel for the programs of both, side by side: the names that its file gives, and what it really adds.
//!
//! Nothing in carrick compares the two. If they differ, a launch fails, or the kernel knows more than it says.
#![no_std]
#![forbid(unsafe_code)]

use carrick_arch::Arch;
use carrick_guest_linux::{Linux, LinuxRegs};
use carrick_guest_nt::{NT, Nt, NtRegs};
use carrick_kernel::Kinds;
use carrick_linux_abi::LINUX;
use carrick_mem::{NoMemory, Sys};
use carrick_sync::{At, Top};
use carrick_wire::{MAX_PERSONALITIES, PersonalityName, wrong};

const NOBODY: PersonalityName = PersonalityName::of(b"");
/// What the file says.
pub const NAMES: [PersonalityName; MAX_PERSONALITIES] = [LINUX, NT, NOBODY, NOBODY];

/// What the kernel knows.
pub fn add<S: Sys>(kinds: &mut Kinds<S>, at: &mut At<'_, Top>) -> Result<(), NoMemory>
where
    <S::A as Arch>::Regs:
        LinuxRegs<Extra = <S::A as Arch>::Extra> + NtRegs<Extra = <S::A as Arch>::Extra>,
{
    Linux::add(kinds, at)?;
    if wrong!(NobodyAddsNt) {
        return Ok(());
    }
    let secret = kinds.random(at);
    let nt = Nt::new(at, secret)?;
    kinds.add(at, nt)
}

/// What can go wrong in this crate, and who notices.
#[cfg(carrick_planted)]
pub mod mistakes {
    carrick_wire::mistakes! {
        /// The file says that it knows both, and has only one.
        NobodyAddsNt => ["carrick-nt the_kernel_file_knows_whom_it_names" says "the kernel doesn't know nt"];
    }
}
