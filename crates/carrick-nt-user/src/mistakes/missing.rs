//! What can go wrong in `missing`, and who notices.
carrick_wire::mistakes! {
    /// A program reads at the address of a function that nobody has, and hears of an ordinary exception.
    OnlyACallTouchesIt => ["carrick-nt-user a_missing_function_is_known_by_its_page" says "a read is no answer either"];
    /// Whatever fails above those pages counts as a missing function.
    EverythingAboveIsMissing => ["carrick-nt-user a_missing_function_is_known_by_its_page" says "there is nothing behind the last one"];
}
