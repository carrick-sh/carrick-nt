//! What can go wrong in `late`, and who notices.
carrick_wire::mistakes! {
    /// Somebody without the lock counts on a library whose function hasn't said yes.
    AnybodyHasAnUnbegunOne => ["carrick-nt-user late::model::a_load_fails" says "somebody has it, and it isn't there"];
    /// After its last free nobody finds a library, not even its own function while that hears of the end.
    NobodyFindsWhatGoes => ["carrick-nt-user late::model::a_library_that_goes_is_still_there" says "it doesn't find itself"];
    /// Another thread asks for a library by its name, and gets one that is just going.
    ANameDoesNotWaitForAnEnd => ["carrick-nt-user late::model::a_library_that_goes_is_still_there" says "another thread finds one that goes"];
    /// Another thread has an address in a library that is going, and waits until that is over.
    AnAddressWaitsForAnEnd => ["carrick-nt-user late::model::a_library_that_goes_is_still_there" says "it has an address, and waits for the end"];
    /// The same for a function.
    AQuestionWaitsForAnEnd => ["carrick-nt-user late::model::a_library_that_goes_is_still_there" says "it wants a function, and waits for the end"];
    /// Somebody frees a library that is going already, and hears that it isn't there.
    OneThatGoesCannotBeFreed => ["carrick-nt-user late::model::who_waits_for_what" says "one more free changes nothing"];
    /// The count of a library that goes comes up again.
    ALibraryComesBackFromNothing => ["carrick-nt-user late::model::one::whoever_has_counted_has_one_that_is_there" says "it was given one that has gone"];
    /// Whoever counts to 0 doesn't have the lock.
    AnybodyTakesTheLastOne => ["carrick-nt-user late::model::two_loads_and_two_frees" says "it's there and nobody wants it"];
    /// A library said no to its beginning, and doesn't hear of its end.
    WhoeverSaidNoHearsNothing => ["carrick-nt-user late::model::a_load_fails" says "it goes and hears nothing"];
    /// The program ends, and a library hears of that again and again.
    AnEndIsHeardTwice => ["carrick-nt-user late::model::a_load_fails" says "it hears twice that it ends"];
    /// A program frees a library that it never loaded, and another one loses what it needs.
    AFreeTakesWhatOthersNeed => ["carrick-nt-user late::model::a_library_is_freed_too_often" says "what it needs has ended"];
    /// A free tells its libraries the other way round.
    TheLatestGoesFirst => ["carrick-nt-user late::model::the_ends_have_the_order_of_windows" says "as Windows does it"];
    /// What others need goes before them.
    TheFirstOneGoesFirst => ["carrick-nt-user late::model::the_program_ends" says "what it needs has ended"];
    /// A thread has ended in the middle of a load, and the next one finds the library as if it could begin.
    NobodyLooksWhatIsLeft => ["carrick-nt-user late::model::a_thread_ends_in_the_middle" says "none is left behind"];
    /// A library's function loads one that needs this very library, and that one begins at once.
    NobodyWaitsForWhatIsBeginning => ["carrick-nt-user late::model::a_function_loads_what_it_belongs_to" says "it goes on without what it needs"];
    /// An inner load has passed over one, and the outermost load forgets that one.
    NobodyBeginsWhatWasPassedOver => ["carrick-nt-user late::model::a_function_loads_another_one" says "it looks as if somebody has left it"];
    /// An inner load begins also what nobody has asked it for.
    AnInnerLoadBeginsAll => ["carrick-nt-user late::model::an_inner_load_and_somebody_says_no" says "the 0. order: as Windows does it"];
    /// One says no, and another one that needs it begins.
    WhoeverNeedsItBegins => ["carrick-nt-user late::model::a_load_fails" says "it goes on without what it needs"];
    /// A load fails, and what a library's own function has loaded goes with it.
    AFailedLoadTakesAllBack => ["carrick-nt-user late::model::an_inner_load_and_somebody_says_no" says "it's there and nobody wants it"];
    /// One that needs a library which was passed over is passed over too.
    ItWaitsForWhoeverWasPassedOver => ["carrick-nt-user late::model::an_inner_load_and_somebody_says_no" says "the 1. order: as Windows does it"];
    /// Two libraries have one name, and whoever asks for it gets the later one.
    TheLaterOneIsFound => ["carrick-nt-user late::model::of_two_with_one_name_the_first_is_found" says "the one that came first"];
    /// The program frees one as it ends, and that counts. So the next load brings it once more.
    AFreeAtTheEndCounts => ["carrick-nt-user late::model::a_function_asks_for_others_at_the_end" says "somebody has it, and it isn't there"];
    /// The program frees one as it ends, and that one doesn't hear of the end any more.
    OneThatIsFreedAtTheEndHearsNothing => ["carrick-nt-user late::model::one_that_is_freed_at_the_end_still_hears_of_it" says "it doesn't hear that the program ends"];
    /// Whoever finds that a library isn't open waits for the turn, and still has the small lock.
    AReaderWaitsForTheTurn => ["carrick-nt-user late::model::a_last_free_meets_a_load" says "it waits for good"];
    /// A library leaves the table, and hears its end only then.
    ALibraryLeavesBeforeItsEnd => ["carrick-nt-user late::model::a_last_free_meets_a_load" says "it hears its end, and isn't there any more"];
    /// A library comes only as the program ends, and hears of the end too.
    WhoComesAtTheEndHearsOfIt => ["carrick-nt-user late::model::a_function_loads_a_new_one_at_the_end" says "it came at the end, and hears of it"];
    /// Whoever asks whether a library is there waits until it has begun.
    ALookWaitsForABeginning => ["carrick-nt-user late::model::who_waits_for_what" says "a look: Beginning"];
    /// Whoever wants the address of a function waits for any library that begins somewhere, also for another one.
    EachQuestionTakesTheLock => ["carrick-nt-user late::model::who_waits_for_what" says "a question: Begun"];
    /// Whoever wants the address of a function gets it before the library has begun.
    AQuestionDoesNotWaitForABeginning => ["carrick-nt-user late::model::a_last_free_meets_a_load" says "it reads before that has begun"];
    /// A library goes while somebody reads in it.
    NobodyWaitsForReaders => ["carrick-nt-user late::model::a_last_free_meets_a_load" says "it reads where nothing is"];
    /// Whoever tells the program's end has the turn, and not the lock. So the first library that asks for another one looks for what somebody has left.
    TheEndHasOnlyTheTurn => ["carrick-nt-user late::model::a_function_asks_for_others_at_the_end" says "it looks as if somebody has left it"];
    /// One that can never begin is taken for one that a thread has left behind, and nobody can free it.
    WhoeverCanNeverBeginIsLeft => ["carrick-nt-user late::model::an_inner_load_and_somebody_says_no" says "it looks as if somebody has left it"];
    /// Two counts lie in one word, and one that is full runs into the next.
    ACountRunsIntoItsNeighbour => ["carrick-nt-user late::model::each_count_has_an_end" says "the others stay as they are"];
    /// A load finds no memory for one thread's data, and the blocks for the threads before that one stay.
    AFailedLoadKeepsItsBlocks => ["carrick-nt-user late::data::model::a_load_with_data_fails" says "a list has something for a free number"];
    /// A block goes back, and the thread's list still says where it was.
    AWordOutlivesItsBlock => ["carrick-nt-user late::data::model::threads_and_libraries_come_and_go" says "a list has something for a free number"];
    /// A thread that begins later has data only for the file from the start.
    ANewThreadHasOnlyTheFirstData => ["carrick-nt-user late::data::model::threads_and_libraries_come_and_go" says "a thread has no data for a library that is there"];
    /// A thread is on its way, and a load doesn't find its list.
    ANewListHangsNowhere => ["carrick-nt-user late::data::model::threads_and_libraries_come_and_go" says "a list hangs nowhere"];
    /// A thread has ended, and its list is still in the chain.
    AListOutlivesItsThread => ["carrick-nt-user late::data::model::threads_and_libraries_come_and_go" says "a list that has gone is still in the chain"];
    /// A thread that ends gives its turn on, and only then puts its list away. Somebody else ends the program meanwhile.
    TheListGoesAfterTheTurn => ["carrick-nt-user late::data::model::the_program_ends_in_the_middle_of_a_hold" says "a thread that ends is gone with the lock"];
    /// The last thread puts its list away, and then the libraries hear that the program ends.
    TheLastOneHasNoData => ["carrick-nt-user late::data::model::the_last_thread_ends_the_program" says "it hears of the end without its data"];
    /// A library's bytes go while its number is still given. A thread that comes just then copies from there.
    TheMemoryGoesBeforeTheNumber => ["carrick-nt-user late::data::model::a_load_with_data_fails" says "it copies from a library that has gone"];
    /// A library whose function a thread has left in the middle is in the list of all libraries.
    WhatIsLeftBehindIsListed => ["carrick-nt-user late::model::a_list_goes_by_who_came_first" says "a thread has left that one"];
}
