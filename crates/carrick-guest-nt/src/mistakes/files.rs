//! What can go wrong in `files`, and who notices.
carrick_wire::mistakes! {
    /// A name that isn't there has nothing but a backslash behind it, and the program hears that a folder on the way is missing.
    ABackslashIsAnotherName => ["carrick-nt sockets::a_name_of_blanks_is_no_name_as_on_windows" says "it isn't as on Windows"];
    /// A folder that has given its list has a place as a file has, and it's no count of bytes.
    AListMovesAFolder => ["carrick-nt a_file_says_how_its_name_begins" says "the place of `temp`"];
    /// A name doesn't fit into a list, and the program hears that some of it has come. Nothing has.
    AFullListSaysNothing => ["carrick-nt a_plain_list_goes_on_where_it_was_full" says "no room for a name"];
    /// Each name in a folder begins four bytes too late, where a longer kind of entry has it.
    APlainEntryHasOneNumberMore => ["carrick-nt files::a_folder_has_its_names_as_on_windows" says "it isn't as on Windows"];
    /// A name goes while a program lists its folder, and the program hears that the disk is damaged.
    AGoneNameIsDamage => ["carrick-guest-nt files::lists::a_name_that_goes_is_left_out" says "a name has gone while the folder was listed"];
    /// Somebody writes a name otherwise just as another program looks for it, and the file isn't there for that one.
    AGoneNameEndsASearch => ["carrick-guest-nt files::lists::a_search_goes_on_behind_a_name_that_goes" says "the file has been there all the time"];
    /// A program gives each name that it lists another one, and its list goes on for ever.
    AListGetsWhatComesLater => ["carrick-guest-nt files::lists::a_list_ends_while_its_names_change" says "the list comes to no end"];
    /// A program moves the place of a folder behind all that a list can have, and the kernel takes that for a broken list.
    AnyPlaceIsInAList => ["carrick-guest-nt files::lists::nothing_is_behind_a_far_place" says "no folder has so many names"];
    /// Whoever looks for a file goes through a folder without a pause, however many names it has.
    ALongFolderIsOneStep => ["carrick-guest-nt files::tests::a_long_folder_can_be_left" says "it has looked at all names, and nobody wants it"];
    /// The same for a path through many folders, each of them short.
    EachFolderCountsAnew => ["carrick-guest-nt files::tests::many_short_folders_are_a_long_one" says "it has looked at all names, and nobody wants it"];
    /// All of a long file is copied without a pause.
    ALongReadIsOneStep => ["carrick-guest-nt files::tests::a_long_read_can_be_left" says "all bytes have come, and nobody wants them"];
    /// A read looks where it begins, and moves that place only afterwards. Another thread gets the same bytes meanwhile.
    APlaceIsReadAndThenMoved => ["carrick-nt two_threads_read_one_file" says "some bytes came twice, or never"];
    /// How long a file is when somebody opens it, it stays for this handle. What others write behind that never comes.
    AFileStaysAsLongAsItWas => ["carrick-guest-nt files::made::tests::a_read_finds_what_is_there_by_then" says "somebody has written since it was opened"];
    /// A file gets shorter in the middle of a read, and the program hears that all has come.
    AShortReadIsAWholeOne => ["carrick-guest-nt files::made::tests::a_read_finds_what_is_there_by_then" says "somebody has made it shorter meanwhile"];
    /// The last handle of a file is closed, and its locks stay for ever.
    AClosedFileStaysLocked => ["carrick-nt files::parts_of_files_are_locked_as_on_windows" says "all files are closed, and one is still locked"];
    /// A thread is in a call for a lock as another one closes the last handle. The lock comes behind the close, and nobody can take it away.
    ALockComesBehindTheClose => ["carrick-guest-nt files::made::tests::a_lock_never_comes_behind_the_close" says "its handle has gone"];
    /// A program ends that has shared a handle with its parent, and what it has locked stays so.
    ALockOutlivesItsProgram => ["carrick-nt what_a_child_has_locked_goes_with_it" says "its parent writes there"];
    /// A handle that may only append or ask locks a part.
    AnyHandleLocks => ["carrick-nt files::parts_of_files_are_locked_as_on_windows" says "it isn't as on Windows"];
    /// A read finds out only as it copies that the program has no place for the bytes. They're lost for the next one.
    AWrongBufferTakesBytes => ["carrick-nt a_wrong_read_moves_nothing" says "the first two"];
    /// A folder on the way isn't there, and the program hears that the file isn't.
    AnyMissingNameIsTheLast => ["carrick-nt a_path_goes_down_by_its_names" says "a folder on the way isn't there"];
    /// A program says that its path has a million letters, and the kernel reads all of them without a pause.
    APathHasNoEnd => ["carrick-nt a_path_has_a_longest_length" says "a path without an end"];
    /// A program that wants a file gets a folder.
    AFolderOpensAsAFile => ["carrick-nt a_path_goes_down_by_its_names" says "a folder, and nobody wants one"];
    /// The same for an open file.
    AFileCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many files fit"];
    /// A path is written although it doesn't fit.
    APathNeedsNoRoom => ["carrick-nt a_path_has_the_names_that_are_there" says "a letter too little"];
    /// A file's name is taken from the beginning of its folder's list.
    AFileHasTheFirstName => ["carrick-nt a_path_has_the_names_that_are_there" says "the second file"];
    /// A path through many folders is written without a pause.
    ALongWayUpIsOneStep => ["carrick-guest-nt files::tests::a_long_way_up_can_be_left" says "all names are there, and nobody wants them"];
    /// Two open one file and share it with nobody. Each looks first, and has it in another hold.
    TheLookIsNotTheEntry => ["carrick-nt two_who_share_nothing_never_both_have_a_file" says "both have the file, or nobody"];
    /// A handle of an open file is copied, and the file is closed with the first of the two.
    ASecondHandleOfAFileCountsForNobody => ["carrick-nt a_file_is_open_until_its_last_handle_goes" says "its copy is there"];
    /// The last handle goes while a read is under way, and the file counts as open until that has ended.
    TheLastUseClosesAFile => ["carrick-guest-nt files::tests::a_read_keeps_nobody_away" says "a read that is under way keeps the file"];
    /// A file has two names, and whoever comes by the second one finds nobody.
    AnOpenIsKnownByItsName => ["carrick-nt two_names_are_one_file" says "by its other name"];
    /// A program finds the empty folder of the image, and not the one in memory.
    TheImagesFolderIsFound => ["carrick-nt a_full_folder_takes_no_more" says "the first"];
    /// The way up from a file ends in the folder in memory, which has no name there.
    AFolderInMemoryHasNoName => ["carrick-nt names_stay_as_they_were_made" says "path 0"];
    /// Somebody opens a file that is there, and whoever watches its folder hears that it's new.
    AnOpenIsToldAsNew => ["carrick-nt a_read_hears_of_new_names" says "four changes while nobody reads"];
    /// Somebody takes the news of another one up from a folder in the middle, and says the way to their own.
    TheWayBeginsAtTheFile => ["carrick-guest-nt files::news::tests::whoever_takes_news_along_says_their_way" says "by its own way"];
    /// Whoever watches the drive hears a name without the folder in memory.
    AWayLeavesOutTheMemory => ["carrick-nt a_watch_of_all_below_hears_the_way" says "from ``"];
    /// The second one of some news begins where the first one ends, and a program finds it where a number can't be.
    NewsLieWithoutGaps => ["carrick-nt a_read_hears_of_new_names" says "how long all of it is"];
    /// News that nobody has read yet are no records of the container.
    NewsCountForNobody => ["carrick-nt news_that_nobody_reads_have_a_limit" says "nothing is left for the last one"];
    /// A way through many folders with long names is as much as one short name.
    LongNewsAreOneRecord => ["carrick-guest-nt files::news::tests::whoever_takes_news_along_says_their_way" says "51,000 bytes of names"];
    /// A read that waits is none either.
    AReadCountsForNobody => ["carrick-nt a_read_counts_for_its_container" says "one record too few"];
    /// There is no room for a read, and the watch has it all the same. So nobody can ever read there again.
    ARefusedReadStaysInTheWatch => ["carrick-nt a_read_counts_for_its_container" says "once there is room"];
    /// A file in memory has a number that a file of the image has too.
    TwoFilesHaveOneNumber => ["carrick-nt each_file_has_a_number_of_its_own" says "two files have one number"];
    /// The folder of the first container is there for all others.
    AllContainersHaveOneFolder => ["carrick-nt two_containers_have_a_folder_each" says "it finds what somebody else has made"];
    /// A program still holds the folder in memory when its last thread has gone.
    AFolderGoesWithoutAThread => ["carrick-nt nobody_comes_between_a_new_file_and_its_maker" says "no thread is behind it"];
    /// Nobody counts the files in a folder in memory.
    AFolderInMemoryHasNoEnd => ["carrick-nt a_full_folder_takes_no_more" says "one more"];
    /// Nobody counts the bytes in a folder in memory.
    BytesInMemoryHaveNoEnd => ["carrick-nt a_full_disk_takes_what_has_room" says "two of three pages"];
    /// A handle stays where it is, however much it writes.
    AWriteMovesNoHandle => ["carrick-nt what_is_written_is_there" says "all of it"];
    /// A program hears of its end as it gives a page to its write. What came before is in the file, and the handle stays before that. So whoever else has it writes over those bytes.
    WhoeverEndsMovesNoHandle => ["carrick-guest-nt files::made::tests::a_write_that_ends_at_its_own_bytes_leaves_the_place_behind_them" says "two pages were in, and this one is behind them"];
    /// Nobody looks at a program's bytes before a write. Those that are there go in.
    AWriteTakesWhatIsThere => ["carrick-nt half_a_buffer_changes_no_file" says "as before"];
    /// A program opens a file to read it, and empties it with that. It counts as a reader meanwhile, so nobody hears that somebody writes.
    WhoeverEmptiesOnlyReads => ["carrick-nt who_empties_a_file_writes_to_it" says "and shares no writing"];
    /// A program ends before the file is empty that it has opened for that. The file counts as open for good.
    AFileThatStaysFullStaysOpen => ["carrick-guest-nt files::made::tests::a_file_that_isnt_emptied_is_closed" says "nobody has it open any more"];
    /// A write looks where the handle is, writes, and moves the handle after that. Another thread writes to the same place meanwhile.
    APlaceIsReadAndThenWritten => ["carrick-nt files::files_are_written_as_on_windows_by_two_cpus" says "isn't as on Windows"];
    /// A new file has none of the marks that its maker says.
    ANewFileForgetsItsMarks => ["carrick-nt a_new_file_has_the_marks_that_somebody_says" says "read-only"];
    /// A handle has set when the file was last written to, and writes to it. The time is lost.
    AWriteForgetsWhatIsSet => ["carrick-nt times_and_marks_are_as_somebody_says" says "this handle leaves it alone"];
    /// A handle says that a name goes, and whoever wants a new one hears that there is one already.
    ANameThatGoesIsLikeAnyOther => ["carrick-nt files::files_go_as_on_windows" says "isn't as on Windows"];
    /// A handle gives its file another name after the file has gone into another folder. The name is made in the old one, and the file goes back.
    AFileGoesBackToItsOldFolder => ["carrick-nt a_file_is_called_something_else_beside_its_old_name" says "it isn't there any more"];
    /// A file whose only name goes still has one, for whoever asks.
    ANameThatGoesStillCounts => ["carrick-nt files::files_go_as_on_windows" says "isn't as on Windows"];
    /// A new file is there, and its maker has it open only in a hold after that.
    ANewFileIsOpenLater => ["carrick-nt nobody_comes_between_a_new_file_and_its_maker" says "somebody has the file before its maker"];
    /// Whoever asks when a file was last read hears when it was last written to.
    AFileIsReadAsItIsWritten => ["carrick-nt each_time_is_its_own" says "answer 0"];
}
