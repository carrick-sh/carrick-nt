//! What can go wrong in `own_data`, and who notices.
carrick_wire::mistakes! {
    /// A library hears of the program's end as if somebody had freed it.
    TheProgramsEndLooksLikeAFree => ["carrick-nt-user a_library_hears_whose_end_it_is" says "the program ends"];
    /// Two files have data for each thread, and it lies in the same place.
    TwoFilesShareTheirData => ["carrick-nt-user each_file_has_its_own_part_of_it" says "one lies in the other"];
    /// Whatever ends is told in the same order as its beginning.
    EveryEndGoesForward => ["carrick-nt-user an_end_is_told_the_other_way_round" says "it's told as a beginning"];
    /// As a program ends, its own functions hear of it before its libraries.
    TheProgramIsALibrary => ["carrick-nt-user an_end_is_told_the_other_way_round" says "the program hears in between"];
    /// An exception of a function that hears of the program's end leads out of it, to a frame around `ExitProcess`.
    AnExceptionLeavesTheEnd => ["carrick-nt-user an_exception_at_the_end_stays_there" says "a frame further up could take it"];
    /// A library's entry point has an exception as the program ends, and the program ends as if nothing had been.
    NoExceptionAtTheEndCounts => ["carrick-nt-user an_exception_at_the_end_stays_there" says "whoever started it hears of a good end"];
    /// A file asks for a place that can be divided by 64, for example, and gets any.
    DataLiesAnywhere => ["carrick-nt-user each_file_has_its_own_part_of_it" says "it asked for another place"];
    /// The word that says where the block of a late library's data begins lies in the data of somebody else.
    NoRoomForTheBlocksAddress => ["carrick-nt-user late_data_lies_in_its_block" says "it lies before its block"];
    /// A function fails as its thread ends, and a frame around `ExitThread` takes that. The thread goes on, and nobody else gets a turn.
    ///
    /// This is a mistake in the rule alone. The kept `ntdll.dll` never has it: a mistake is chosen while a test runs, and a library in a program knows nothing of that. The kept file
    /// also is the one that everybody gets, so there is no second one with mistakes. What it does with such an exception, `turns.rs` and `windows/` look at on KVM.
    AnExceptionLeavesAThreadsEnd => ["carrick-nt-user an_exception_at_an_end_stays_there" says "a frame around `ExitThread` could take it"];
    /// A function fails as the program or a thread begins, and that ends the program.
    ABadBeginningEndsTheProgram => ["carrick-nt-user a_list_that_fails_stops_nobody_else" says "the program goes on without it"];
    /// The program ends in the middle of its start, and a library hears of that although it has never begun.
    WhoHasNotBegunHearsOfTheEnd => ["carrick-nt-user who_has_begun_hears_of_the_end" says "it hasn't begun"];
    /// The last thread returns. The functions in the lists have heard of its end, and then they hear of the program's.
    AListHearsOfTheLastThreadTwice => ["carrick-nt-user only_entry_points_hear_that_nobody_is_left" says "a list hears of it too"];
    /// Each program's stack is as long as the linker makes it by itself, whatever the file says.
    EveryStackIsTheSame => ["carrick-nt-user a_program_says_how_long_its_stack_is" says "a stack of 0x0"];
    /// The room for a thread's own data comes off its stack.
    TheStackPaysForTheData => ["carrick-nt-user a_program_says_how_long_its_stack_is" says "the stack pays for the data"];
}
