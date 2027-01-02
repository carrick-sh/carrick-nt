//! What can go wrong in `changes`, and who notices.
carrick_wire::mistakes! {
    /// The last one who has a name that goes only leaves, and nobody takes the name away.
    TheLastOneLeavesAlone => ["carrick-nt-user open_names::model::an_open_meets_the_last_close" says "nobody takes the name"];
    /// A folder gets another name while somebody has a file in it open, and that file's path is wrong.
    AFolderMovesWithAnOpenFileInIt => ["carrick-nt-user renames::names_change_as_on_windows" says "in line 351, `  MoveFileExW: 5;"];
    /// A file is replaced in the old way, and somebody has it open by that name.
    WhoeverHasTheNameOpenIsNobody => ["carrick-nt-user renames::names_change_as_on_windows" says "in line 252, `  MoveFileExW replaces: 5;"];
    /// Somebody only asks for a file's marks, and it can't be replaced at once.
    WhoeverOnlyLooksHoldsTheName => ["carrick-nt-user renames::names_change_as_on_windows" says "in line 261, `  class 65 posix replaces: 0x0;"];
    /// A folder shall take the name of a read-only file, and the program hears of the mark and not of the kind.
    TheMarkComesBeforeTheKind => ["carrick-nt-user renames::names_change_as_on_windows" says "in line 149, `  class 65 posix replaces: 0xc0000103;"];
    /// A name shall go at once, and stays until the last handle of the file is closed.
    ANameWaitsForEverybody => ["carrick-nt-user deletes::names_go_as_on_windows" says "in line 4, `  then: in the list false,"];
    /// A file goes with its last handle, and some program has it in its memory.
    AFileInMemoryGoesLater => ["carrick-nt-user times::times_marks_and_lengths_change_as_on_windows" says "in line 399, `  a delete with class 13: 3221225761,"];
    /// A write of no bytes changes the times of a file.
    AWriteOfNothingCounts => ["carrick-nt-user times::times_marks_and_lengths_change_as_on_windows" says "in line 28, `write 0 bytes: 0"];
    /// A program says -1 for a time, and its next write changes that.
    AHandleKeepsNoTime => ["carrick-nt-user times::times_marks_and_lengths_change_as_on_windows" says "in line 152, `  it reads 0 and writes 0:"];
    /// Whoever copies a file lets others write to it meanwhile, and so the file can become its own copy.
    ACopyLetsOthersWrite => ["carrick-nt-user copies::a_copy_is_made_and_refused_as_on_windows" says "onto itself 32, and only a new one 80`"];
    /// A handle says that a name goes at once, and then that it goes, and the name doesn't wait for the others.
    AnEarlierWordCounts => [
        "carrick-nt-user copies::a_handles_last_word_counts_as_on_windows" says "in line 5, `  at once, and by class 13 that it stays",
        "carrick-nt-user open_names::model::the_last_word_counts" says "the name goes, and somebody has it open",
    ];
    /// A file is opened so that it goes with its handle, becomes read-only meanwhile, and stays.
    AMarkHoldsAFileThatGoes => ["carrick-nt-user copies::a_handles_last_word_counts_as_on_windows" says "`  it becomes read-only meanwhile: 0, and it's not in the list (2)`"];
    /// A new name has an odd length and a flag that nobody has, and the program hears of the flag.
    AFlagComesBeforeTheLength => ["carrick-nt-user copies::two_mistakes_have_the_order_of_windows" says "`  that flag and an odd length: 0xc0000022, 0xc000000d`"];
    /// A handle that may only read gives its file another name.
    AnyHandleSetsAll => ["carrick-nt-user renames::names_change_as_on_windows" says "in line 585, `the handle may read: 0xc0000022"];
    /// A file is made shorter while some program has the end of it in its memory.
    AFileInMemoryIsCut => ["carrick-nt-user times::times_marks_and_lengths_change_as_on_windows" says "in line 365, `  SetEndOfFile 5000: 1224,"];
    /// A program watches a folder by a handle that may only read its marks.
    AnyHandleWatches => ["carrick-nt-user watch::a_folder_tells_what_windows_tells" says "`  it reads marks: 5`"];
    /// Somebody watches only the names in a folder, and hears of what is below it.
    EverybodyHearsOfAllBelow => ["carrick-nt-user watch::a_folder_tells_what_windows_tells" says "`  a new file in `place`: 0; changed `place``"];
    /// A file is new in a folder, and that folder hasn't changed.
    AFoldersNamesAreNotItsOwnNews => ["carrick-nt-user watch::a_folder_tells_what_windows_tells" says "`  `place` is called `new`: 0; changed `new`, is `new`, was `place``"];
    /// A file goes into a folder that nobody watches, and is only called otherwise.
    AMoveIsAnotherName => ["carrick-nt-user watch::a_folder_tells_what_windows_tells" says "`  `one` goes out: 0; gone `one``"];
    /// Each news begins where the one before it ends, also at an odd place.
    NewsLieCloseTogether => ["carrick-nt-user watch::a_folder_tells_what_windows_tells" says "in line 129, `its end: error 0, 128 bytes, status 0x0`"];
    /// Nobody reads, and news are kept without an end.
    NewsAreKeptWithoutEnd => ["carrick-nt-user watch::a_folder_tells_what_windows_tells" says "in line 212, `  after them: error 0, 0 bytes, status 0x10c`"];
    /// There are more news than the program has room for, and it gets all of them.
    NewsGoPastTheRoom => ["carrick-nt-user watch::a_folder_tells_what_windows_tells" says "in line 219, `  after them: error 0, 0 bytes, status 0x10c`"];
    /// A program's first read has room for 4 GiB, and as much is kept while it doesn't read.
    AsMuchIsKeptAsAProgramSays => ["carrick-nt-user watch::a_first_read_with_more_room_keeps_no_more_than_64_kib" says "after 2049 changes"];
    /// A handle that may only append writes where it is, or where the program says.
    AnAppendGoesWhereItSays => ["carrick-nt-user writes::bytes_go_where_they_go_on_windows" says "in line 2, `  a write: 1 error 777 count 3, it's at 8"];
    /// A handle that may write anywhere writes at the end, because it may append too.
    WhoeverMayAppendAlwaysDoes => ["carrick-nt-user writes::bytes_go_where_they_go_on_windows" says "in line 8, `  somebody else writes at 20: 1 error 777 count 2, it's at 22"];
    /// A program writes no bytes, and that moves the handle or makes the file longer.
    NothingIsWrittenSomewhere => ["carrick-nt-user writes::bytes_go_where_they_go_on_windows" says "in line 15, `  a write of 0 bytes then: 1 error 777 count 0, it's at 50"];
    /// Half of a program's bytes aren't there, and it hears that the write went well.
    SomeBytesAreEnough => ["carrick-nt-user writes::bytes_go_where_they_go_on_windows" says "`a write of 4 from a page that isn't there: 0 error 1784"];
    /// A handle that may only read flushes the file.
    AnybodyFlushes => ["carrick-nt-user writes::bytes_go_where_they_go_on_windows" says "`  a flush: 0 error 5"];
    /// A read is taken back, and its news are kept beside all others, however many those are.
    NewsComeBackWithoutEnd => ["carrick-nt-user open_names::watch::model::news_that_come_back_are_the_first_ones" says "WithoutNews, and there are news"];
}
