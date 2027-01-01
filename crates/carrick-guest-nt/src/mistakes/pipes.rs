//! What can go wrong in `pipes`, and who notices.
carrick_wire::mistakes! {
    /// Somebody cancels one read, and the next one that comes is cancelled.
    ACancelIsForAnybody => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "a cancel meets another call"];
    /// Two programs have an end of a pipe, each with the same number for its handle. One of them cancels the other's call.
    AHandleIsOfAnyProgram => ["carrick-nt a_pipes_call_is_its_programs" says "another program's call is over"];
    /// Two want to cancel one call, and only the later one hears how it has ended.
    OnlyTheLastCancellerHears => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "nobody will ever tell it"];
    /// What a cancelled write has left in a pipe takes the room of the next one.
    LeftoversCount => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "a write waits that is over on Windows"];
    /// Bytes are read, and a write that waits for that never hears of it.
    AReadTellsNoWrite => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "a write waits that is over on Windows"];
    /// Enough is read, and a write says that all of it is written. Its last bytes aren't in the pipe.
    TheRestIsLeftOut => ["carrick-guest-nt pipes::model::every_order_of_a_few_calls" says "it says that all are written"];
    /// A write is over, and its thread is suspended. Somebody cancels it, and waits for the thread.
    ACancelWaitsForWhatIsOver => ["carrick-nt a_write_that_is_over_isnt_cancelled" says "somebody waits for ever, call 6"];
    /// The same for a read whose bytes are there.
    ACancelWaitsForBytes => ["carrick-nt bytes_that_are_there_are_a_readers" says "somebody waits for ever, call 6"];
    /// A read is cancelled, and its thread sleeps on.
    ACancelTellsNobody => ["carrick-nt a_read_that_waits_is_cancelled" says "somebody waits for ever, call 3"];
    /// A handle is closed, and the read that came by it goes on behind its back.
    ACloseWaitsForNobody => ["carrick-nt pipes::a_close_waits_as_on_windows" says "pipe_rules.exe isn't as on Windows"];
    /// A pipe has room for as many pages as its size, and short writes fill each of them by half.
    APipeHasOnlyItsPages => ["carrick-nt a_write_that_fits_never_waits" says "a write waits that fits into"];
    /// A pipe that may be only so large says nothing of it.
    ALargePipeHasLess => ["carrick-nt a_pipe_has_a_size_or_there_is_none" says "a byte more than 1 MiB"];
    /// Nobody hears what a pipe needs beside its bytes.
    APipeKeepsPagesForNobody => ["carrick-guest-nt pipes::tests::a_pipe_counts_for_its_container" says "it takes more than it says"];
    /// The same for a pipe.
    APipeCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many pipes fit"];
    /// Both directions of a pipe belong to one handle, and nobody can cancel a write there.
    ASideIsOneEnd => ["carrick-nt a_side_that_waits_is_cancelled" says "somebody waits for ever"];
    /// A cancel marks a read, and then there is no memory for the write of the same side. It gives up, and nobody has told the reader.
    AReadIsMarkedBeforeThereIsRoom => ["carrick-guest-nt pipes::tests::a_cancel_without_memory_marks_nothing" says "a read is marked, and nobody tells its thread"];
    /// A cancel has the server's object for as long as it waits, so nobody hears that the last handle has gone.
    ACancelKeepsItsObject => ["carrick-nt a_cancel_that_waits_keeps_no_side" says "the other side doesn't hear that the server has gone"];
    /// A cancel waits until the read of a side has ended, and only then tells the thread that writes there.
    ACancelTellsOnlyTheFirst => ["carrick-guest-nt pipes::tests::a_cancel_tells_both_before_it_waits" says "the thread that writes hears nothing while the other stands still"];
    /// A flush is over as soon as a write would be, and as much is left as the pipe has room for.
    AFlushGoesByTheSize => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush is over too early"];
    /// A flush counts what has been read, and not what is there. Bytes of a program that has ended were read, and its own are still in the pipe.
    AFlushGoesByOurNumbers => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush is over too early"];
    /// The last bytes are read, and a flush that waits for that never hears of it.
    AReadTellsNoFlush => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush waits for nothing"];
    /// The other side reads all just after the flush has counted, and goes. The flush says that bytes are lost.
    ALateReadIsNoNews => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a flush says that bytes are lost, and all are read"];
    /// Somebody cancels what a thread does that is only in line. Another thread's call ends.
    ASignpostIsBelieved => ["carrick-guest-nt pipes::model::every_order_with_a_flush_or_a_signpost" says "a cancel by thread meets another thread's call"];
    /// A thread's read is cancelled, and it sleeps on, because nobody wakes it.
    ACancelByThreadTellsNobody => ["carrick-nt a_thread_is_cancelled_wherever_it_waits" says "somebody waits for ever"];
}
