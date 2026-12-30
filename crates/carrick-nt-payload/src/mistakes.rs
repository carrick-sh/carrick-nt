//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// A program says that its child has a million parts, and the kernel looks at each.
    AListIsAsLongAsItSays => ["carrick-nt-payload tests::a_list_has_a_limit" says "one part too many"];
    /// Two parts may have the same page.
    PartsMayOverlap => ["carrick-nt-payload tests::parts_come_one_behind_the_other" says "a part begins inside of another"];
    /// A part lies where the kernel shows the time.
    APartLiesOnTheClock => ["carrick-nt-payload tests::nothing_lies_on_the_clock" says "a part lies on the clock"];
    /// What follows the last part is nobody's, and nobody says so.
    LeftOverPasses => ["carrick-nt-payload tests::any_cut_is_no_image" says "with a byte left over"];
    /// Two parts have the same bytes of the launch, and others have none.
    PartsShareTheirBytes => ["carrick-nt-payload tests::the_launchs_bytes_have_one_part_each" says "some have two or none"];
    /// A part goes on with a region that has ended before it.
    ARegionHasHoles => ["carrick-nt-payload tests::a_region_goes_on_right_behind" says "a region goes on somewhere else"];
    /// Some bytes of the file end behind every number.
    AStretchHasNoEnd => ["carrick-nt-payload tests::a_part_that_makes_no_sense_is_refused" says "its bytes end behind every number"];
    /// A list may be longer than what a host may send.
    AListIsAsLongAsItLikes => ["carrick-nt-payload tests::a_list_has_a_limit" says "a byte too many"];
    /// The first thread begins in the kernel's half, or nowhere.
    ItBeginsAnywhere => ["carrick-nt-payload tests::a_second_reader_gives_the_same_answer" says "the rules say something else"];
    /// A number for rights, a region or a place that nobody has given a meaning.
    AnUnknownWordIsKnown => ["carrick-nt-payload tests::a_second_reader_gives_the_same_answer" says "the rules say something else"];
    /// The first part goes on with a region, and none has begun.
    TheFirstPartGoesOn => ["carrick-nt-payload tests::a_second_reader_gives_the_same_answer" says "the rules say something else"];
    /// A part has something in the word that means nothing yet.
    NobodysWordPasses => ["carrick-nt-payload tests::a_second_reader_gives_the_same_answer" says "the rules say something else"];
    /// Each part of a short list has the whole file, and the kernel copies it for each.
    AFilesBytesComeAgain => ["carrick-nt-payload tests::a_file_has_all_bytes_or_not" says "the same bytes twice"];
    /// A list names bytes that its file doesn't have.
    AStretchGoesOnBehindTheFile => ["carrick-nt-payload tests::a_file_has_all_bytes_or_not" says "the last byte isn't there"];
}
