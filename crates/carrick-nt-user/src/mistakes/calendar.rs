//! What can go wrong in `calendar`, and who notices.
carrick_wire::mistakes! {
    /// Every fourth year has a 29th of February.
    ACenturyHasALeapDay => ["carrick-nt-user a_count_of_time_is_a_day" says "after a February without a leap day"];
    /// A machine that has run for a second says that it's a thousand.
    AMillisecondHasTenUnits => ["carrick-nt-user a_machine_has_run_for_milliseconds" says "nearly a millisecond"];
    /// The 30th of February has a count of time.
    AMonthHasAnyDay => ["carrick-nt-user a_day_that_never_was_has_no_count" says "a day that never was, 0"];
    /// 24 o'clock has a count of time.
    AnHourHasAnyMinute => ["carrick-nt-user a_day_that_never_was_has_no_count" says "an hour that never was, 0"];
    /// A year before 1601 has a count of time.
    EveryYearHasACount => ["carrick-nt-user a_day_that_never_was_has_no_count" says "the year 0"];
}
