//! What can go wrong in `waits`, and who notices.
carrick_wire::mistakes! {
    /// A program says how many milliseconds it wants to wait, and somebody takes them for microseconds.
    AMillisecondIsShort => ["carrick-guest-nt waits::tests::a_program_counts_in_milliseconds" says "1 of them"];
    /// A thread has just come, and whoever waits for its end hears of it.
    EveryThreadHasEnded => ["carrick-nt a_thread_that_runs_has_not_ended" says "a look at one that runs"];
    /// A thread has said what it ends with, and somebody hears that while it's still there.
    ACodeComesBeforeTheEnd => ["carrick-guest-nt waits::tests::nobody_hears_a_code_before_the_end" says "it's still there"];
    /// Everybody who waits for an event comes back, though each time that it's set is for one.
    AnEventLetsEveryoneGo => ["carrick-guest-nt waits::events::an_event_lets_one_go" says "how many came"];
    /// A thread names a mutex twice in one wait and gets it, and is still in the queue.
    WhoeverNamesItTwiceWaitsTwice => ["carrick-guest-nt mutexes::tests::a_mutex_may_be_named_twice_in_one_wait" says "I2: somebody waits for what is there"];
    /// A program asks for an event that is reset by itself, and gets one that stays set.
    EveryEventStays => ["carrick-nt an_event_that_is_reset_by_itself" says "a call said something else: 0x11112111"];
    /// A thread waits for several objects, and only the first one can let it go.
    OnlyTheFirstCounts => ["carrick-guest-nt waits::events::a_wait_for_several_takes_one" says "which one it was"];
    /// One handle of several is wrong, and what the others are for has been taken already.
    AWaitBeginsTooEarly => ["carrick-nt a_wait_for_several_looks_first" says "the first one is still set"];
    /// A wait looks at the time first. If that is over, it doesn't look at the object.
    TheClockIsAskedFirst => ["carrick-nt a_thread_comes_and_goes" says "a look at one that has ended"];
    /// The last handle is closed, and the timer's clock still has it.
    ATimerRunsForEver => ["carrick-guest-nt timers::tests::a_timer_ends_with_its_last_handle" says "nobody can hear of it, and it runs"];
    /// A thread is ended just as it gets a mutex, and goes before that is in its list.
    AnEndComesBeforeTheList => ["carrick-guest-nt mutexes::tests::an_owner_may_be_ended_as_it_gets_a_mutex" says "it was given the mutex"];
    /// The same for an event.
    AnEventCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many events fit"];
    /// The same for a semaphore.
    ASemaphoreCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many semaphores fit"];
    /// The same for a timer.
    ATimerCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many timers fit"];
    /// A job closes before its new program has begun, and that one runs for ever.
    WhoeverBeginsHearsNothing => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "nobody has told it"];
}
