//! What our `ntdll` and our kernel say to each other about code that a program has written itself.
//!
//! Citations:
//! - Microsoft Learn: RtlAddGrowableFunctionTable function
use crate::GuestVa;
use carrick_wire::{laid_out, record};

record! {
    /// Where the functions of some code are listed: a range of addresses, and a list for them. Each entry of the list counts from the range's beginning.
    pub struct FunctionTable {
        /// The first entry.
        pub list: GuestVa,
        /// Bare: how many entries there are.
        pub count: u32,
        unused: u32,
        /// The first address of the range.
        pub from: GuestVa,
        /// The first one behind it.
        pub to: GuestVa,
    }
}
const _: () = laid_out(size_of::<FunctionTable>() == 32);
impl FunctionTable {
    /// Bare: a count of entries.
    pub fn new(list: GuestVa, count: u32, (from, to): (GuestVa, GuestVa)) -> Self {
        FunctionTable {
            list,
            count,
            unused: 0,
            from,
            to,
        }
    }
}
