//! What can go wrong in `going_on`, and who notices.
carrick_wire::mistakes! {
    /// The hidden thread tells an end, and the call says yes to the same one.
    ACallTellsItOnceMore => ["carrick-guest-nt going_on::model::an_end_beside_its_call_is_told_once" says "it's told twice"];
    /// The hidden thread leaves an end to its call, and that never comes back.
    AnEndWaitsForItsCall => ["carrick-guest-nt going_on::model::an_end_needs_nobody_to_come_back" says "the end waits for its call"];
    /// Somebody cancels a read in its call's first try. The call says so, and whoever waits for the packet waits for ever.
    ACancelledCallTellsNobody => ["carrick-guest-nt going_on::model::a_cancel_beside_the_first_try_is_told" says "who cancels waits for a packet"];
    /// A call says no, and a packet comes too.
    ANoBringsAPacket => ["carrick-guest-nt going_on::model::a_no_is_told_by_the_call_alone" says "a packet, and the call says no"];
    /// A call says no, and the place that its packet would have had is never free again.
    ANoKeepsItsPlace => ["carrick-guest-nt going_on::model::a_no_is_told_by_the_call_alone" says "a place stays counted"];
    /// A side brings no packet for a yes in the call, and one comes.
    AYesBringsAPacketAllTheSame => ["carrick-guest-nt going_on::model::a_mode_is_about_a_yes_in_the_call" says "after a yes in the call"];
    /// A side brings no packet for a yes in the call, and none comes for a read that went on.
    NoPacketComesAfterTheCall => ["carrick-guest-nt going_on::model::a_mode_is_about_a_yes_in_the_call" says "after a call that went on"];
    /// A port is closed, and the packet that comes too late counts for ever.
    AClosedPortKeepsAPlace => ["carrick-guest-nt going_on::model::a_port_goes_beside_an_end" says "a place stays counted"];
    /// A program hears that a read is over, and the list still has it.
    AnOperationLeavesAfterItsEvent => ["carrick-guest-nt going_on::model::a_cancel_beside_an_end" says "an operation is left in the list"];
    /// Whoever cancels all goes on for as long as another thread begins new ones.
    ACancelGoesOnToTheNewest => ["carrick-guest-nt going_on::model::a_cancel_of_all_comes_to_its_end" says "a cancel that never comes to its end"];
    /// A program is told by its event that a read is over, and the record still says that it goes on.
    AnEventComesWithoutItsStatus => ["carrick-nt operations::reads_in_line_end_as_on_windows" says "isn't as on Windows"];
    /// A program sees that a read is done, and the count isn't there yet.
    TheStatusComesBeforeTheCount => ["carrick-guest-nt going_on::model::a_status_has_its_count" says "the count comes after its status"];
    /// A program ends, and what it had begun stays in the list.
    AnOperationStaysInItsList => ["carrick-guest-nt going_on::model::a_program_ends_with_reads_that_wait" says "an operation is left in the list"];
    /// A program gives two reads the same record, and nobody finds the first one any more.
    ASecondOneTakesItsRecord => ["carrick-guest-nt going_on::model::two_reads_have_one_record" says "nobody finds one of the two"];
    /// An operation is a record like any other, and nobody counts it.
    AnOperationCountsForNobody => ["carrick-nt operations_that_go_on_have_a_limit" says "one more has begun"];
    /// An operation has ended, and its record still counts.
    AnOperationThatEndedCounts => ["carrick-nt operations_that_go_on_have_a_limit" says "there is room again"];
    /// `CancelIo` is for what this thread has begun, and it cancels all.
    CancelIoIsForAllThreads => ["carrick-nt operations::operations_are_cancelled_as_on_windows" says "it isn't as on Windows"];
    /// An operation takes bytes out of a pipe, and a writer that waits in its call never hears that they have gone.
    AnOperationIsNoNewsForACall => ["carrick-nt an_operation_counts_for_calls_that_wait" says "somebody waits for ever"];
    /// A program ends whose read has just taken bytes out of a pipe, and a writer of another program waits for good, because nobody has told it.
    ALostReadIsForgotten => ["carrick-guest-nt pipes::tests::a_write_outlasts_a_reader_that_dies" says "a write waits for bytes that are read"];
}
