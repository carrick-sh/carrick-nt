//! What can go wrong in `threads`, and who notices.
carrick_wire::mistakes! {
    /// A new thread begins with some of what its maker had in its registers.
    ANewThreadIsACopy => ["carrick-nt a_thread_begins_with_its_own_registers" says "something of its maker's"];
    /// A thread's memory is there, and then the thread can't come.
    AFailedThreadKeepsItsStack => ["carrick-nt a_thread_without_memory_leaves_nothing" says "its stack is still there"];
    /// A thread gets its handle first, and then its process has ended, and it never comes.
    AHandleForNobody => ["carrick-nt a_maker_is_ended_before_its_thread_comes" says "a handle for a thread that never was"];
    /// A thread tells others that it has ended, and only then its process. Meanwhile somebody else may have been the last one.
    AnEndIsToldTooEarly => ["carrick-nt the_last_thread_says_how_the_process_ends" says "the code of another thread", "carrick-nt a_mutex_is_free_before_its_owner_has_ended" says "its mutex isn't free yet"];
    /// The last thread ends with a code, and its program ends with 0.
    TheLastThreadsCodeIsLost => ["carrick-nt slots::a_threads_own_data_has_the_rules_of_windows" says "expected 5 (oracle), got 0 (carrick)", "carrick-nt the_last_thread_says_how_the_process_ends" says "how: Exited, code: 0"];
    /// The last thread returns, and the program's libraries never hear that it ends.
    NobodyIsTheLast => ["carrick-nt libraries_hear_what_they_hear_on_windows" says "Windows says something else"];
    /// A thread was made suspended, and doesn't count until it begins. Another one ends, and takes itself for the last.
    WhoeverHasNotBegunIsForgotten => ["carrick-nt a_thread_that_has_not_begun_is_not_forgotten" says "the first one wasn't the last"];
    /// A thread has ended, and its stack is still there.
    AStackStays => ["carrick-nt what_a_thread_had_goes_with_it" says "it ran out of memory"];
    /// The program ends, and its file hears of that while all other threads still run.
    TheOthersGoOn => ["carrick-nt a_thread_in_a_wait_ends_with_the_others" says "it's still there"];
    /// Two threads end the program at once. The second one has to go, and still says with which code.
    TheSecondOneEndsItToo => ["carrick-nt the_first_one_to_end_the_program_does_it" says "the second one's code"];
    /// The program ends, and its file makes one more thread.
    AThreadComesAtTheEnd => ["carrick-nt ends::a_program_ends_as_on_windows" says "a new thread is there: true"];
    /// A thread has been ended with its program, and whoever asks for its code hears of an error.
    AnEndedThreadHasNoCode => ["carrick-nt ends::a_program_ends_as_on_windows" says "code 1 3221225473"];
    /// A program with many threads ends, one that hasn't heard of it asks for the code of one that has gone, and gets an error's number.
    WhoAsksTooEarlyHearsAnError => ["carrick-guest-nt waits::tests::who_asks_too_early_never_hears" says "it goes on with a code that nobody has said"];
    /// The program ends, its file ends it once more with another code, and that one counts.
    TheLastCodeCounts => ["carrick-nt ends::a_program_ends_as_on_windows" says "expected 5 (oracle), got 9 (carrick)"];
    /// A thread that ends the program ends itself in the middle of that, and the program's own code is forgotten.
    TheLastOneLeaves => ["carrick-nt whoever_ends_the_program_does_it" says "left: (Exited, 7)"];
    /// A thread of another program has ended with it, and whoever asks for its code hears that it still runs.
    AThreadElsewhereRunsOn => ["carrick-nt a_program_starts_and_ends_another" says "its thread's code"];
    /// The same for a thread.
    AThreadCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handles fit"];
    /// Whoever asks for the times of another thread hears its own.
    TheAskersThreadIsEverybodys => ["carrick-nt a_threads_times_are_its_own" says "it began after its maker"];
    /// A program names a wrong priority and a wrong handle, and hears of the priority.
    ThePriorityIsLookedAtFirst => ["carrick-nt answers::what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
    /// A program says how urgent another thread is, and gets that itself.
    APriorityGoesToTheAsker => ["carrick-nt answers::what_node_asks_next_is_as_on_windows" says "it isn't as on Windows"];
}
