//! What can go wrong in `door`, and who notices.
carrick_wire::mistakes! {
    /// Switching between programs keeps the previous program's GS base instead of restoring this one's.
    SwitchKeepsLastGs => ["carrick-nt each_keeps_its_thread_pointer" says "had ended by itself"];
    /// A call that nobody has written looks as if it had worked.
    UnknownCallsPass => ["carrick-nt an_unknown_call_is_refused_and_counted" says "it looks as if it had worked"];
    /// An exit code is cut to 8 bits, as `wait` on Linux has it.
    ACodeHas8Bits => ["carrick-nt a_program_finds_its_thread_and_how_it_computes" says "the exit code has lost some of its bits"];
    /// All 64 bits of a length count, and a caller may leave anything in the upper half.
    TheUpperHalfCounts => ["carrick-nt a_length_has_32_bits" says "the upper half of a length counts"];
    /// One piece has gone out, and the call says that all of them have.
    OnePieceIsEnough => ["carrick-nt a_long_write_goes_out_whole" says "some of it never came"];
    /// The status block is only checked when writing the result, after bytes have already gone out.
    StatusBlockCheckedLate => ["carrick-nt a_status_block_that_isnt_there_is_refused" says "bytes went out despite a bad status block"];
    /// A zero-length write returns before touching the stream, missing a closed pipe.
    ZeroWriteSkipsClosedPipe => ["carrick-nt a_write_to_a_closed_pipe_is_refused" says "a zero-length write to a closed pipe succeeded"];
    /// The buffer readability look stops after the first page, letting earlier pages go out before faulting.
    BufferProbeStopsAtFirstPage => ["carrick-nt a_partially_mapped_buffer_writes_nothing" says "bytes went out despite a partially mapped buffer"];
    /// A long write has been stopped, and begins again with its first byte.
    AStoppedWriteBeginsAgain => ["carrick-nt a_stopped_write_goes_on_where_it_was" says "a byte came twice"];
    /// `WriteFile` looks again at a page that can't come, because there is no memory. It never ends.
    NoMemoryIsAGuard => ["carrick-guest-nt door::tests::a_buffer_without_memory" says "it looks again, and nothing has changed"];
    /// A thread that goes round because of a guard page doesn't hear that it has been ended.
    ARoundIsDeaf => ["carrick-guest-nt door::tests::a_buffer_without_memory" says "a thread that has been ended goes round"];
    /// `WriteFile` says no to a guard page.
    AGuardStopsAWrite => ["carrick-nt a_write_from_a_guard_page" says "a write from a guard page"];
    /// An answer goes to a guard page, and nobody hears of the guard.
    AnAnswerHitsNoGuard => ["carrick-nt an_answer_uses_a_guard_up" says "VirtualQuery's answer"];
    /// The same for a list of packets, or for what a read brings.
    AnAnswersPagesHaveNoGuard => ["carrick-nt an_answer_uses_a_guard_up" says "a list of packets"];
    /// A read touches each page of its buffer before it knows how many bytes come.
    AReadTouchesItsWholeBuffer => [
        "carrick-guest-nt door::tests::a_buffer_without_memory" says "nothing has come, and it needs memory",
        "carrick-nt more_room_than_memory" says "three bytes need more memory than there is",
    ];
    /// A program ends another one, and is gone itself.
    WhoeverEndsAnotherEndsItself => ["carrick-nt a_program_starts_and_ends_another" says "it hasn't said what it found"];
}
