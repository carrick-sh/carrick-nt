//! What can go wrong in `names`, and who notices.
carrick_wire::mistakes! {
    /// A program asks for `readme.txt`, and doesn't find `README.TXT`.
    TheSizeOfALetterCounts => ["carrick-nt-user windows_says_which_names_are_the_same" says "are one name"];
    /// Two letters have the same large one, and are taken for the same.
    AnyLargeLetterWillDo => ["carrick-nt-user windows_says_which_names_are_the_same" says "are two names"];
    /// A Linux program names a file by the byte `0xe4`, which is no text, and a Windows program finds it as `ä`.
    ABadByteIsALetter => ["carrick-nt-user a_bad_byte_is_no_letter" says "begins with a letter"];
    /// A pattern that goes on behind the name's end fits it.
    APatternMayGoOn => ["carrick-nt-user a_pattern_fits_or_not" says "doesn't fit"];
}
