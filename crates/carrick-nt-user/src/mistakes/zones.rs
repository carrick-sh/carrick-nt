//! What can go wrong in `zones`, and who notices.
carrick_wire::mistakes! {
    /// Summer begins at 2 on UTC, and not on the clocks there.
    AnEdgeIsOnUtc => ["carrick-nt-user it_is_as_late_elsewhere_as_on_windows" says "an hour ahead, summer from"];
    /// A month with four Sundays has a fifth one.
    EachMonthHasFiveOfEach => ["carrick-nt-user it_is_as_late_elsewhere_as_on_windows" says "an hour ahead, summer from"];
    /// South of the equator it's winter at New Year.
    NobodyHasSummerAtNewYear => ["carrick-nt-user it_is_as_late_elsewhere_as_on_windows" says "ten hours ahead"];
}
