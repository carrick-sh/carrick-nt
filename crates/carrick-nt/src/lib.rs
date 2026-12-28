//! Windows programs for `carrick`, as far as a trial goes: **one small console program of our own**, with our own `ntdll` and
//! `kernel32`. No file of Microsoft's is in here, and none may be.
//!
//! ```no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use carrick::{LaunchSpec, Machine, Stdio, System};
//! use carrick_nt::Program;
//! use std::time::Duration;
//!
//! let system = System::from_kernel_file(std::fs::read("carrick-kernel-both")?);
//! let machine = Machine::new(system, Duration::from_secs(10))?;
//! let hello = Program {
//!     command_line: "hello_console.exe".into(),
//!     ..Program::new(std::fs::read("programs/hello_console.exe")?)
//! };
//! let running = machine.run(LaunchSpec {
//!     stdout: Stdio::Captured { most: 4096 },
//!     ..hello.ready()?.launch()
//! })?;
//! println!("{:?}", running.wait_with_output()?);
//! # Ok(())
//! # }
//! ```
//!
//! **The file is read here, in the embedder's process, and not in the guest.** That will do for a program that we have built, and not
//! for anybody else's.
#![forbid(unsafe_code)]
#![deny(clippy::todo)]
#![deny(missing_docs)]

mod launch;
mod layout;
#[cfg(carrick_planted)]
pub mod mistakes;

pub use carrick_guest_nt::NT;
pub use launch::{Laid, Ready};
pub use layout::{BadProgram, Program};
