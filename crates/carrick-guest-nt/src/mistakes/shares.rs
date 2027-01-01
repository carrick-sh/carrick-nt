//! What can go wrong in `shares`, and who notices.
carrick_wire::mistakes! {
    /// A timer that found no memory takes a place among those that there may be, for ever. So does one that has gone.
    ATimerCountsForEver => ["carrick-guest-nt timers::tests::a_timer_that_never_was_doesnt_count" says "there is room for so many"];
    /// A thread or a process has gone, or never came, and nobody else gets its number.
    ANumberNeverComesBack => ["carrick-guest-nt shares::tests::a_number_comes_back_if_nobody_gets_it" says "each has a number, and gives it back", "carrick-nt programs_that_have_gone_leave_nothing" says "gone with the programs"];
}
