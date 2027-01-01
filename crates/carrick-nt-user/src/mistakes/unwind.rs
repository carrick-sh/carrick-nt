//! What can go wrong in `unwind`, and who notices.
carrick_wire::mistakes! {
    /// A function has its stack pointer somewhere else, and nobody asks the register that knows the way back.
    AFramePointerIsForgotten => ["carrick-nt-user each_code_alone" says "no way up from"];
    /// The program is in the middle of a prologue, and all of it is undone.
    TheWholePrologueHasRun => ["carrick-nt-user a_prologue_that_has_run_halfway" says "no way up after"];
    /// Half of an epilogue has run, and all of the prologue is undone.
    AnEpilogueIsAsTheRest => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "a handler before"];
    /// A function ends with a jump through a word of its library, as a call of an imported function does, and it's taken for its body.
    AJumpThroughAWordIsNoEnd => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "a handler before"];
    /// Unwind data goes on in another entry, and nobody looks there.
    AChainIsCut => ["carrick-nt-user a_chain_is_undone_to_its_first_part" says "no way up through a chain"];
    /// The later part of a function doesn't say that the first one has set the frame pointer, and nobody thinks of it.
    ALaterPartHasNoFrame => ["carrick-nt-user a_later_part_counts_from_the_frame_pointer" says "another frame"];
    /// Unwind data ends with its codes and says so, and somebody still looks for more behind them.
    SomethingAlwaysFollows => ["carrick-nt-user unwind_data_may_end_with_the_image" says "nothing has to follow"];
    /// In an epilogue, a function with a frame pointer has its frame where every other one has it.
    AnEpilogueHasOneFrame => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "another frame before"];
    /// A table's range ends before it begins, and nobody minds.
    ATableMayBeAnything => ["carrick-nt-user a_table_has_a_range_and_a_count" says "without a byte"];
    /// A program has said how far the code goes that it has written, and the list of its functions counts instead.
    ARangeEndsWithItsFunctions => ["carrick-nt-user a_table_has_only_its_range" says "behind the range"];
    /// Whoever goes up from code that a program has written looks only at what is said of the function, and never at its instructions. So nobody knows an epilogue.
    NobodyCopiesTheCode => ["carrick-nt-user each_changed_byte_gets_an_answer" says "another way up from code that it has written"];
    /// Whoever goes up from code that a program has written looks for its instructions in what is said of the function first.
    CodeIsReadFromTheData => ["carrick-nt-user code_may_be_close_to_its_data" says "another way up from code that it has written"];
    /// In code whose unwind data says where the epilogues are, an epilogue is known by its instructions all the same.
    AnEpilogueIsWhatLooksLikeOne => ["carrick-nt-user version_two_says_where_its_epilogues_are" says "nobody has said that"];
    /// In an epilogue of version 2, all pops are still to come.
    EveryPopIsStillToCome => ["carrick-nt-user version_two_says_where_its_epilogues_are" says "1 bytes into the end"];
    /// The place of unwind data has its lowest bit set, and somebody reads it there.
    TheLowestBitIsAPlace => ["carrick-nt-user an_entry_can_be_said_elsewhere" says "the entry that counts"];
    /// What is said of a function is copied up to the longest that it can be, and not up to its end.
    DataIsCopiedPastItsEnd => ["carrick-nt-user nobody_reads_behind_the_data_or_the_code" says "behind the data"];
    /// The instructions are copied past the end of their function.
    CodeIsCopiedPastItsEnd => ["carrick-nt-user nobody_reads_behind_the_data_or_the_code" says "behind the function"];
}
