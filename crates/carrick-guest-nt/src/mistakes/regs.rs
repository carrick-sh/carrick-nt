//! What can go wrong in `regs`, and who notices.
carrick_wire::mistakes! {
    /// The thread pointer stays where it was, so a program finds no block of its thread.
    GsIsForgotten => ["carrick-nt a_program_finds_its_thread_and_how_it_computes" says "GS isn't at the thread's block"];
    /// A program computes with 64 bits of significand, as one of Linux does.
    TheProgramStartsLikeLinux => ["carrick-nt a_program_finds_its_thread_and_how_it_computes" says "the x87 control word"];
    /// `int3` is one byte, the CPU is behind it, and the program hears that the failed instruction is there.
    ABreakpointIsBehindItself => ["carrick-nt a_program_hears_what_has_happened" says "Windows didn't say int3: "];
    /// `CONTEXT` has no room for the upper halves of the vector registers, and nobody puts them back.
    UpperHalvesAreForgotten => ["carrick-nt it_goes_on_with_what_a_handler_chose" says "the upper half"];
    /// `CONTEXT` has two places for `mxcsr`, and a handler has changed the one that counts.
    TheOtherMxcsrCounts => ["carrick-nt it_goes_on_with_what_a_handler_chose" says "the other mxcsr"];
    /// The kernel leaves a part of the stack free above what it tells of an exception, and a program with a short one has none for its handler.
    AnExceptionHasMuchRoom => ["carrick-nt a_handler_needs_little_of_the_stack" says "bytes further down"];
    /// A handler sets flags that no program gets from Windows.
    AHandlerSetsEveryFlag => ["carrick-nt it_goes_on_with_what_a_handler_chose" says "flags that a handler can't change"];
    /// Whoever sets where a thread goes on sets all of its general registers.
    AChangeTakesEverything => ["carrick-nt a_thread_has_the_registers_that_others_choose" says "a register that nobody named"];
    /// Whoever asks for some of a thread's registers gets all of them, over whatever else is in the record.
    EveryPartIsMeant => ["carrick-nt only_what_was_asked_for_comes_back" says "a register that nobody named"];
    /// `CONTEXT` has no room for the upper halves of the vector registers, and they go when somebody sets the others.
    TheUpperHalvesGo => ["carrick-nt a_thread_has_the_registers_that_others_choose" says "the upper halves"];
    /// A thread is at an address that the CPU doesn't have, because somebody has chosen it.
    AThreadIsAtNoAddress => ["carrick-nt a_thread_is_at_an_address_that_can_be" says "the upper bits are like the highest one below them"];
    /// The same for a thread's registers.
    ARecordHasNoGuard => ["carrick-nt an_answer_uses_a_guard_up" says "a thread's registers"];
}
