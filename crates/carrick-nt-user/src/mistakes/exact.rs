//! What can go wrong in `exact`, and who notices.
carrick_wire::mistakes! {
    /// The CPU says the same for `hlt` as for an address that can't be, and nobody looks at the instruction.
    HltIsABadAddress => ["carrick-nt-user only_hlt_is_privileged" says "left: (3221225477, 2)"];
    /// The same for `int 0x29`, with which a program says that it's broken. Its handlers hear of a bad address, and may go on.
    ABrokenProgramGoesOn => ["carrick-nt-user only_hlt_is_privileged" says "int 0x29"];
    /// A page ends in the middle of an `int`, and the program ends as if it had said that it's broken.
    ACutIntIsIt => ["carrick-nt-user only_hlt_is_privileged" says "an int without its number"];
    /// It also says the same if a division's result is too large.
    EveryDivisionIsByZero => ["carrick-nt-user a_division_says_by_what_it_divides" says "another divisor of div byte ptr"];
}
