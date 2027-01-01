//! What can go wrong in `beginning`, and who notices.
carrick_wire::mistakes! {
    /// What a program is told says that its texts have no zero behind them.
    ATextHasNoZero => ["carrick-nt-user each_text_is_where_the_block_says" says "its zero doesn't count"];
    /// A program that was given a block for its C library starts another one without, and that one is told where the block lies in its maker's memory.
    ABlockIsHandedOn => ["carrick-nt-user a_block_is_for_one_program" says "its maker's own block"];
}
