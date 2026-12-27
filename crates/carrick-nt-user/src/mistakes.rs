//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// A function has its stack pointer somewhere else, and nobody asks the register that knows the way back.
    AFramePointerIsForgotten => ["carrick-nt-user each_code_alone" says "wrong registers after"];
    /// The program is in the middle of a prologue, and all of it is undone.
    TheWholePrologueHasRun => ["carrick-nt-user a_prologue_that_has_run_halfway" says "wrong registers after"];
    /// Half of an epilogue has run, and all of the prologue is undone.
    AnEpilogueIsAsTheRest => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "wrong registers before"];
    /// Unwind data goes on in another entry, and nobody looks there.
    AChainIsCut => ["carrick-nt-user a_chain_is_undone_to_its_first_part" says "wrong registers after"];
}
