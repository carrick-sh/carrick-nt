//! What can go wrong in `tables`, and who notices.
carrick_wire::mistakes! {
    /// Whoever asks who has an address hears of the table before it.
    ARangeHasNoEnd => ["carrick-nt a_table_has_its_range" says "behind the first one"];
    /// A second table for the same code is taken.
    TwoTablesHaveOneRange => ["carrick-nt no_two_tables_have_the_same_address" says "over its last byte"];
    /// A program can fill the kernel's memory with tables.
    TablesHaveNoLimit => ["carrick-nt tables_have_a_limit" says "more than there is room for"];
    /// The same for a function table.
    ATableCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many tables fit"];
}
