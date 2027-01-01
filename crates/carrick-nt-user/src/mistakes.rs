//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// `NUL` is there, so whoever wants a new one hears that it exists.
    NobodyMakesANewNul => ["carrick-nt-user everybody_may_write_to_the_empty_device" says "0x40000000 1 0x80"];
    /// Go's `os.Stat` asks for all that there is to know of `NUL`. It hears that there is no such file, and doesn't open it.
    NobodyFindsNul => ["carrick-nt-user the_empty_device_says_little_by_its_name" says "all of it"];
    /// A program opens `NUL` only to delete it, and its handle can write.
    WhoeverDeletesItWrites => ["carrick-nt-user a_handle_writes_if_it_was_opened_for_that" says "0x10"];
    /// `//./nul` is one more way to say `NUL`, and a program finds nothing there.
    OnlyTheShortNameIsNul => ["carrick-nt-user a_path_has_a_place_or_an_error" says "the empty device"];
    /// A function has its stack pointer somewhere else, and nobody asks the register that knows the way back.
    AFramePointerIsForgotten => ["carrick-nt-user each_code_alone" says "no way up from"];
    /// The program is in the middle of a prologue, and all of it is undone.
    TheWholePrologueHasRun => ["carrick-nt-user a_prologue_that_has_run_halfway" says "no way up after"];
    /// Half of an epilogue has run, and all of the prologue is undone.
    AnEpilogueIsAsTheRest => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "a handler before"];
    /// A function ends with a jump through a word of its library, as a call of an imported function does, and it's taken for its body.
    AJumpThroughAWordIsNoEnd => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "a handler before"];
    /// Unwind data goes on in another entry, and nobody looks there.
    AChainIsCut => ["carrick-nt-user a_chain_is_undone_to_its_first_part" says "no way up through a chain"];
    /// The program goes on, and those who want to hear of that don't.
    ContinueHandlersAreForgotten => ["carrick-conformance-nt everybody_is_asked_in_the_order_of_windows" says "asked in another order"];
    /// A program says that it can't go on after an exception, and it does.
    EveryExceptionIsOver => ["carrick-nt-user a_final_exception_stays_final" says "it went on after a final exception"];
    /// A handler out of the list says "go on" after a final exception. The program does, and isn't told of another exception.
    TheListMayNotGoOn => ["carrick-nt-user a_final_exception_stays_final" says "asked in another order"];
    /// A handler has moved the program to another place, and the frames are looked for at the old one.
    TheWayUpBeginsAtTheFault => ["carrick-nt-user the_way_up_begins_where_the_list_has_left_the_program" says "another frame was asked first"];
    /// The handler of a frame may answer 2, and it's taken for an answer that nobody knows.
    NobodyMaySayNested => ["carrick-nt-user a_frame_says_that_it_is_nested" says "after the answer 2"];
    /// The same for 3.
    NobodyMaySayCollided => ["carrick-nt-user a_frame_says_that_two_searches_met" says "after the answer 3"];
    /// The stack pointer isn't a multiple of 8, and somebody goes up from there all the same.
    AStackMayBeOdd => ["carrick-nt-user a_stack_pointer_that_is_odd_ends_the_search" says "a frame of an odd stack was asked"];
    /// There is no way up, and only those who were asked before have heard of the exception.
    NobodyHearsOfALostWay => ["carrick-nt-user a_frame_that_goes_down_ends_the_search" says "the continue handlers haven't heard"];
    /// A handler says which registers count, and all of them do.
    EveryRegisterCounts => ["carrick-nt-user only_what_a_handler_names_counts" says "rbx doesn't count"];
    /// A frame's caller may lie below it, or be the frame itself.
    AFrameMayGoDown => ["carrick-nt-user a_frame_that_goes_down_ends_the_search" says "a frame that isn't above the last one was asked"];
    /// Nobody counts the steps of a search.
    ASearchHasNoEnd => ["carrick-nt-user a_search_has_an_end" says "the search has no end"];
    /// A handler can say "go on" to a final exception each time. Each new exception is searched as if it were the first one.
    EachExceptionHasItsOwnSteps => ["carrick-nt-user a_search_has_an_end" says "the search has no end"];
    /// The first list has used up nearly all steps, and the frames after it can take as many again.
    TheFramesHaveTheirOwnSteps => ["carrick-nt-user a_search_has_an_end" says "the steps began anew"];
    /// A handler hears of an exception that happened inside itself, and nobody tells it.
    NobodySaysNested => ["carrick-conformance-nt both_passes_go_as_on_windows" says "another one while frame 2 is asked"];
    /// Something went wrong while a frame was left. It hears that it's left once more, but not why.
    NobodySaysCollided => ["carrick-conformance-nt both_passes_go_as_on_windows" says "another one while frame 2 is unwound"];
    /// The frame where the program goes on isn't told that it's the one.
    NobodySaysWhereItLands => ["carrick-nt-user every_frame_on_the_way_is_left" says "nobody says that it's the last"];
    /// It isn't even told that something happens.
    TheLastFrameHearsNothing => ["carrick-nt-user every_frame_on_the_way_is_left" says "not every frame has heard"];
    /// An exception has come out of a part of a handler. When its frame is left again, the handler begins with its first part once more.
    AHandlerBeginsAgain => ["carrick-nt-user a_handler_goes_on_where_it_was" says "it begins again, and was ending: false"];
    /// The handler of the frame above finds how far the one below has come, and leaves out parts of its own.
    TheNextHandlerGoesOnThere => ["carrick-nt-user a_handler_goes_on_where_it_was" says "the next one begins in the middle"];
    /// The same exception looks for somebody who takes it. The frame that it came out of is asked as if nothing had run there yet.
    TheSearchBeginsAHandlerAgain => ["carrick-nt-user a_search_finds_where_a_handler_was" says "it's asked as if it were new"];
    /// And the frame above it is asked as if something had.
    TheSearchGoesOnInTheMiddle => ["carrick-nt-user a_search_finds_where_a_handler_was" says "the next one has done nothing yet"];
    /// An exception has arguments of its own, and the first one is taken for a function that the program calls before it goes on.
    AnyCodeCallsAFunction => ["carrick-nt-user a_record_names_who_is_called_first" says "an ordinary exception"];
    /// A record says that it has no arguments, and whatever lies there is called.
    ARecordWithoutArgumentsHasOne => ["carrick-nt-user a_record_names_who_is_called_first" says "there is no argument"];
    /// A program calls the address 0, and whoever goes up from there thinks that the thread's first function is that.
    ACallOfNothingIsTheEnd => ["carrick-nt-user a_call_of_nothing_isnt_the_end" says "the frames above it"];
    /// A function of the program's will say where it goes on, and until then it looks as if the program were at the unwind's target.
    ItsAlreadyWhereItGoes => ["carrick-nt-user a_record_names_who_is_called_first" says "it stays where it was"];
    /// It comes to a frame that isn't asked in the search, and the next one is asked as if something had run there.
    ItGoesPastAFrame => ["carrick-nt-user a_search_forgets_where_a_handler_was" says "the frame between them has no handler"];
    /// The frame says that it wants to be asked once more, and is asked as if nothing had run there.
    ASecondLookBeginsItAgain => ["carrick-nt-user a_search_forgets_where_a_handler_was" says "it has asked for that itself"];
    /// The program was ending when the exception came out of a handler, and that handler begins with its first part once more.
    AnEndBeginsItAgain => ["carrick-nt-user a_handler_goes_on_where_it_was" says "it begins again, and was ending: true"];
    /// The program goes on in the right place, and what the frames have kept for it on the stack stays there.
    ARegisterIsLostOnTheWay => ["carrick-conformance-nt both_passes_go_as_on_windows" says "it goes on with other registers"];
    /// The same for 3 while a frame is left.
    NobodyMayMeetInTheSecondPass => ["carrick-nt-user a_frame_that_is_left_is_asked_again" says "after the answer 3"];
    /// The second pass can't go on, and the program ends with the first exception's code.
    ALostWayIsNoException => ["carrick-nt-user a_landing_that_isnt_there_is_refused" says "no other exception"];
    /// A filter has looked through the stack with the registers that it was shown, and the frames below hear nothing of the end.
    TheEndBeginsWhereTheFilterWas => ["carrick-nt-user a_filter_may_change_the_registers" says "not every frame has heard"];
    /// It does the same and says "go on" to a final exception. The frames below hear nothing of the one that comes instead.
    AnotherBeginsWhereTheFilterWas => ["carrick-nt-user a_filter_may_go_up_and_say_go_on" says "the frames below haven't heard"];
    /// Nobody takes an exception. The program ends, and no frame can clean up before.
    NobodyHearsOfTheEnd => ["carrick-nt-user every_frame_hears_of_the_end" says "not every frame has heard"];
    /// The program was ending already when a frame raised another exception. Nobody takes that one either, and the frames hear of the end again.
    TheEndIsToldTwice => ["carrick-conformance-nt a_handler_does_more_than_listen_at_the_end" says "RaisesWhenLeft: others were asked"];
    /// A program leaves all of its frames, and they hear only that they are left.
    NobodySaysThatAllAreLeft => ["carrick-nt-user a_program_may_leave_all_of_its_frames" says "nobody says that all are left"];
    /// The frame that should be the last one isn't there, and all others are left.
    TheLandingIsMissed => ["carrick-nt-user a_landing_that_isnt_there_is_refused" says "frames were left for nothing"];
    /// The later part of a function doesn't say that the first one has set the frame pointer, and nobody thinks of it.
    ALaterPartHasNoFrame => ["carrick-nt-user a_later_part_counts_from_the_frame_pointer" says "another frame"];
    /// Unwind data ends with its codes and says so, and somebody still looks for more behind them.
    SomethingAlwaysFollows => ["carrick-nt-user unwind_data_may_end_with_the_image" says "nothing has to follow"];
    /// In an epilogue, a function with a frame pointer has its frame where every other one has it.
    AnEpilogueHasOneFrame => ["carrick-nt-user an_epilogue_that_has_run_halfway" says "another frame before"];
    /// The CPU says the same for `hlt` as for an address that can't be, and nobody looks at the instruction.
    HltIsABadAddress => ["carrick-nt-user only_hlt_is_privileged" says "left: (3221225477, 2)"];
    /// The same for `int 0x29`, with which a program says that it's broken. Its handlers hear of a bad address, and may go on.
    ABrokenProgramGoesOn => ["carrick-nt-user only_hlt_is_privileged" says "int 0x29"];
    /// A page ends in the middle of an `int`, and the program ends as if it had said that it's broken.
    ACutIntIsIt => ["carrick-nt-user only_hlt_is_privileged" says "an int without its number"];
    /// It also says the same if a division's result is too large.
    EveryDivisionIsByZero => ["carrick-nt-user a_division_says_by_what_it_divides" says "another divisor of div byte ptr"];
    /// A slot is given out again, and a thread finds in it what it had there before.
    AnOldValueCounts => ["carrick-nt-user an_old_value_is_gone" says "an old value"];
    /// A slot that nobody has is taken back, and then the next two threads that ask get the same one.
    ASlotIsTakenBackTwice => ["carrick-nt-user a_slot_is_taken_back_once" says "nobody has it"];
    /// A program sets another error mode, and the one bit that has to stay goes with the others.
    EveryErrorBitGoes => ["carrick-nt-user one_bit_of_the_error_mode_stays" says "this bit stays"];
    /// A program takes out a control handler that it never added, and hears that it's done.
    AnyHandlerCanBeTakenOut => ["carrick-nt-user a_control_handler_is_taken_out_once_for_each_time_that_it_was_added" says "it isn't there"];
    /// A library is asked for without `.dll`, and nobody finds it.
    EveryNameIsWhole => ["carrick-nt-user a_library_has_two_names" says "it's called some, too"];
    /// A program asks for a library in one folder, and gets one with the same name from another.
    OnlyTheNameCounts => ["carrick-nt-user a_library_has_two_names" says "it isn't in this folder"];
    /// A program looks up what is only for our own libraries.
    OurOwnFunctionsAreFound => ["carrick-nt-user a_function_has_its_exact_name" says "it's only for ourselves"];
    /// A function lives in another library, and the program jumps to the name of that.
    ATextIsAFunction => ["carrick-nt-user a_function_has_its_exact_name" says "a text is no function"];
    /// A name belongs to a function behind the last one.
    ATableHasNoEnd => ["carrick-nt-user a_function_has_its_exact_name" says "there is no such number"];
    /// A library's first function has the number 5, and whoever asks for 5 gets the sixth.
    NumbersBeginAtNothing => ["carrick-nt-user a_function_has_a_number" says "the number is the library's own"];
    /// `GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT` changes the count.
    EveryLookCounts => ["carrick-nt-user a_look_does_not_count" says "it only looks"];
    /// A program loads a library for C that lies in its own folder, and gets it.
    ALateRuntimeBesideItCounts => ["carrick-nt-user a_library_for_c_is_windows_own" says "only Windows' own folder has it"];
    /// In `a.b.says` the library is `a`.
    TheFirstPointDivides => ["carrick-nt-user the_last_point_divides" says "it stands before the last point"];
    /// A library sends a program on to one that sends it on again.
    OnceIsEnough => ["carrick-nt-user a_program_is_sent_on" says "it's sent on 16 times"];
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
    /// A library hears of the program's end as if somebody had freed it.
    TheProgramsEndLooksLikeAFree => ["carrick-nt-user a_library_hears_whose_end_it_is" says "the program ends"];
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
    /// A text has as many letters as there is room for, and its zero is written behind that.
    TheZeroNeedsNoRoom => ["carrick-nt-user a_text_needs_room_for_its_zero" says "with its zero"];
    /// A path that only begins like the folder is a path into it.
    AFolderEndsAnywhere => ["carrick-nt-user a_path_names_a_file_in_a_folder" says "another folder"];
    /// A program that has set no flags for reports finds 0, as if it had.
    NoFlagsAreFlags => ["carrick-nt-user reports_begin_without_flags" says "nobody has set any"];
    /// A program asks for a file with a name that none can have, and only hears that it isn't there.
    AnyNameIsAName => ["carrick-nt-user a_path_has_a_place_or_an_error" says "no file can be called"];
    /// A program names a space as the folder for a new one, and that one begins in the folder of its maker.
    ASpaceIsAFolder => ["carrick-nt-user a_space_names_no_folder" says "nobody has named one"];
    /// A name of nothing but blanks is the folder that the program is in.
    ABlankIsAName => ["carrick-nt-user a_whole_path_has_no_points" says "blanks are no name"];
    /// `..` doesn't take back the name before it.
    TwoPointsAreSkipped => ["carrick-nt-user a_whole_path_has_no_points" says "the whole path of"];
    /// A program asks for `hello.txt.`, and it's another file than `hello.txt`.
    APointAtTheEndStays => ["carrick-nt-user a_whole_path_has_no_points" says "the whole path of"];
    /// An error that a program has in an `HRESULT` has no words.
    AResultHasNoWords => ["carrick-nt-user an_error_has_words_of_ours" says "as an HRESULT"];
    /// A program wants the words for an error in a block, and gets them where the block's address belongs.
    EveryProgramHasRoom => ["carrick-nt-user an_error_has_words_of_ours" says "a block of its own"];
    /// Two files have data for each thread, and it lies in the same place.
    TwoFilesShareTheirData => ["carrick-nt-user each_file_has_its_own_part_of_it" says "one lies in the other"];
    /// Whatever ends is told in the same order as its beginning.
    EveryEndGoesForward => ["carrick-nt-user an_end_is_told_the_other_way_round" says "it's told as a beginning"];
    /// As a program ends, its own functions hear of it before its libraries.
    TheProgramIsALibrary => ["carrick-nt-user an_end_is_told_the_other_way_round" says "the program hears in between"];
    /// An exception of a function that hears of the program's end leads out of it, to a frame around `ExitProcess`.
    AnExceptionLeavesTheEnd => ["carrick-nt-user an_exception_at_the_end_stays_there" says "a frame further up could take it"];
    /// A library's entry point has an exception as the program ends, and the program ends as if nothing had been.
    NoExceptionAtTheEndCounts => ["carrick-nt-user an_exception_at_the_end_stays_there" says "whoever started it hears of a good end"];
    /// A file asks for a place that can be divided by 64, for example, and gets any.
    DataLiesAnywhere => ["carrick-nt-user each_file_has_its_own_part_of_it" says "it asked for another place"];
    /// The word that says where the block of a late library's data begins lies in the data of somebody else.
    NoRoomForTheBlocksAddress => ["carrick-nt-user late_data_lies_in_its_block" says "it lies before its block"];
    /// The CPU can compute with longer registers, and a program uses them although nobody keeps them for it.
    NobodyKeepsThem => ["carrick-nt-user a_register_counts_if_somebody_keeps_it" says "the kernel doesn't keep it"];
    /// Microsoft's page says that a feature is there on every x86-64 CPU, and a program hears no.
    OnlyOldFeaturesCount => ["carrick-nt-user each_feature_has_its_bit" says "9 is always there"];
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
    /// A letter that can't be written is replaced, and a program that asks hears that none was.
    NoLetterIsReplaced => ["carrick-nt-user a_program_hears_of_a_replaced_letter" says "it was replaced"];
    /// The room ends in the middle of a letter, and its first bytes are there. No program could read them.
    HalfALetterFits => ["carrick-nt-user a_letter_comes_whole_or_not_at_all" says "half a letter has come"];
    /// The room ends in the middle of a pair, and its first half isn't there. On Windows it is, though half a letter in UTF-8 never comes.
    APairComesWhole => ["carrick-nt-user half_of_a_pair_may_come" says "the first half is missing"];
    /// A program only asks how much room it needs, and gets the text all the same, at null.
    AQuestionForRoomWrites => ["carrick-nt-user a_question_for_the_room_writes_nothing" says "it has written"];
    /// A flag that changes nothing makes a damaged letter an error.
    EveryFlagIsStrict => ["carrick-nt-user only_the_strict_flag_counts" says "a damaged text, and the flags 0x1"];
    /// A text is so long that the count doesn't fit into the program's `int`.
    ACountMayBeNegative => ["carrick-nt-user a_count_is_never_negative" says "a count that no program understands"];
    /// A program wants to hear of a damaged text, and doesn't.
    ADamagedTextIsFine => ["carrick-nt-user a_damaged_letter_is_as_long_as_on_windows" says "a damaged text passes"];
    /// The second byte says that this is no letter, and all bytes that could belong to it are gone at once.
    ADamagedLetterGoesOn => ["carrick-nt-user a_damaged_letter_is_as_long_as_on_windows" says "becomes something else"];
    /// A thread wants less of its stack kept free than before, and gets that.
    AGuaranteeShrinks => ["carrick-nt-user a_thread_keeps_what_it_was_promised" says "it was promised more"];
    /// A program asks for `readme.txt`, and doesn't find `README.TXT`.
    TheSizeOfALetterCounts => ["carrick-nt-user windows_says_which_names_are_the_same" says "are one name"];
    /// Two letters have the same large one, and are taken for the same.
    AnyLargeLetterWillDo => ["carrick-nt-user windows_says_which_names_are_the_same" says "are two names"];
    /// A Linux program names a file by the byte `0xe4`, which is no text, and a Windows program finds it as `ä`.
    ABadByteIsALetter => ["carrick-nt-user a_bad_byte_is_no_letter" says "begins with a letter"];
    /// A pattern that goes on behind the name's end fits it.
    APatternMayGoOn => ["carrick-nt-user a_pattern_fits_or_not" says "doesn't fit"];
    /// Whoever wants to write to a file gets a handle, and hears only later that it can't.
    AWriterMayOpen => ["carrick-nt-user what_a_program_wants_of_a_file" says "nobody can write"];
    /// A set of functions is found without the number that belongs to its name.
    ASetNeedsNoNumber => ["carrick-nt-user a_set_has_a_number" says "api-ms-win-core-synch-l1-2- is a set"];
    /// A thread wants to watch 8 bytes, and only the first 4 are.
    HalfOfItIsWatched => ["carrick-nt-user only_some_widths_can_be_watched" says "8 bytes"];
    /// A value of 8 bytes changes in its upper half, and whoever watches it sleeps on.
    OnlyTheFirstPartCounts => ["carrick-nt-user only_its_own_bytes_count" says "8 bytes at 0, and byte 4"];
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
    /// The last one who has a name that goes only leaves, and nobody takes the name away.
    TheLastOneLeavesAlone => ["carrick-nt-user open_names::model::an_open_meets_the_last_close" says "nobody takes the name"];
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
    /// Two sockets are bound to the same address and port.
    TwoHaveOneAddress => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the first is bound to 127.0.0.1"];
    /// Somebody has one address, and so nobody can have the same port for all of them.
    AllAddressesAreEachOfThem => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the first is bound to 127.0.0.1"];
    /// A socket that has an address is bound to another one.
    ASocketMoves => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "one socket is bound a second time"];
    /// A socket without an address connects.
    AConnectNeedsNoAddress => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "a socket without an address connects"];
    /// An accept goes on at a socket that doesn't listen.
    EverySocketAccepts => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "an accept at a socket without an address"];
    /// An accept gets a socket that has a connection, and goes on.
    AnAcceptTakesAnySocket => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "an accept with a connected socket"];
    /// An accepted socket says its address before the program has named the listener.
    AnAcceptKnowsItsAddress => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the accepted one: its own address -1"];
    /// A socket that has come there says who the other one is before the program has asked for that.
    AConnectNeedsNoUpdate => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the one that came: its own address"];
    /// A program wants the longest queue there is, and it has no end.
    AQueueHasNoEnd => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "a queue for 511"];
    /// As many stand in a queue as can, and one more has a connection.
    AFullQueueHasRoom => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "the queue has no end"];
    /// The other side breaks off, and a send says so with the status of a read.
    ABreakIsTheSameForAll => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "0xc000013c"];
    /// A socket goes, and what goes on there says that somebody has cancelled it.
    ACloseIsACancel => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "0xc0000241"];
    /// A thread ends, and its read goes on at a socket without a port.
    AThreadLeavesItsReads => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the socket has a port: false"];
    /// A socket goes while something waits there, and the other side hears only of the end.
    ACloseWaitsForNobody => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "then error 10054"];
    /// A socket goes with bytes that nobody has read, and the other side never learns it.
    UnreadBytesAreNoBreak => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the read: told true, 0 error 10054"];
    /// A listener has gone and its connections haven't, and nobody can have its port.
    AConnectionKeepsThePort => ["carrick-nt-user meets::sockets_meet_as_on_windows" says "a new socket for the same port: true"];
    /// A program ends with an open socket at which nothing waits, and the other side takes that for a close.
    AProgramsEndIsAClose => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "in `nothing of a child waits, and nothing is unread`"];
    /// A read of 0 bytes waits as its socket goes, and ends with the status of one that has room.
    AReadOfNothingIsARead => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "the read of 0 bytes: told true, 0 error 10038 count 777, status 0xc0000241"];
    /// A program wants to share an address that somebody has, and hears the same as one that doesn't.
    AWishHearsTheSame => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "a second one, with `SO_REUSEADDR`: bound 10048"];
    /// A socket is closed, and nobody can have its port.
    AClosedPortStaysTaken => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "its own port, without a wish: bound 10048"];
    /// A connect is cancelled, and the socket has lost its address, so it can't connect again.
    ACancelledConnectTakesTheAddress => ["carrick-nt-user bytes::ends::sockets_end_as_on_windows" says "the same socket once more, and nobody listens: 0 error 10022"];
    /// A program sends to one that has closed, and our rules say that it can go on. The core says that it can't.
    ABrokenEndIsOnlyTheEnd => ["carrick-nt how_a_connection_ends" says "nothing can be sent, and nobody says why"];
    /// The other side breaks off, and what it had sent can still be read.
    ABreakLeavesTheBytes => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "5 bytes come, and nobody reads"];
    /// The other side has closed, and every send there goes well.
    NobodyMissesABrokenEnd => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the next send: 0 error 10053"];
    /// A side has shut its sending, and sends.
    WhoHasShutCanSend => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the one that shut it sends"];
    /// A side has shut its receiving, and the other one never learns that nobody reads.
    BytesForNobodyStay => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the other side reads: 0 error 10054"];
    /// The other side shuts its sending, and a read that waits goes on waiting.
    AnEndWakesNobody => ["carrick-nt-user bytes::a_connection_goes_as_on_windows" says "the read: told true, 1 error 0 count 0"];
    /// A program knows only version 1.1 of sockets, and is told to use 2.2.
    AnyVersionIsTheHighest => ["carrick-nt-user a_program_gets_a_version_that_it_knows" says "version 1.1"];
    /// A program that knows only version 1.1 hears that it may open no socket.
    AnOldProgramHasNoSockets => ["carrick-nt-user a_program_gets_a_version_that_it_knows" says "may open none"];
    /// A name with a backslash too many is as good as any other.
    ABackslashIsALetter => ["carrick-nt-user a_name_says_where_it_is_known" says "a backslash too many"];
    /// A name for all sessions is taken for one of the program's own.
    ANameIsOnlyLocal => ["carrick-nt-user a_name_says_where_it_is_known" says "for all sessions"];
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
    /// What a program is told says that its texts have no zero behind them.
    ATextHasNoZero => ["carrick-nt-user each_text_is_where_the_block_says" says "its zero doesn't count"];
    /// A program that was given a block for its C library starts another one without, and that one is told where the block lies in its maker's memory.
    ABlockIsHandedOn => ["carrick-nt-user a_block_is_for_one_program" says "its maker's own block"];
    /// A new program hears only of the flags that somebody knows.
    AStrangeFlagIsLost => ["carrick-nt-user a_child_of_libuvs_can_start" says "a flag is lost"];
    /// A command line has 32,767 units, and the kernel gets it.
    ALineIsAsLongAsItIs => ["carrick-nt-user a_line_may_be_so_long_and_no_longer" says "one more"];
    /// A new program's environment has a word without a `=`.
    AWordNeedsNoValue => ["carrick-nt-user an_environment_is_taken_as_it_is_given" says "a=1\\0b\\0\\0"];
    /// A program asks for a child with a console of its own, and it gets one without.
    AFlagIsLeftOut => ["carrick-nt-user what_nobody_has_written_is_refused" says "failed: 0x1"];
    /// Nobody names the standard handles of a new program, no handle goes along, and it's told numbers for which it has nothing.
    NobodyMissesItsHandles => ["carrick-nt-user a_program_is_told_three_handles" says "it is told of handles that it doesn't have"];
    /// No handle goes along, and the new program is told the numbers of its maker's.
    ANumberIsToldForNothing => ["carrick-nt-user a_program_is_told_three_handles" says "nothing goes along"];
    /// A list of attributes gets the handles twice, and only the first ones count.
    AnAttributeTwiceCounts => ["carrick-nt-user a_list_takes_the_handles_once" says "the same once more"];
    /// The frame from which a function is called before the program goes on has xmm5 to xmm14 where xmm6 to xmm15 belong.
    ALandingKeepsTheWrongVectors => ["carrick-conformance-nt a_landing_can_be_found_from_the_function_that_is_called_first" says "nobody comes to the landing"];
    /// A function fails as its thread ends, and a frame around `ExitThread` takes that. The thread goes on, and nobody else gets a turn.
    ///
    /// This is a mistake in the rule alone. The kept `ntdll.dll` never has it: a mistake is chosen while a test runs, and a library in a program knows nothing of that. The kept file
    /// also is the one that everybody gets, so there is no second one with mistakes. What it does with such an exception, `turns.rs` and `windows.rs` look at on KVM.
    AnExceptionLeavesAThreadsEnd => ["carrick-nt-user an_exception_at_an_end_stays_there" says "a frame around `ExitThread` could take it"];
    /// A function fails as the program or a thread begins, and that ends the program.
    ABadBeginningEndsTheProgram => ["carrick-nt-user a_list_that_fails_stops_nobody_else" says "the program goes on without it"];
    /// The program ends in the middle of its start, and a library hears of that although it has never begun.
    WhoHasNotBegunHearsOfTheEnd => ["carrick-nt-user who_has_begun_hears_of_the_end" says "it hasn't begun"];
    /// The last thread returns. The functions in the lists have heard of its end, and then they hear of the program's.
    AListHearsOfTheLastThreadTwice => ["carrick-nt-user only_entry_points_hear_that_nobody_is_left" says "a list hears of it too"];
    /// A program reads at the address of a function that nobody has, and hears of an ordinary exception.
    OnlyACallTouchesIt => ["carrick-nt-user a_missing_function_is_known_by_its_page" says "a read is no answer either"];
    /// Whatever fails above those pages counts as a missing function.
    EverythingAboveIsMissing => ["carrick-nt-user a_missing_function_is_known_by_its_page" says "there is nothing behind the last one"];
    /// A file names a function of `ws2_32.dll` by its number, and gets the one before it in our list.
    ANumberIsItsNeighbour => ["carrick-nt-user a_number_is_what_windows_says" says "another function"];
    /// A condition for two fields at once goes to the lower one.
    TheLowerFieldCounts => ["carrick-nt-user a_version_is_compared_as_on_windows" says "mask of nothing, major and minor equal"];
    /// A program asks for Windows 11 at least, and hears yes.
    EveryVersionIsRight => ["carrick-nt-user a_version_is_compared_as_on_windows" says "at least 10.1.0"];
    /// Windows was asked about "greater" only for the major version with the minor one. A program asks it for others, and hears yes or no.
    GreaterIsAskedOfAll => ["carrick-nt-user what_nobody_has_asked_is_refused" says "nobody has asked Windows"];
    /// This Windows is 10.0, and a program that asks whether it's greater than that hears no. That would make sense, and Windows says yes.
    TheSameIsNeverGreater => ["carrick-nt-user a_version_is_compared_as_on_windows" says "greater 10.0.0"];
    /// A thread takes a critical section that another one has.
    TwoHaveOneSection => ["carrick-nt-user section::model::two_threads_never_have_one_section" says "two had it at once"];
    /// A thread has a critical section and wants it once more. It waits for itself, for good.
    AnOwnerWaitsForItself => ["carrick-nt-user section::model::two_threads_never_have_one_section" says "deadlock"];
    /// A thread is woken, finds the section taken, and waits again. The section still says that somebody is on the way, so nobody is ever woken again.
    WhoComesIsntForgotten => ["carrick-nt-user section::model::whoever_finds_it_taken_waits_again" says "the count isn't as at the beginning"];
    /// One thread has been woken and hasn't looked yet, and the next one that leaves takes another one off the count.
    EachLeaveWakesOne => ["carrick-nt-user section::model::whoever_finds_it_taken_waits_again" says "deadlock"];
    /// A thread has left a section, and another one has given its memory back. Then the first one writes there.
    WhoLeavesTouchesItLater => ["carrick-nt-user section::model::nobody_touches_a_section_that_is_gone" says "somebody has touched it"];
    /// A thread takes a small lock that somebody has.
    ALockIsNeverTaken => ["carrick-nt-user small::model::one_has_a_lock_alone_or_all_share_it" says "somebody has it alone, and it's shared"];
    /// Threads come and share a small lock all the time, and the one that waits to have it alone never gets it.
    ASharerPassesWhoWaits => ["carrick-nt-user a_lock_says_who_may_share_it" says "one waits to have it alone"];
    /// The count of those who have come to wait is taken for some that share a small lock, so nobody is the last one.
    ACountKeepsALock => ["carrick-nt-user small::model::the_last_one_wakes_all_that_wait" says "deadlock"];
    /// The last one gives a small lock back, and tells nobody.
    ALockIsGivenBackInSilence => ["carrick-nt-user small::model::the_last_one_wakes_all_that_wait" says "deadlock"];
    /// A thread has given back its lock and doesn't sleep yet. The wake comes just then, and the thread sleeps for good.
    AWakeLeavesTheNumber => ["carrick-nt-user small::model::a_wake_before_the_sleep_isnt_lost" says "deadlock"];
    /// Nobody waits for a condition any more, and it isn't 0.
    AConditionStaysUsed => ["carrick-nt-user small::model::the_last_of_a_round_meets_the_first_of_the_next" says "the condition isn't as at the beginning"];
    /// Whoever wakes all wakes the first one only.
    AWakeForAllIsForOne => ["carrick-nt-user small::model::a_wake_for_all_is_for_those_who_share_too" says "deadlock"];
    /// One whose time is over leaves the condition as if nobody waited any more.
    WhoIsLateGoesAsTheLast => ["carrick-nt-user small::model::a_time_that_ends_meets_a_wake" says "deadlock"];
    /// Two threads do the work that is done once.
    TwoDoTheWork => ["carrick-nt-user small::model::work_is_done_once" says "nobody else can end it"];
    /// The work has failed, and the next one hears that it's done.
    FailedWorkIsDone => ["carrick-nt-user small::model::work_is_done_once" says "nobody has done it"];
    /// The work is done, and those who wait for it sleep on.
    WorkEndsInSilence => ["carrick-nt-user small::model::work_is_done_once" says "deadlock"];
    /// A thread ends while another one gives a slot back, and the program's function gets the same value twice. A program would free it twice.
    TwoAreToldOneValue => ["carrick-nt-user told::model::a_value_is_told_once" says "a value is told so often"];
    /// A thread ends, and the slot's function finds nothing in the slot.
    ASlotIsEmptyInItsFunction => ["carrick-nt-user a_thread_tells_its_values" says "who is told what"];
    /// A slot goes back, and only the first thread's value in it is told.
    OnlyOneThreadIsTold => ["carrick-nt-user a_slot_tells_the_values_of_all" says "who is told what"];
    /// A slot's function sets the value again as its thread ends. It stays in the row, and the next thread that gets the row finds it.
    ARowKeepsWhatIsSetLate => ["carrick-nt-user a_thread_tells_its_values" says "who is told what"];
    /// A slot's function sets a slot whose function has run already, or one that this thread never had. The next thread finds it.
    AnEarlierSlotKeepsWhatIsSet => [
        "carrick-nt-user a_later_function_sets_an_earlier_slot" says "the next thread finds what a later function has set",
        "carrick-nt-user a_function_sets_a_slot_that_was_never_set" says "the next thread finds what was set behind the reach",
    ];
    /// A slot's function ends its thread, and the value isn't told again when the thread's end begins anew.
    AnUnfinishedValueIsLost => ["carrick-nt-user a_function_that_never_comes_back" says "who is told what"];
    /// A thread is gone that has ended itself in a slot's function, and its row still says that it's in there. Whoever gives the slot back waits for good, and the next thread finds the value.
    ADeadThreadIsInAFunction => [
        "carrick-nt-user told::model::nobody_waits_for_a_thread_that_is_gone" says "deadlock",
        "carrick-nt-user a_function_that_never_comes_back" says "the next thread finds the value of one that is gone",
    ];
    /// A thread takes its value before it says that it comes to the slot's function. Whoever gives the slot back between the two finds neither, and is back while the function runs.
    AFunctionBeginsInSecret => ["carrick-nt-user told::model::a_value_is_told_once" says "the function runs, and its slot is back already"];
    /// A thread leaves a slot's function and wakes nobody. Whoever gives the slot back sleeps for good.
    AFunctionIsLeftInSilence => ["carrick-nt-user told::model::a_value_is_told_once" says "deadlock"];
    /// Whoever gives a slot back sees that the function runs, and says in the row that it waits without looking whether that is still so.
    SomebodyWaitsWithoutALook => ["carrick-nt-user told::model::a_value_is_told_once" says "deadlock"];
    /// Whoever gives a slot back finds no value, and doesn't look whether its thread is in the function with it.
    AValueThatIsGoneIsForgotten => ["carrick-nt-user told::model::a_value_is_told_once" says "the function runs, and its slot is back already"];
    /// Whoever gives a slot back tells a value, and doesn't look whether another one is there by then.
    WhatIsSetMeanwhileIsForgotten => ["carrick-nt-user a_value_that_is_set_meanwhile_is_told_too" says "what the function hears"];
    /// A slot's function ends its thread while somebody waits for the slot. The thread comes out of the function for a moment before the value is told again, and the other one misses it.
    AnEndBeginsAnewUnseen => ["carrick-nt-user told::model::nobody_misses_a_function_that_begins_anew" says "the function runs, and its slot is back already"];
    /// A slot has come back, and whoever has waited for that sleeps on.
    ASlotComesBackInSilence => ["carrick-nt-user told::model::two_give_one_slot_back" says "deadlock"];
    /// Somebody waits until its slot has come back, and wakes for another reason, such as another slot. It's back too early.
    AnyWakeIsTheRightOne => ["carrick-nt-user told::model::another_slot_comes_back_meanwhile" says "it's back too early"];
    /// Somebody waits until its slot has come back. That was given out anew since, and is going back again, and it waits for that as well.
    ALaterReturnIsWaitedFor => ["carrick-nt-user told::model::the_same_slot_goes_back_again_meanwhile" says "deadlock"];
    /// `EncodePointer` gives back what it got.
    APointerIsntHidden => ["carrick-nt-user a_hidden_pointer_comes_back" says "anybody can see it"];
    /// A thread has entered a critical section twice and leaves once, and somebody else gets it.
    AnInnerLeaveFreesASection => ["carrick-nt-user section::model::two_threads_never_have_one_section" says "two had it at once"];
    /// `GetModuleHandleExW` with a flag that has no name, or with two that don't go together, finds something.
    AnyFlagFindsALibrary => ["carrick-nt-user a_library_is_looked_for_as_on_windows" says "nobody can mean that"];
    /// A provider's mark isn't looked at, so one of events gives random bytes too.
    EveryProviderHasEverything => ["carrick-nt-user a_handle_is_only_for_its_own_calls" says "a handle without a mark"];
    /// A program asks for a provider with a place for keys, and gets one that has none.
    EveryKindProvides => ["carrick-nt-user only_one_kind_provides" says "somebody would look for keys"];
    /// A provider is given back with a flag that nobody has, and the program doesn't hear of that.
    AFlagOfTheEndIsNoError => ["carrick-nt-user only_one_kind_provides" says "a flag as it's given back"];
    /// A program says of its events what nobody can keep, and hears that it's done.
    AProviderTakesEverything => ["carrick-nt-user events_have_only_a_name" says "class 0"];
    /// A program leaves out the first frames of its stack, and gets them.
    NoFrameIsSkipped => ["carrick-nt-user a_program_says_which_part_it_wants" says "without the first 1"];
    /// A frame's caller lies below it, and the way up goes round in a circle until it has taken too many steps.
    ATraceMayGoDown => ["carrick-nt-user a_stack_that_goes_round_ends_it" says "it went round"];
    /// `GetProcessMemoryInfo` says what was there at most, and not what is there now.
    AllThatWasThereIsThere => ["carrick-nt-user a_program_hears_what_it_has_of_the_memory" says "what is there"];
    /// Every fourth year has a 29th of February.
    ACenturyHasALeapDay => ["carrick-nt-user a_count_of_time_is_a_day" says "after a February without a leap day"];
    /// A new entry is in the list before it says which one comes next.
    AnEntryIsSeenTooEarly => ["carrick-nt-user small::model::no_entry_is_lost_and_none_comes_twice" says "an entry leads nowhere yet"];
    /// Every place has the two letters of the world.
    EveryPlaceIsTheWorld => ["carrick-nt-user nobody_has_said_where_the_user_is" says "another country"];
    /// Half of the memory is in use, and a program hears how much is free instead.
    TheLoadIsWhatIsFree => ["carrick-nt-user a_program_hears_how_much_memory_there_is" says "a quarter is in use"];
    /// The first processor isn't in the list of cores.
    TheFirstProcessorIsNoCore => ["carrick-nt-user each_processor_is_a_core" says "cores"];
    /// A program asks for a language that isn't here, and hears that it's English.
    EverybodySpeaksEnglish => ["carrick-nt-user everybody_speaks_one_language" says "de-DE"];
    /// The name of the language is longer than the room for it, and goes there all the same.
    ALongNameGoesOut => ["carrick-nt-user everybody_speaks_one_language" says "room for 3"];
    /// A program looks for a key below a handle that is no key, and hears that the key isn't there.
    EverythingIsAParent => ["carrick-nt-user no_key_is_there" says "no parent"];
    /// Whoever may only read from a pipe changes how it waits.
    EveryEndMayChangeItsPipe => ["carrick-nt-user a_pipe_stays_as_it_is" says "the end that only reads"];
    /// A table's range ends before it begins, and nobody minds.
    ATableMayBeAnything => ["carrick-nt-user a_table_has_a_range_and_a_count" says "without a byte"];
    /// Work says itself that it's done, comes back, and the program goes on.
    WorkMayEndTwice => ["carrick-nt-user work_ends_only_once" says "nobody hears that it ended twice"];
    /// A program has said how far the code goes that it has written, and the list of its functions counts instead.
    ARangeEndsWithItsFunctions => ["carrick-nt-user a_table_has_only_its_range" says "behind the range"];
    /// The list of who has called goes on where a program has written code itself. On Windows it ends there.
    ATraceGoesThroughWrittenCode => ["carrick-nt-user a_program_sees_nobody_behind_its_own_code" says "it goes on"];
    /// Whoever goes up from code that a program has written looks only at what is said of the function, and never at its instructions. So nobody knows an epilogue.
    NobodyCopiesTheCode => ["carrick-nt-user each_changed_byte_gets_an_answer" says "another way up from code that it has written"];
    /// Whoever goes up from code that a program has written looks for its instructions in what is said of the function first.
    CodeIsReadFromTheData => ["carrick-nt-user code_may_be_close_to_its_data" says "another way up from code that it has written"];
    /// In code whose unwind data says where the epilogues are, an epilogue is known by its instructions all the same.
    AnEpilogueIsWhatLooksLikeOne => ["carrick-nt-user version_two_says_where_its_epilogues_are" says "nobody has said that"];
    /// In an epilogue of version 2, all pops are still to come.
    EveryPopIsStillToCome => ["carrick-nt-user version_two_says_where_its_epilogues_are" says "1 bytes into the end"];
    /// The handler of the frame in which the program goes on has changed its registers, and the program finds the old ones.
    AChangedRegisterIsLost => ["carrick-nt-user every_frame_on_the_way_is_left" says "what its handler has changed"];
    /// The place of unwind data has its lowest bit set, and somebody reads it there.
    TheLowestBitIsAPlace => ["carrick-nt-user an_entry_can_be_said_elsewhere" says "the entry that counts"];
    /// What is said of a function is copied up to the longest that it can be, and not up to its end.
    DataIsCopiedPastItsEnd => ["carrick-nt-user nobody_reads_behind_the_data_or_the_code" says "behind the data"];
    /// The instructions are copied past the end of their function.
    CodeIsCopiedPastItsEnd => ["carrick-nt-user nobody_reads_behind_the_data_or_the_code" says "behind the function"];
    /// A program gives a length below 0 that means nothing, and the text is read up to its zero.
    AnyLowNumberMeansUpToTheZero => ["carrick-nt-user a_wrong_number_compares_nothing" says "a length of -2"];
    /// A program wants large and small letters to be the same, and says it with a 2. Windows takes only a 1.
    EveryNumberIsAYes => ["carrick-nt-user a_wrong_number_compares_nothing" says "a yes that is no 1"];
    /// The zero at the end of a text is compared as if it were a letter.
    TheLastZeroIsALetter => ["carrick-nt-user a_text_ends_where_it_says" says "the zero is no letter of it"];
    /// A text with a length ends at the first zero in it, and nobody sees what is behind that.
    AZeroEndsEveryText => ["carrick-nt-user a_text_ends_where_it_says" says "it goes on behind the zero"];
    /// A machine that has run for a second says that it's a thousand.
    AMillisecondHasTenUnits => ["carrick-nt-user a_machine_has_run_for_milliseconds" says "nearly a millisecond"];
    /// A program asks for the adapters of a family that there isn't, and hears only that there are none.
    EveryFamilyHasAdapters => ["carrick-nt-user a_wrong_question_about_adapters_is_refused" says "a wrong family"];
    /// A program gives no place for the length of its room, and nobody says so.
    ALengthCanBeNowhere => ["carrick-nt-user a_wrong_question_about_adapters_is_refused" says "no place for the length"];
    /// A program asks a good question, and finds the error of an older call afterwards.
    AGoodQuestionLeavesTheLastError => ["carrick-nt-user only_a_good_question_takes_the_last_error_away" says "the older error is gone"];
    /// A program looks for a key without a name, and hears that it isn't there. On Windows it gets the parent.
    TheParentIsntThere => ["carrick-nt-user no_key_is_there" says "the parent itself"];
    /// A program looks for a key where Windows leaves the place for it alone, and finds something else there.
    NoPlaceIsLeftAlone => ["carrick-nt-user some_places_are_left_alone" says "it's left alone"];
    /// The name of a key has no end, and somebody reads all of it.
    ANameIsReadToItsEnd => ["carrick-nt-user a_keys_name_is_read_only_so_far" says "so many letters were read"];
    /// The 30th of February has a count of time.
    AMonthHasAnyDay => ["carrick-nt-user a_day_that_never_was_has_no_count" says "a day that never was, 0"];
    /// 24 o'clock has a count of time.
    AnHourHasAnyMinute => ["carrick-nt-user a_day_that_never_was_has_no_count" says "an hour that never was, 0"];
    /// A year before 1601 has a count of time.
    EveryYearHasACount => ["carrick-nt-user a_day_that_never_was_has_no_count" says "the year 0"];
    /// A program names a class and another bit, and hears that there is no such class.
    OnlyOneClassAtOnce => ["carrick-nt-user a_number_is_a_class" says "two at once"];
    /// A program wants to come before everybody, and hears no. On Windows it's only more urgent than others.
    RealTimeIsRefused => ["carrick-nt-user a_number_is_a_class" says "real time without the right"];
    /// An urgent program starts another one, and that one is urgent too.
    AnUrgentProgramStartsUrgentOnes => ["carrick-nt-user only_a_patient_program_hands_its_class_on" says "as others"];
    /// A program asks for a priority one step beyond the last one, and hears no. On Windows it gets the last one.
    NothingIsBeyondTheEnds => ["carrick-nt-user a_number_is_a_threads_priority" says "one step beyond"];
    /// A program asks for the machine's name before `WSAStartup`, and gets it.
    NobodyNeedsWsaStartup => ["carrick-nt-user a_machines_name_goes_out_whole" says "before WSAStartup"];
    /// A program has begun twice and ended once, and nobody finds a name for it any more.
    TheFirstEndIsTheLast => ["carrick-nt-user whoever_begins_twice_ends_twice" says "ended once"];
    /// A program makes a socket before `WSAStartup`, and hears only that there are none.
    ASocketNeedsNoBeginning => ["carrick-nt-user which_sockets_there_are" says "before WSAStartup"];
    /// A program wants datagrams and gets a stream.
    EverySocketIsAStream => ["carrick-nt-user which_sockets_there_are" says "datagrams"];
    /// A program asks for a protocol that nobody has, and hears of one.
    EveryProtocolIsListed => ["carrick-nt-user which_protocols_there_are" says "none that is there"];
    /// libuv and Go hear that a socket is no handle, and take another way to their packets.
    ASocketIsNoHandle => ["carrick-nt-user the_protocols_record_is_as_on_windows" says "services"];
    /// A server wants its port alone, and hears that nobody knows such an option.
    NobodyWantsAPortAlone => ["carrick-nt-user which_options_a_socket_has" says "SO_EXCLUSIVEADDRUSE"];
    /// A program names a socket before `WSAStartup`, and hears only that there is none.
    NoSocketComesBeforeNoBeginning => ["carrick-nt-user whoever_has_no_socket_hears_why" says "before WSAStartup"];
    /// There is room for the machine's name and not for its zero, and it goes out all the same.
    AMachinesNameNeedsNoZero => ["carrick-nt-user a_machines_name_goes_out_whole" says "no room for the zero"];
    /// A program looks for a name before `WSAStartup`, and gets an answer.
    NamesNeedNoWsaStartup => ["carrick-nt-user a_wrong_wish_is_refused" says "before WSAStartup"];
    /// A wish for an address has an address in it, and nobody minds.
    AWishMayHaveAnything => ["carrick-nt-user a_wrong_wish_is_refused" says "a length"];
    /// A service that only datagrams have is found for a stream.
    AServiceGoesByAnything => ["carrick-nt-user a_service_has_a_port" says "tftp"];
    /// An address on a link is said without the link.
    AScopeIsNotSaid => ["carrick-nt-user an_address_has_a_name_if_it_is_ours" says "a link"];
    /// `127.1` is an address also if the program hasn't said that it is one.
    AShortNumberIsAnAddress => ["carrick-nt-user an_address_is_written_in_many_ways" says "without the flag"];
    /// `010` in an address is ten.
    NoNumberHasTheBase8 => ["carrick-nt-user an_address_is_written_in_many_ways" says "0177.0.0.1"];
    /// A program says that `localhost` is a number, and gets its addresses.
    ANameIsANumber => ["carrick-nt-user only_this_machine_has_a_name" says "is no number"];
    /// A program says that its address is shorter than one is, and it's read all the same.
    AShortAddressIsRead => ["carrick-nt-user an_address_is_as_long_as_its_family" says "in 15 bytes"];
    /// A program wants the name of an address that has none, and gets the number.
    ANumberIsAName => ["carrick-nt-user an_address_has_a_name_if_it_is_ours" says "a name of another one"];
    /// A name doesn't fit into its room, and is written past it.
    ANameIsCut => ["carrick-nt-user nobody_writes_past_the_room" says "behind the room"];
    /// A library whose function a thread has left in the middle is in the list of all libraries.
    WhatIsLeftBehindIsListed => ["carrick-nt-user late::model::a_list_goes_by_who_came_first" says "a thread has left that one"];
    /// A program wants a new store of certificates, and gets an empty one that nobody keeps.
    AStoreIsMadeForWhoeverAsks => ["carrick-nt-user a_store_is_empty_or_not_there" says "a new one"];
    /// A program looks for a store that nobody has, and hears that it's there.
    EveryStoreIsThere => ["carrick-nt-user a_store_is_empty_or_not_there" says "another name"];
    /// Somebody has begun twice to ask for names, and ends once. The other one can't ask any more.
    OneEndIsForAll => ["carrick-nt-user each_beginning_has_its_own_end" says "one of two is left"];
    /// A program asks for a name before it has begun, and hears only that nobody knows it.
    NobodyNeedsToBegin => ["carrick-nt-user each_beginning_has_its_own_end" says "before the beginning"];
    /// A machine has two processors, and a program finds the key of a third one.
    EveryNumberIsAProcessor => ["carrick-nt-user a_processor_has_a_key" says "nobody's processor"];
    /// `CentralProcessor\\01` is the key of the second processor.
    ZerosBeforeANumberDontCount => ["carrick-nt-user a_processor_has_a_key" says "another name"];
    /// A program opens a key to change it, and nobody says no.
    EverybodyMayChangeAKey => ["carrick-nt-user a_processor_has_a_key" says "to change it"];
    /// A key was opened only to list what is below it, and gives its values all the same.
    EveryKeyMayBeAsked => ["carrick-nt-user a_value_goes_out_whole_or_not_at_all" says "opened only to list"];
    /// A program has a place for a value and doesn't say how long it is, and the value goes there.
    APlaceNeedsNoLength => ["carrick-nt-user a_value_goes_out_whole_or_not_at_all" says "nobody knows how long the place is"];
    /// A value is longer than the room for it, and goes there all the same.
    ALongValueGoesOut => ["carrick-nt-user a_value_goes_out_whole_or_not_at_all" says "a byte too little"];
    /// The speed of a processor comes out a thousand times too high.
    ASpeedIsInThousands => ["carrick-nt-user a_processor_says_how_fast_it_is" says "the counter alone"];
    /// `\\.\PIPE\a` is taken for another device, and nobody finds the pipe.
    APipesDeviceHasSmallLetters => ["carrick-nt-user a_pipe_has_many_names" says "in large letters"];
    /// Behind `\\?\` a `/` ends the word `pipe` as a `\` does, and somebody finds a pipe that isn't there.
    ASlashEndsAnyWord => ["carrick-nt-user a_name_is_no_pipes" says "pipe/ is no beginning"];
    /// A name is longer than our kernel takes, and nobody says so.
    APipesNameHasNoEnd => ["carrick-nt-user a_pipes_name_has_an_end" says "one letter too many"];
    /// A name has a backslash at its end, and somebody opens a pipe by it.
    APipeMayBeAFolder => ["carrick-nt-user a_name_is_no_pipes" says "a folder"];
    /// A server's handle may only read and write, and a program that looks at its rights finds others than on Windows.
    AServerHasOnlyItsDirection => ["carrick-nt-user a_handle_has_the_rights_that_windows_gives" says "a server that does both"];
    /// `GENERIC_READ` stays the one bit that it is, and nobody can read with the handle.
    AGenericRightIsNone => ["carrick-nt-user a_handle_has_the_rights_that_windows_gives" says "`net`"];
    /// A program wants a pipe of messages, and gets one of bytes without a word.
    APipeOfMessagesIsOneOfBytes => ["carrick-nt-user a_pipe_is_one_of_bytes_that_waits" says "messages"];
    /// A pipe has no time of its own, and whoever waits as long as it says doesn't wait at all.
    NobodyWaitsForANameByItself => ["carrick-nt-user a_pipe_is_one_of_bytes_that_waits" says "the page says so"];
    /// `WaitNamedPipeW` takes a name that begins with `\\?\`.
    EveryPipeCanBeWaitedFor => ["carrick-nt-user only_one_beginning_can_be_waited_for" says "Windows doesn't know it"];
    /// Two register the first waits of a program at the same moment, and each makes a thread.
    TwoMakeOneThread => ["carrick-nt-user registered::model::two_first_waits_make_one_thread" says "so many threads were made"];
    /// A time begins anew whenever the thread has heard of something else, so it's never over while others are busy.
    ATimeBeginsWithEachRound => ["carrick-nt-user registered::model::a_time_begins_once" says "late, and when"];
    /// An object is always there, and whoever waits beside it never hears that its time is over.
    ALateOneWaitsForTheOthers => ["carrick-nt-user registered::model::a_late_one_has_a_turn" says "it never hears that it's late"];
    /// The object was there, and has been used up. Somebody takes the wait back at that moment, and nobody hears of the object.
    ASignalIsLost => ["carrick-nt-user registered::model::a_signal_calls_or_stays" says "a signal is lost"];
    /// An object that is always there is called again and again, and nobody else is.
    TheFirstIsAlwaysFirst => ["carrick-nt-user registered::model::everybody_has_a_turn" says "in another order"];
    /// A copy is closed while the thread waits at it.
    ACopyIsClosedTooEarly => ["carrick-nt-user registered::model::whoever_waits_comes_back_after_the_function" says "it waits at a handle that is closed"];
    /// A wait is registered while the thread waits for others already, and nobody tells it.
    TheThreadHearsOfNoNewWait => ["carrick-nt-user registered::model::two_first_waits_make_one_thread" says "deadlock"];
    /// Whoever takes a wait back and wants to wait for its function doesn't.
    NobodyWaitsForTheFunction => ["carrick-nt-user registered::model::whoever_waits_comes_back_after_the_function" says "it hasn't waited"];
    /// A server that only writes may ask for its pipe's state too, and a program that looks at its rights finds others than on Windows.
    AServerMayAlwaysAsk => ["carrick-nt-user a_handle_has_the_rights_that_windows_gives" says "a server that writes"];
    /// A program asks how a read went, and looks at the count before it looks whether the read is over.
    TheCountIsReadFirst => ["carrick-nt-user over::model::a_status_brings_its_count" says "the count is an old one"];
    /// It looks at them in their order, and nothing keeps a CPU from doing it the other way round.
    TheCountIsntBehindItsStatus => ["carrick-nt-user over::model::a_status_brings_its_count" says "the count is an old one"];
    /// A program runs from a file that somebody has for himself, and is let in: only reading counts.
    ToRunItIsNotToReadIt => ["carrick-nt-user whoever_shares_nothing_is_alone" says "execute: it comes to a reader"];
    /// Somebody asks for a file's marks, and whoever wants the file for himself is refused.
    WhoeverOnlyAsksCounts => ["carrick-nt-user whoever_shares_nothing_is_alone" says "nothing: it was there first"];
    /// A program wants a file for itself that another one reads, and gets it.
    OnlyTheOthersAreAsked => ["carrick-nt-user each_one_lets_the_other_do_what_it_does" says "and then"];
    /// A handle whose calls wait has no right to wait.
    AnybodyMayWait => ["carrick-nt-user a_wrong_number_is_refused" says "Windows doesn't say `it waits without the right to"];
    /// `CREATE_ALWAYS` takes the mark away from a hidden file that the program doesn't know to be one.
    AHiddenFileIsWrittenOver => ["carrick-nt-user a_mark_has_to_be_said_again" says "a hidden file, read-only"];
    /// New files come everywhere, and not only in the folder in memory.
    NewNamesComeAnywhere => ["carrick-nt-user a_file_changes_only_in_the_folder_in_memory" says "a new one"];
    /// Nobody can change a file yet, and a program gets a handle to write to one.
    AHandleMayChangeAFile => ["carrick-nt-user a_file_changes_only_in_the_folder_in_memory" says "it may change something"];
    /// A program wants a file for itself, and our `kernel32` tells nobody.
    NobodyHearsOfShares => ["carrick-nt-user a_file_is_shared_as_the_program_says" says "shared with nobody"];
    /// A name with a star is looked for, and the program hears that it isn't there.
    AStarIsALetter => ["carrick-nt-user a_name_has_no_star_and_no_points" says "a star"];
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
    /// `ReOpenFile` opens a folder.
    AFolderOpensAgain => ["carrick-nt-user copies::a_handle_opens_its_file_again_as_on_windows" says "`a folder: 5, for a backup 5"];
    /// Whoever copies a file lets others write to it meanwhile, and so the file can become its own copy.
    ACopyLetsOthersWrite => ["carrick-nt-user copies::a_copy_is_made_and_refused_as_on_windows" says "onto itself 32, and only a new one 80`"];
    /// A handle says that a name goes at once, and then that it goes, and the name doesn't wait for the others.
    AnEarlierWordCounts => [
        "carrick-nt-user copies::a_handles_last_word_counts_as_on_windows" says "in line 5, `  at once, and by class 13 that it stays",
        "carrick-nt-user open_names::model::the_last_word_counts" says "the name goes, and somebody has it open",
    ];
    /// A file is emptied by a handle that only reads, beside somebody who reads it and lets nobody write.
    WhoeverEmptiesAsksNobody => ["carrick-nt-user copies::what_others_have_open_counts_as_on_windows" says "`  and shares no writing: 32; one is 5 bytes"];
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
    /// Somebody writes the names of a path as they are, and takes a point for one.
    APointIsAName => ["carrick-nt-user a_path_says_where_its_names_are" says "a point is no name"];
    /// A line says `one`, and only a file with just that name will do.
    NobodyAddsAnEnd => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [one]: it ends with 0x11`"];
    /// A line says `one.b`, and `one.b.exe` starts.
    EveryNameGetsAnEnd => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [one.exe]: it ends with 0x11`"];
    /// A line says `.\one`, and nobody looks for `.\one.exe`, because there is a point in it.
    APointInAPathCounts => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [.\\one]: it ends with 0x11`"];
    /// There are `a.exe` and `a b.exe`, and the line `a b.exe` starts the second one.
    TheLongestNameComesFirst => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [a b.exe]: it ends with 0x13`"];
    /// A line begins with a blank, and somebody looks for a file.
    ABlankIsPassedOver => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [ one.exe]: error 87`"];
    /// A name in quotes has the quotes in it.
    AQuoteIsALetter => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [\"one.exe\" x]: it ends with 0x11`"];
    /// A folder has the program's name, and a file in a later place starts.
    AFolderIsPassedOver => ["carrick-nt-user a_line_means_the_file_that_it_means_on_windows" says "`    [.\\child]: error 5`"];
    /// The folder in which the caller is comes before the one in which its file lies.
    TheCurrentFolderComesFirst => ["carrick-nt-user each_folder_has_its_turn" says "the one in the folder of the one that starts it"];
    /// A line says `.\found.exe`, and it's looked for in every folder.
    ANameWithAFolderIsSearched => ["carrick-nt-user each_folder_has_its_turn" says "only in the folder of the one that starts it"];
    /// A program loads a library by its whole path and says nothing of folders. What that one needs is found beside it, and Windows says that it isn't there.
    ItsOwnFolderAlwaysCounts => ["carrick-nt-user what_a_library_needs_is_looked_for_in_order" says "nothing said of folders"];
    /// `PATH` has a library of that name too, and its one is taken, though another lies where the program is.
    ThePathComesBeforeTheCurrentFolder => ["carrick-nt-user what_a_program_needs_is_looked_for_as_on_windows" says "the one in the"];
    /// A program wants only the library's own folder to be looked at, and what that one needs is found in the current one.
    AFlagForOneFolderMeansAll => ["carrick-nt-user what_a_library_needs_is_looked_for_in_order" says "only beside it"];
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
}
