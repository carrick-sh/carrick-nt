//! What can go wrong in `order`, and who notices.
carrick_wire::mistakes! {
    /// A program gives a length below 0 that means nothing, and the text is read up to its zero.
    AnyLowNumberMeansUpToTheZero => ["carrick-nt-user a_wrong_number_compares_nothing" says "a length of -2"];
    /// A program wants large and small letters to be the same, and says it with a 2. Windows takes only a 1.
    EveryNumberIsAYes => ["carrick-nt-user a_wrong_number_compares_nothing" says "a yes that is no 1"];
    /// The zero at the end of a text is compared as if it were a letter.
    TheLastZeroIsALetter => ["carrick-nt-user a_text_ends_where_it_says" says "the zero is no letter of it"];
    /// A text with a length ends at the first zero in it, and nobody sees what is behind that.
    AZeroEndsEveryText => ["carrick-nt-user a_text_ends_where_it_says" says "it goes on behind the zero"];
}
