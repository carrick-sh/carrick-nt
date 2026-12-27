//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// A function has its stack pointer somewhere else, and nobody asks the register that knows the way back.
    AFramePointerIsForgotten => ["carrick-nt-user each_code_alone" says "no way up from"];
    /// The program is in the middle of a prologue, and all of it is undone.
    TheWholePrologueHasRun => ["carrick-nt-user a_prologue_that_has_run_halfway" says "no way up after"];
    /// Half of an epilogue has run, and all of the prologue is undone.
    AnEpilogueIsAsTheRest => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "a handler before"];
    /// Unwind data goes on in another entry, and nobody looks there.
    AChainIsCut => ["carrick-nt-user a_chain_is_undone_to_its_first_part" says "no way up through a chain"];
    /// The later part of a function doesn't say that the first one has set the frame pointer, and nobody thinks of it.
    ALaterPartHasNoFrame => ["carrick-nt-user a_later_part_counts_from_the_frame_pointer" says "another frame"];
    /// In an epilogue, a function with a frame pointer has its frame where every other one has it.
    AnEpilogueHasOneFrame => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "another frame before"];
}
