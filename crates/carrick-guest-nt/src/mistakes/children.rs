//! What can go wrong in `children`, and who notices.
carrick_wire::mistakes! {
    /// A program says that the description of a new one has more bytes than any may have, and the kernel begins with it.
    ADescriptionHasNoLimit => ["carrick-nt a_new_programs_description_is_looked_at_first" says "a byte too many"];
    /// The kernel copies a list for a new program, and the pages of the copy are nobody's.
    ACopyCountsForNobody => ["carrick-guest-nt children::tests::a_copy_counts_for_its_container" says "the copy of a list counts for its container"];
    /// The caller hears that a new program is there before it has loaded.
    NobodyWaitsForTheLoad => ["carrick-nt a_program_that_cannot_load_never_was" says "its file is too short"];
    /// A program is made of any handle that its maker names.
    AnyHandleIsAProgram => ["carrick-nt a_new_programs_description_is_looked_at_first" says "an event isn't a file"];
    /// An instruction of a new program fails, and the program goes on where its maker would.
    AFailureGoesToTheMakersPlace => ["carrick-nt a_new_program_has_its_own_place_for_failures" says "it goes on where its own list says"];
    /// `bInheritHandles` is 0, and all that are marked go along.
    MarkedHandlesGoUnasked => ["carrick-nt nothing_goes_along_unasked" says "it has a handle that nobody has given it"];
    /// Each program has names of its own, so a mutex of one is never found by another.
    NamesAreForOneProgram => ["carrick-nt a_name_is_known_to_all_programs_of_a_container" says "the other program finds it"];
    /// A program is to begin suspended, and it runs at once.
    ASuspendedProgramRuns => ["carrick-nt a_program_can_come_suspended" says "how often it was suspended"];
}
