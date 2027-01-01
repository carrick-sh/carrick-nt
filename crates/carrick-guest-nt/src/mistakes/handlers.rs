//! What can go wrong in `handlers`, and who notices.
carrick_wire::mistakes! {
    /// A handler that wants to be the first one is put behind the others.
    TheLastHandlerIsFirst => ["carrick-nt handlers_are_asked_in_their_order" says "asked in another order"];
    /// Whoever asks who is next after a handler hears of the first one again.
    TheListBeginsAgain => ["carrick-nt a_list_may_change_while_it_is_asked" says "whose turn is next"];
    /// A handler has been taken out, and a full list has no more room than before.
    ARemovedHandlerCounts => ["carrick-nt a_list_has_a_limit" says "the place of one that has gone"];
    /// A handle that belongs to one list takes a handler out of the other.
    AHandleFitsBothLists => ["carrick-nt a_handle_belongs_to_one_list" says "it was in the other list"];
    /// A program can fill the kernel's memory with handlers.
    AListHasNoLimit => ["carrick-nt a_list_has_a_limit" says "more than there is room for"];
    /// A program gives a block back twice on its way out, and ends with another code than its own.
    ABrokenHeapCountsAtTheEnd => ["carrick-nt ends::a_program_breaks_on_its_way_out_as_on_windows" says "how: Faulted, code: 3221226356"];
    /// The same for a vectored handler.
    AHandlerCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many handlers fit"];
}
