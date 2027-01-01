//! What can go wrong in `symbols`, and who notices.
carrick_wire::mistakes! {
    /// Somebody has begun twice to ask for names, and ends once. The other one can't ask any more.
    OneEndIsForAll => ["carrick-nt-user each_beginning_has_its_own_end" says "one of two is left"];
    /// A program asks for a name before it has begun, and hears only that nobody knows it.
    NobodyNeedsToBegin => ["carrick-nt-user each_beginning_has_its_own_end" says "before the beginning"];
}
