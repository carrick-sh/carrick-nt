//! NT, as a personality of carrick's kernel, as far as a trial goes: **a program can write, hear of its mistakes, and end.**
//!
//! The calls are ours. Programs for Windows call functions of `ntdll`, and only our own `ntdll` makes a call here, with the numbers
//! of [`carrick_nt_abi::NtServiceId`]. What Microsoft's makes, no public page says.
//!
//! [`NtRegs`] says where a CPU keeps a call, and `door` has the calls. `load` gets a program into its space, `threads` says how a thread comes
//! and goes, `waits` has every wait, and `timers` says when a timer comes. `reads` has what a program reads. `port` has packets that threads
//! wait for. `going_on` says who tells a program that a read or a write is over. `memory` has what a program does with its addresses. `clock` is the page in which it reads the
//! time. `exception` says what a program hears when an instruction fails, and
//! `handlers` keeps whom it wants to be asked about that. [`Nt`] is what the kernel knows of all this.
#![no_std]
#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![deny(clippy::todo)]

mod about;
mod budget;
mod children;
mod clock;
mod door;
mod exception;
#[cfg(test)]
mod fake;
mod files;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the calls come in the change behind this one")
)]
mod going_on;
mod handlers;
mod jobs;
mod letters;
mod life;
mod load;
mod memory;
#[cfg(carrick_planted)]
pub mod mistakes;
mod mutexes;
mod nt;
mod objects;
mod opens;
mod pipe_names;
mod pipes;
#[expect(dead_code, reason = "the calls that promise a packet come next")]
mod port;
mod programs;
mod reads;
mod regs;
mod semaphores;
mod shares;
mod stops;
mod tables;
mod threads;
mod timers;
mod turns;
mod waits;
mod watches;

pub use exception::{Exception, Stopped};
pub use nt::{NT, Nt};
pub use regs::{Call, NtRegs};
#[cfg(carrick_planted)]
pub use threads::late;
pub use threads::{Begins, ThreadNr};
pub use timers::MOST_TIMERS;
