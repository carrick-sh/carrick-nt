//! Windows programs for `carrick`, as far as a trial goes: **one small console program of our own**, with our own `ntdll` and
//! `kernel32`. No file of Microsoft's is in here, and none may be.
//!
//! ```no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use carrick::{LaunchSpec, Machine, Stdio, System};
//! use carrick_nt::{Program, Parameters};
//! use std::time::Duration;
//!
//! let system = System::from_kernel_file(std::fs::read("carrick-kernel-both")?);
//! let machine = Machine::new(system, Duration::from_secs(10))?;
//! // Once for all launches: they share its file.
//! let hello = Program::new(&std::fs::read("programs/hello_console.exe")?)?;
//! for command_line in ["hello_console.exe", "hello_console.exe again"] {
//!     let told = Parameters {
//!         command_line: command_line.into(),
//!         ..Parameters::default()
//!     };
//!     let running = machine.run(LaunchSpec {
//!         stdout: Stdio::Captured { most: 4096 },
//!         ..hello.launch(&told)?
//!     })?;
//!     println!("{:?}", running.wait_with_output()?);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! **A program can ask what its machine is called.** Whoever starts it says that, for this program and all that it starts. If nobody does, it's `carrick`. The host's own
//! name never gets there.
//!
//! ```
//! use carrick_nt::{BadName, MachineName, Parameters};
//!
//! let told = Parameters {
//!     name: MachineName::new("build-7")?,
//!     ..Parameters::default()
//! };
//! assert!(MachineName::new("two words").is_err());
//! # let _ = told;
//! # Ok::<(), BadName>(())
//! ```
//!
//! **The file is read here, in the embedder's process, and not in the guest.** That will do for a program that we have built, and not
//! for anybody else's.
#![forbid(unsafe_code)]
#![deny(clippy::todo)]
#![deny(missing_docs)]

mod folder;
mod launch;
mod layout;
mod libraries;
#[cfg(carrick_planted)]
pub mod mistakes;

pub use carrick_guest_nt::NT;
pub use carrick_nt_abi::{BadName, MachineName};
pub use carrick_nt_payload::Room;
pub use carrick_pe_loader::Limit;
pub use carrick_pe_loader::gaps::{IfMissing, MissingFunction};
pub use folder::{BadPath, Folder};
pub use launch::{Laid, launch_of, launch_with};
pub use layout::{BadProgram, Parameters, Program};
#[cfg(test)]
#[path = "../tests/small/mod.rs"]
mod small;
