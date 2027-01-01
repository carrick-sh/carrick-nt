//! What can go wrong in `sharing`, and who notices.
carrick_wire::mistakes! {
    /// A program runs from a file that somebody has for himself, and is let in: only reading counts.
    ToRunItIsNotToReadIt => ["carrick-nt-user whoever_shares_nothing_is_alone" says "execute: it comes to a reader"];
    /// Somebody asks for a file's marks, and whoever wants the file for himself is refused.
    WhoeverOnlyAsksCounts => ["carrick-nt-user whoever_shares_nothing_is_alone" says "nothing: it was there first"];
    /// A program wants a file for itself that another one reads, and gets it.
    OnlyTheOthersAreAsked => ["carrick-nt-user each_one_lets_the_other_do_what_it_does" says "and then"];
    /// A file is emptied by a handle that only reads, beside somebody who reads it and lets nobody write.
    WhoeverEmptiesAsksNobody => ["carrick-nt-user copies::what_others_have_open_counts_as_on_windows" says "`  and shares no writing: 32; one is 5 bytes"];
}
