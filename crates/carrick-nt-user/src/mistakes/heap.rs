//! What can go wrong in `heap`, and who notices.
carrick_wire::mistakes! {
    /// The front of a list is the same block as before, and nobody sees that the list behind it is another one.
    NobodyCountsTheChanges => ["carrick-nt-user heap::model::a_block_comes_back_while_another_looks" says "nobody has written over a head"];
    /// Two threads give back the same block, and both put it into the list.
    TwoGiveBackOneBlock => ["carrick-nt-user heap::model::two_give_back_one_block" says "one of them has to hear that it's wrong"];
    /// An address that no block can have is taken for a long one, and our library reads and writes 16 bytes before it.
    ALongBlockBeginsAnywhere => ["carrick-nt-user heap::tests::a_block_says_where_its_head_is" says "in the middle of a long one"];
    /// Whoever takes a block from a list doesn't look whether somebody has it.
    AListIsAlwaysRight => ["carrick-nt-user heap::tests::a_list_with_a_block_of_somebody" says "somebody has it already"];
    /// A block begins in the region, and ends behind it.
    ARegionHasNoEnd => ["carrick-nt-user heap::model::the_last_block_of_the_region" says "there is room for one"];
}
