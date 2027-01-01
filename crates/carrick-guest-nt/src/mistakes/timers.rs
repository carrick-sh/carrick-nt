//! What can go wrong in `timers`, and who notices.
carrick_wire::mistakes! {
    /// A timer is set again, and nobody asks whether it's still in a clock.
    ATimerJoinsTwice => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "a node was enrolled twice"];
    /// A clock calls, and the timer doesn't come again. It forgets its clock, and is still in it.
    TheLastTimeLeavesNoClock => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "a node was enrolled twice"];
    /// It was set on one CPU, and is set again on another, which looks for it in its own clock.
    ATimerAsksThisClock => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "it waits in another clock"];
    /// A clock's call comes late. Meanwhile the timer was set for another time, and the call counts for that.
    AnOldCallCounts => ["carrick-guest-nt timers::model::every_order_of_two_cpus" says "it comes too early"];
    /// A machine that was late goes through every period that has passed.
    EachMissedTimeComes => ["carrick-guest-nt timers::tests::a_late_timer_comes_once" says "each time that it has missed comes"];
    /// A program can make the clock's queue as long as it wants.
    TimersHaveNoLimit => ["carrick-guest-nt timers::tests::as_many_timers_as_there_may_be" says "there is no limit"];
    /// A timer's time has come, and no page of its container hears of that.
    ATimersTimeIsNotNoted => ["carrick-nt a_timer_is_never_ahead_of_the_page" says "the page is behind the timer"];
}
