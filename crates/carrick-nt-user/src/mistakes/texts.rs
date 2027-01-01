//! What can go wrong in `texts`, and who notices.
carrick_wire::mistakes! {
    /// A letter that can't be written is replaced, and a program that asks hears that none was.
    NoLetterIsReplaced => ["carrick-nt-user a_program_hears_of_a_replaced_letter" says "it was replaced"];
    /// The room ends in the middle of a letter, and its first bytes are there. No program could read them.
    HalfALetterFits => ["carrick-nt-user a_letter_comes_whole_or_not_at_all" says "half a letter has come"];
    /// The room ends in the middle of a pair, and its first half isn't there. On Windows it is, though half a letter in UTF-8 never comes.
    APairComesWhole => ["carrick-nt-user half_of_a_pair_may_come" says "the first half is missing"];
    /// A program only asks how much room it needs, and gets the text all the same, at null.
    AQuestionForRoomWrites => ["carrick-nt-user a_question_for_the_room_writes_nothing" says "it has written"];
    /// A flag that changes nothing makes a damaged letter an error.
    EveryFlagIsStrict => ["carrick-nt-user only_the_strict_flag_counts" says "a damaged text, and the flags 0x1"];
    /// A text is so long that the count doesn't fit into the program's `int`.
    ACountMayBeNegative => ["carrick-nt-user a_count_is_never_negative" says "a count that no program understands"];
    /// A program wants to hear of a damaged text, and doesn't.
    ADamagedTextIsFine => ["carrick-nt-user a_damaged_letter_is_as_long_as_on_windows" says "a damaged text passes"];
    /// The second byte says that this is no letter, and all bytes that could belong to it are gone at once.
    ADamagedLetterGoesOn => ["carrick-nt-user a_damaged_letter_is_as_long_as_on_windows" says "becomes something else"];
}
