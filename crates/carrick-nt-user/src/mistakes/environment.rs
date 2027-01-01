//! What can go wrong in `environment`, and who notices.
carrick_wire::mistakes! {
    /// Windows keeps names such as `=C:` itself, and a program can't set one.
    NoNameBeginsWithEquals => ["carrick-nt-user a_name_may_only_begin_with_equals" says "Windows has it"];
    /// A program sets `path`, and the name is written like that from now on.
    ANameIsWrittenAnew => ["carrick-nt-user a_name_keeps_its_first_letters" says "as it was written first"];
    /// A program sets a new word, and it's behind all others.
    ANewWordIsTheLast => ["carrick-nt-user a_new_word_has_its_place" says "a new word in its place"];
    /// A thread that sets a word gives the old list's memory back while another one still reads it, and that one gives it back again.
    TheReadersAreForgotten => ["carrick-nt-user environment::model::a_list_stays_while_somebody_reads_it" says "how often list 1 went"];
    /// Two threads set a word each at the same time, and one of the two is lost.
    TheLastOneWins => ["carrick-nt-user environment::model::two_threads_make_a_list_each" says "a word of one of them is lost"];
    /// A thread says that it's done with a list, and reads it only then.
    AListGoesBeforeItsRead => ["carrick-nt-user a_word_is_set_while_somebody_reads" says "it goes while somebody reads it"];
    /// A list isn't the newest one any more, and its last reader gives nothing back.
    TheLastReaderKeepsIt => ["carrick-nt-user a_word_is_set_while_somebody_reads" says "it stays after its last reader"];
    /// Another thread was faster, and the list that this one has made for nothing stays.
    ASlowListStays => ["carrick-nt-user two_set_a_word_at_the_same_time" says "a list that nobody has seen stays"];
    /// A list's block is as long as the list without its last zero, and that one is written into the next block.
    TheLastZeroHasNoRoom => ["carrick-nt-user a_list_has_room_for_all_of_it" says "the block is too short"];
    /// Nobody knows how many still read a list, and whoever makes the next one believes the count.
    AFullCountIsTrue => ["carrick-nt-user environment::model::a_list_with_too_many_readers_stays" says "nobody knows how many read it"];
    /// Somebody prints a program's words, and a secret is among them.
    AValueIsPrinted => ["carrick-nt-user nobody_prints_a_value" says "secret is in"];
}
