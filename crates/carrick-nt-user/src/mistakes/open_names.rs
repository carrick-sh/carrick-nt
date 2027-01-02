//! What can go wrong in `open_names`, and who notices.
carrick_wire::mistakes! {
    /// Somebody looks whether a name is there and free, and enters the table later. Meanwhile the name has gone.
    TheLookIsNotTheEntry => ["carrick-nt-user open_names::model::an_open_meets_the_last_close" says "the name has gone under somebody's hands"];
    /// Two take a name along, and the second one finds it gone. Its open stays in the table for good.
    OnlyWhoTakesTheNameLeaves => [
        "carrick-nt-user open_names::model::two_last_closes_remove_a_name_once" says "somebody has left, and is in the table",
        "carrick-nt-user open_names::model::a_programs_end_meets_a_close" says "somebody has left, and is in the table",
    ];
    /// What a close has seen before it asked the tree decides, and what somebody says in between is lost.
    TheFirstLookDecides => [
        "carrick-nt-user open_names::model::a_mark_counts_at_its_end" says "the last word doesn't count",
        "carrick-nt-user open_names::model::at_once_is_taken_back_in_time" says "it stays, and has gone",
    ];
    /// A new file comes into the table after the tree has made it. Another program opens it before that, though it's shared with nobody.
    ANewFileIsEnteredLate => ["carrick-nt-user open_names::model::two_who_share_nothing_make_one_name" says "an open has no file"];
    /// Somebody may not make a file, and its records stay. The next file that is made has the number of its name.
    ANoLeavesARecord => ["carrick-nt-user open_names::model::a_no_leaves_nothing_under_the_next_number" says "the table and the tree don't agree"];
    /// A folder goes, and a file is made in it.
    NobodyAsksTheFolder => ["carrick-nt-user open_names::model::a_new_file_meets_the_folders_last_close" says "something new is in a folder that goes"];
    /// A folder goes, and a file moves into it.
    AFolderThatGoesTakesANewName => ["carrick-nt-user open_names::model::a_file_moves_into_the_folder_that_goes" says "a file is in a folder that goes"];
    /// A file loses its name to another one, and the table says that it still has it.
    AReplacedNameIsStillThere => ["carrick-nt-user open_names::model::a_replaced_file_meets_an_open" says "don't agree about a name"];
    /// A program's end is told before its files are closed, and whoever has waited for it can't open them.
    TheEndIsToldFirst => ["carrick-nt-user open_names::model::a_file_is_free_once_the_end_is_told" says "the program has ended, and its file isn't free"];
    /// An open gets no handle, and nobody closes it. So the name never goes.
    AnOpenWithoutAHandleStays => ["carrick-nt-user open_names::model::an_open_without_a_handle_is_closed" says "nobody takes the name"];
    /// One of a file's two names goes, and nobody can open the other one.
    ANameIsKnownByItsFile => ["carrick-nt-user open_names::model::one_of_two_names_goes" says "the other name goes too"];
    /// An old open takes its name along, and the tree removes whatever is called so by now. This one is in the model's tree.
    TheTreeRemovesWhatIsCalledSo => ["carrick-nt-user open_names::model::an_old_open_leaves_the_new_name" says "the new name has gone"];
    /// The table is full, and takes one more.
    AFullTableTakesOneMore => ["carrick-nt-user open_names::model::a_full_table_says_no" says "it has no end"];
    /// A program opens a file to read it, and empties it with that. Another one shares the file with nobody who writes, comes before the bytes have gone, and has it emptied under its hands.
    WhoeverEmptiesIsAReader => ["carrick-nt-user open_names::model::nobodys_file_is_emptied_under_its_hands" says "the file was emptied under its hands"];
    /// A program has emptied a file as it opened it, and only reads it now. Nobody can have the file who shares no writing, for as long as it's open.
    WhoeverHasEmptiedStaysAWriter => ["carrick-nt-user open_names::model::nobodys_file_is_emptied_under_its_hands" says "still counts as one that writes"];
    /// A file can't be emptied, and the open goes. It's counted out with what it would have claimed later, so the file has a writer for good.
    ALeaverTakesWhatItWouldHave => ["carrick-nt-user open_names::model::nobodys_file_is_emptied_under_its_hands" says "a file has other opens"];
    /// A look goes through all names that are open to find one of them, and whoever wants the table waits that long.
    ALookWalksAlongTheNames => ["carrick-guest-nt open_names::tests::a_hold_is_short_also_if_the_table_is_full" says "a hold is too long"];
    /// Something is open, its name goes, and it's refused to whoever wants it once more by its handle.
    AnOpenAgainAsksItsName => ["carrick-nt-user open_names::model::an_open_again_holds_a_name_that_goes" says "whoever has it open opens it again"];
    /// A way through folders ends, and the last one of them is still held.
    AWalkStaysWhereItEnds => ["carrick-nt-user open_names::model::a_way_to_nothing_holds_no_folder" says "table.names.0.is_empty()"];
    /// Somebody only goes through a folder, and it counts as one with something open in it.
    AWalkerCountsAsAnOpen => ["carrick-nt-user open_names::model::a_way_to_nothing_holds_no_folder" says "somebody only goes through it"];
    /// On the way up each record goes, and nobody looks who still needs it.
    WhoGoesUpLooksAtNothing => ["carrick-nt-user open_names::model::two_ways_up_take_each_record_once" says "the folder of a name has no record"];
    /// Two open something in one folder. The second one finds that the folder counts already, and comes back while the first one is still on the way up.
    AWayUpEndsWhereSomebodyWas => ["carrick-nt-user open_names::model::whoever_has_opened_holds_the_folder" says "its own file is open"];
    /// Only the folder right above hears that something is open.
    OnlyItsOwnFolderHears => ["carrick-nt-user open_names::model::whoever_has_opened_holds_the_folder" says "its own file is open"];
    /// An open file moves into another folder, and still counts in the old one.
    AMoveStaysInItsOldFolder => ["carrick-nt-user open_names::model::an_open_file_takes_its_count_along" says "a folder is held, and nothing in it is open"];
    /// A file has gone from a folder, and that gets another name before the file's news are up.
    AFolderForgetsWhoLeaves => ["carrick-nt-user open_names::model::news_of_a_file_that_goes_meet_a_folder_that_moves" says "the news are another story"];
    /// A program is ended on the way up, and its news stay where they are.
    AnEndedProgramTellsNobody => ["carrick-nt-user open_names::model::an_ended_program_leaves_no_folder_behind" says "nobody hears what an ended program has done"];
    /// A folder is removed, and news of what was in it are still in its own log.
    ARemovedFolderKeepsItsNews => ["carrick-nt-user open_names::model::a_folder_that_goes_takes_its_news_up" says "and something is in it"];
    /// News leave one log in a hold, and come into the next one in another.
    NewsLieNowhereOnTheirWay => ["carrick-nt-user open_names::model::two_take_news_up_in_order" says "wasn't there"];
    /// Somebody begins to watch, and news that were written before come up later.
    AWatchHearsOfWhatWasBefore => ["carrick-nt-user open_names::model::a_watch_never_hears_half_a_move" says "wasn't there"];
    /// A log begins anew on top of news that nobody has read, and doesn't say so.
    NobodyHearsOfALoss => ["carrick-nt-user open_names::model::a_late_reader_hears_that_news_are_lost" says "nobody has said that news are lost"];
    /// A folder on the way up gets no memory for a log, and nobody hears that something is missing.
    NewsWithoutMemoryVanish => ["carrick-nt-user open_names::model::without_memory_some_news_are_lost_and_that_is_told" says "nobody has said what is missing"];
    /// A folder gets its log after something was lost there, and the log doesn't begin with that.
    ANewLogForgetsALoss => ["carrick-nt-user open_names::model::a_log_that_comes_later_begins_with_the_loss" says "the loss comes first"];
    /// Two bring the same news to somebody who watches, and both count.
    NewsComeTwice => ["carrick-nt-user open_names::watch::model::two_who_bring_news_bring_each_once" says "each comes once, in order"];
    /// A read is taken back, and news that were for it go with it.
    ACancelTakesNewsAlong => ["carrick-nt-user open_names::watch::model::a_read_that_is_taken_back_loses_nothing" says "the next read hears it"];
    /// A folder goes, and whoever waits for its news isn't told.
    AReadOutlivesItsFolder => ["carrick-nt-user open_names::watch::model::a_folder_that_goes_ends_the_read" says "deadlock"];
    /// Whoever brings news has taken the door out of the watch, and is ended before it's open.
    AnEndedProgramOpensNoDoor => ["carrick-nt-user open_names::watch::model::an_ended_program_still_opens_the_door" says "deadlock"];
    /// Somebody begins to watch, and doesn't look for what came between that and being found.
    WhoeverComesDoesntLook => ["carrick-nt-user open_names::model::whoever_begins_to_watch_misses_nothing" says "news lie in the log"];
    /// A read is over at once, and its door goes while the watch is held.
    ADoorGoesInTheHold => ["carrick-nt-user open_names::watch::model::a_folder_that_goes_ends_the_read" says "something goes in the watch's hold"];
    /// Any number of programs may watch a folder.
    AnyNumberWatches => ["carrick-nt-user open_names::model::no_more_watch_than_may" says "one more than may be watches"];
    /// News that went no further than their folder go up with the next ones.
    OldNewsGoUpLater => ["carrick-nt-user open_names::model::old_news_dont_go_up_later" says "only this is new"];
}
