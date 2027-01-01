//! What can go wrong in `nt`, and who notices.
carrick_wire::mistakes! {
    /// Whoever has a wrong handle writes to the output.
    EveryHandleIsTheOutput => ["carrick-nt a_bad_handle_or_address_is_refused" says "a handle that nobody has"];
    /// Our kernel has ended a program because there was no memory, and its maker hears 0.
    AnyEndCanBeAGoodOne => ["carrick-nt a_program_without_memory_has_not_ended_well" says "the program's code", "carrick-guest-nt nt::tests::only_a_program_says_that_it_ended_well" says "it looks like a good end"];
    /// A process has ended, and its handles are still there.
    AHandleIsKept => ["carrick-nt a_long_write_goes_out_whole" says "not every slot is back"];
    /// The first thread of a program never hears that somebody stops it, because nobody has made it.
    TheFirstThreadIsUnknown => ["carrick-nt the_first_thread_can_be_stopped" says "a call has failed"];
    /// A program has opened `NUL` only for writing, and it can read from it.
    ANulForWritingIsRead => ["carrick-nt nul_takes_everything_and_has_nothing" says "a read, but it's for writing"];
    /// There's no room for a new program, and all its handles are given back at once.
    TheHandlesGoAtOnce => ["carrick-guest-nt objects::tests::a_child_gets_what_is_marked" says "its handles have gone at once"];
    /// A program is said to be over while the ends of its pipes are still open.
    AnEndIsToldBeforeThePipes => ["carrick-nt a_pipe_is_over_with_its_program" says "somebody still has the other end"];
    /// The bytes of a read are counted, and the read isn't.
    AReadIsNoWork => ["carrick-nt starts::a_program_hears_what_it_uses" says "it isn't as on Windows"];
    /// The bytes of a write are counted, and the write isn't.
    AWriteIsNoWork => ["carrick-nt a_program_hears_what_it_has_written" says "one write, and all of its bytes"];
    /// The page is there, and nobody writes the time into it again.
    TheClockStands => ["carrick-nt time_goes_on_while_a_program_computes" says "the time stood still"];
    /// The same for a program.
    AProgramCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
}
