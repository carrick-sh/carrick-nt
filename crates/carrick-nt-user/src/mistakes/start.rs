//! What can go wrong in `start`, and who notices.
carrick_wire::mistakes! {
    /// A new program hears only of the flags that somebody knows.
    AStrangeFlagIsLost => ["carrick-nt-user a_child_of_libuvs_can_start" says "a flag is lost"];
    /// A command line has 32,767 units, and the kernel gets it.
    ALineIsAsLongAsItIs => ["carrick-nt-user a_line_may_be_so_long_and_no_longer" says "one more"];
    /// A new program's environment has a word without a `=`.
    AWordNeedsNoValue => ["carrick-nt-user an_environment_is_taken_as_it_is_given" says "a=1\\0b\\0\\0"];
    /// A program asks for a child with a console of its own, and it gets one without.
    AFlagIsLeftOut => ["carrick-nt-user what_nobody_has_written_is_refused" says "failed: 0x1"];
    /// Nobody names the standard handles of a new program, no handle goes along, and it's told numbers for which it has nothing.
    NobodyMissesItsHandles => ["carrick-nt-user a_program_is_told_three_handles" says "it is told of handles that it doesn't have"];
    /// No handle goes along, and the new program is told the numbers of its maker's.
    ANumberIsToldForNothing => ["carrick-nt-user a_program_is_told_three_handles" says "nothing goes along"];
    /// A list of attributes gets the handles twice, and only the first ones count.
    AnAttributeTwiceCounts => ["carrick-nt-user a_list_takes_the_handles_once" says "the same once more"];
}
