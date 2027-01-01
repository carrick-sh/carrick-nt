//! What can go wrong in `stops`, and who notices.
carrick_wire::mistakes! {
    /// Two threads sleep on an address, and the first is suspended. The next wake is for the second one.
    ASuspendedThreadLosesItsPlace => ["carrick-nt threads::a_suspended_sleeper_keeps_its_place" says "address_rules.exe isn't as on Windows"];
    /// A sleeper is asked for its registers and woken before it has run. It takes the wake, and the question is lost.
    AWakeHidesAQuestion => ["carrick-guest-nt watches::tests::a_wake_hides_no_question" says "it never answers", "carrick-guest-nt watches::tests::a_wake_hides_no_stop" says "it never answers"];
    /// A thread comes suspended, and nobody tells it.
    ANewThreadIsntTold => ["carrick-guest-nt stops::tests::a_thread_that_comes_stopped_hears_it" says "it would take its first step"];
    /// A thread has ended, and its object keeps the kernel's one.
    AnEndedThreadIsKept => ["carrick-guest-nt stops::tests::a_stopped_thread_takes_nothing" says "the machine is over, and a program isn't"];
    /// A thread ends while somebody waits for its answer.
    AnEndAnswersNobody => ["carrick-guest-nt stops::tests::an_end_is_an_answer" says "nobody told who had asked"];
    /// A thread can be suspended without a limit.
    NobodyCountsTo127 => ["carrick-guest-nt stops::tests::a_thread_is_stopped_127_times_at_most" says "there is no limit"];
    /// A thread is suspended twice, and one resume lets it go.
    OneResumeIsEnough => ["carrick-guest-nt stops::tests::a_stopped_thread_takes_nothing" says "it goes on, and is stopped once"];
    /// A thread that stands still hears only that it may go on.
    AStoppedThreadIsDeaf => ["carrick-guest-nt stops::tests::a_stopped_thread_answers_and_stays" says "a stopped thread doesn't answer"];
    /// Whoever has asked frees the place for the next question, and not the one who answers.
    TheAskerFreesThePlace => ["carrick-guest-nt stops::tests::a_stopped_asker_keeps_nobody_out" says "a stopped asker keeps the place"];
    /// Whoever hears the alert stops, and doesn't ask how often it's suspended.
    AnAlertIsAStop => ["carrick-guest-nt stops::tests::only_the_count_decides" says "an old alert stops it"];
    /// A thread looks who asks, and then clears its alert. Whoever asks in between is never heard.
    TheLookComesFirst => ["carrick-guest-nt stops::tests::a_question_in_the_middle_of_a_look_is_heard" says "a question is never heard"];
    /// A thread that stands still goes on once it has answered.
    AnAnswerLetsItGo => ["carrick-guest-nt stops::tests::a_stopped_thread_answers_and_stays" says "it isn't stopped any more"];
    /// A thread is asked for its registers, and sleeps on.
    NobodyHearsAQuestion => ["carrick-nt a_stopped_write_goes_on_where_it_was" says "a thread was asked for its registers and sleeps on"];
    /// A thread is let go, and stands still.
    AResumeIsntHeard => ["carrick-nt a_thread_can_come_suspended" says "a thread stands still, and nobody has stopped it"];
}
