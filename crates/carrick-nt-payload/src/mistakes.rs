//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// Two parts may have the same page.
    PartsMayOverlap => ["carrick-nt-payload tests::parts_come_one_behind_the_other" says "a part begins inside of another"];
    /// What follows the last part is nobody's, and nobody says so.
    LeftOverPasses => ["carrick-nt-payload tests::any_cut_is_no_image" says "with a byte left over"];
    /// A part goes on with a region that has ended before it.
    ARegionHasHoles => ["carrick-nt-payload tests::a_region_goes_on_right_behind" says "a region goes on somewhere else"];
}
