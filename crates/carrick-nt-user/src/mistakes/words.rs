//! What can go wrong in `words`, and who notices.
carrick_wire::mistakes! {
    /// An error that a program has in an `HRESULT` has no words.
    AResultHasNoWords => ["carrick-nt-user an_error_has_words_of_ours" says "as an HRESULT"];
    /// A program wants the words for an error in a block, and gets them where the block's address belongs.
    EveryProgramHasRoom => ["carrick-nt-user an_error_has_words_of_ours" says "a block of its own"];
}
