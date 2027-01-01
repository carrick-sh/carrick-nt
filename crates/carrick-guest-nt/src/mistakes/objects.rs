//! What can go wrong in `objects`, and who notices.
carrick_wire::mistakes! {
    /// A handle has been closed, and it's still good.
    AClosedHandleStays => ["carrick-nt a_thread_comes_and_goes" says "a closed handle"];
    /// A program has put a mark into the lowest bits of a handle, and nobody finds what it stands for.
    TheLowestBitsCount => ["carrick-nt the_lowest_bits_of_a_handle_say_nothing" says "a wait with the lowest bit"];
    /// Whoever has opened a program only to look at it can end it.
    EveryHandleEndsAProgram => ["carrick-nt a_program_has_a_handle_of_itself" says "it hasn't said what it found: End { how: Exited, code: 2415919111 }"];
    /// A new program gets every handle, also those that nobody has marked.
    EveryHandleGoesAlong => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "nobody has marked these"];
    /// A handle on the list for a new program goes along also without a mark.
    AListNeedsNoMarks => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "a list with one that isn't marked"];
    /// A list for a new program may name a handle once, and nobody looks at that.
    AListNamesOneTwice => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "a free handle had an object"];
    /// A program puts null into its list for a new one, and that isn't started.
    NullInAListIsAHandle => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "null in a list means nothing"];
    /// A handle that goes along to a new program doesn't count as a step.
    OnlyANullIsAStep => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "a handle is a step"];
    /// A null in a list for a new program doesn't count as a step.
    ANullIsNoStep => ["carrick-guest-nt children::tests::a_null_is_a_step_like_any_other" says "a null in the list is a step like any other"];
    /// A new program can't load, and the two places for its handles stay promised.
    APromiseNeverEnds => ["carrick-guest-nt objects::tests::a_promised_place_is_nobodys" says "the new program hasn't come, and its places are gone"];
    /// A place is promised to a new program, and somebody else gets it.
    APromisedPlaceIsFree => ["carrick-guest-nt objects::tests::a_promised_place_is_nobodys" says "both are promised"];
    /// Whoever starts two programs gives the second one the handles of the first.
    ANewProgramsHandlesAreMarked => ["carrick-nt a_new_programs_handles_arent_marked" says "it has a handle of the first one"];
    /// A port that is marked goes to a new program, and ends with that one's handle.
    AMarkedPortGoesAlong => ["carrick-nt a_port_stays_with_its_program" says "the new program has the port too"];
    /// A new program has a handle of a mutex, and the name goes with its maker's.
    ACopyHasNoName => ["carrick-nt a_name_stays_with_a_copied_handle" says "the new program still has it"];
    /// A handle has no place in its container's count.
    AHandleCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
    /// Whoever has opened a program only to change it asks how urgent it is.
    EveryHandleAsksForAClass => ["carrick-nt answers::keys_days_and_urgency_are_as_on_windows" says "it isn't as on Windows"];
    /// Whoever has opened a program only to look at it changes how urgent it is.
    EveryHandleSetsAClass => ["carrick-nt answers::keys_days_and_urgency_are_as_on_windows" says "it isn't as on Windows"];
    /// Whoever has a handle of a thread only to change it asks how urgent the thread is.
    EveryHandleAsksAThread => ["carrick-nt answers::what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// Whoever has a handle of a thread only to look at it changes how urgent the thread is.
    EveryHandleSetsAThread => ["carrick-nt answers::what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// Whoever may only ask about a program hears where its libraries lie.
    EveryHandleListsLibraries => ["carrick-nt answers::what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// Whoever has any handle of a program can put it into a job, and end it with that.
    AnyHandlePutsAProgramIn => ["carrick-nt who_can_be_put_into_a_job" says "a handle with few rights"];
    /// Whoever has a handle of a thread only to look at it ends its reads.
    EveryHandleCancels => ["carrick-nt what_a_cancel_by_thread_refuses" says "what the calls say"];
    /// A program is killed, and its files count as open for as long as others run.
    AKilledProgramHasItsFilesOpen => ["carrick-nt whoever_goes_leaves_no_file_open" says "one still counts as open"];
}
