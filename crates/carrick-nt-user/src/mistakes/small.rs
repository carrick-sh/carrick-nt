//! What can go wrong in `small`, and who notices.
carrick_wire::mistakes! {
    /// A thread takes a small lock that somebody has.
    ALockIsNeverTaken => ["carrick-nt-user small::model::one_has_a_lock_alone_or_all_share_it" says "somebody has it alone, and it's shared"];
    /// Threads come and share a small lock all the time, and the one that waits to have it alone never gets it.
    ASharerPassesWhoWaits => ["carrick-nt-user a_lock_says_who_may_share_it" says "one waits to have it alone"];
    /// The count of those who have come to wait is taken for some that share a small lock, so nobody is the last one.
    ACountKeepsALock => ["carrick-nt-user small::model::the_last_one_wakes_all_that_wait" says "deadlock"];
    /// The last one gives a small lock back, and tells nobody.
    ALockIsGivenBackInSilence => ["carrick-nt-user small::model::the_last_one_wakes_all_that_wait" says "deadlock"];
    /// A thread has given back its lock and doesn't sleep yet. The wake comes just then, and the thread sleeps for good.
    AWakeLeavesTheNumber => ["carrick-nt-user small::model::a_wake_before_the_sleep_isnt_lost" says "deadlock"];
    /// Nobody waits for a condition any more, and it isn't 0.
    AConditionStaysUsed => ["carrick-nt-user small::model::the_last_of_a_round_meets_the_first_of_the_next" says "the condition isn't as at the beginning"];
    /// Whoever wakes all wakes the first one only.
    AWakeForAllIsForOne => ["carrick-nt-user small::model::a_wake_for_all_is_for_those_who_share_too" says "deadlock"];
    /// One whose time is over leaves the condition as if nobody waited any more.
    WhoIsLateGoesAsTheLast => ["carrick-nt-user small::model::a_time_that_ends_meets_a_wake" says "deadlock"];
    /// Two threads do the work that is done once.
    TwoDoTheWork => ["carrick-nt-user small::model::work_is_done_once" says "nobody else can end it"];
    /// The work has failed, and the next one hears that it's done.
    FailedWorkIsDone => ["carrick-nt-user small::model::work_is_done_once" says "nobody has done it"];
    /// The work is done, and those who wait for it sleep on.
    WorkEndsInSilence => ["carrick-nt-user small::model::work_is_done_once" says "deadlock"];
    /// A new entry is in the list before it says which one comes next.
    AnEntryIsSeenTooEarly => ["carrick-nt-user small::model::no_entry_is_lost_and_none_comes_twice" says "an entry leads nowhere yet"];
    /// Work says itself that it's done, comes back, and the program goes on.
    WorkMayEndTwice => ["carrick-nt-user work_ends_only_once" says "nobody hears that it ended twice"];
}
