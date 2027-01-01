//! What can go wrong in `adapters`, and who notices.
carrick_wire::mistakes! {
    /// A program asks for the adapters of a family that there isn't, and hears only that there are none.
    EveryFamilyHasAdapters => ["carrick-nt-user a_wrong_question_about_adapters_is_refused" says "a wrong family"];
    /// A program gives no place for the length of its room, and nobody says so.
    ALengthCanBeNowhere => ["carrick-nt-user a_wrong_question_about_adapters_is_refused" says "no place for the length"];
    /// A program asks a good question, and finds the error of an older call afterwards.
    AGoodQuestionLeavesTheLastError => ["carrick-nt-user only_a_good_question_takes_the_last_error_away" says "the older error is gone"];
}
