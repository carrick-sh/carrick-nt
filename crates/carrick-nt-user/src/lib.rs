//! What our own `ntdll` and `kernel32` know that needs no kernel. So all of it can be tested on Linux.
//!
//! Everything here comes from Microsoft's public pages and from what real Windows has answered.
#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::todo)]
#![deny(missing_docs)]

#[cfg(carrick_planted)]
pub mod mistakes;
mod registers;
mod unwind;

pub use registers::{Register, Registers, Vector, VectorRegister};
pub use unwind::{BadUnwind, CodeVa, Frame, Function, Functions, Handles, Image, Rva, StackVa};
