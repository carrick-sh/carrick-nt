//! What can go wrong in `pipe_names`, and who notices.
carrick_wire::mistakes! {
    /// Two come to one free pipe. Each looks first, and takes it in another hold.
    TwoComeToOnePipe => ["carrick-guest-nt pipe_names::model::two_come_to_one_free_pipe" says "two have come to one pipe"];
    /// A server goes, and its ends are closed while others can still come to its pipe.
    APipeGoesBeforeItsName => ["carrick-guest-nt pipe_names::model::one_comes_while_a_server_goes" says "a free pipe has no server"];
    /// The last pipe of a name goes, and the name goes in another hold. A new pipe that has come to it in between can't be found any more.
    APipesNameGoesLater => ["carrick-guest-nt pipe_names::model::a_name_goes_while_somebody_makes_it" says "nobody finds the new one"];
    /// Whoever comes takes a pipe, and then finds that there is no room for a handle.
    WhoeverComesLooksForRoomLast => ["carrick-guest-nt pipe_names::model::who_has_no_room_takes_nothing" says "who has no room has"];
    /// Every pipe of a name is taken, and somebody comes in the wrong direction. They only hear that none is free, and try again.
    AFullNameHidesAWrongDirection => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "it's the wrong way too"];
    /// The server's last handle goes while a call waits at the door, and the call takes that for somebody who has come.
    ADoorThatClosesIsAYes => ["carrick-guest-nt pipe_names::model::a_server_goes_beside_its_own_wait" says "somebody has come to a server that went"];
    /// Somebody has come and gone, and the server waits. It hears that they are still there.
    OnlyTheDoorIsLookedAt => ["carrick-guest-nt pipe_names::model::who_has_come_and_gone_is_no_longer_there" says "nobody is there"];
    /// Whoever comes only to read may write too.
    EverySideMayReadAndWrite => ["carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "who may write"];
    /// A server reads before anybody has come, and nobody tells it that there is nobody.
    AServerNeedsNobody => ["carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "somebody comes before anybody has"];
    /// A call that waits at the door has the server too, so nobody hears that its last handle has gone.
    ACallKeepsItsServer => ["carrick-guest-nt pipe_names::tests::a_servers_last_handle_goes_beside_its_wait" says "nobody tells the call"];
    /// Somebody waits for a name, and a new pipe of it wakes nobody.
    ANewPipeTellsNobody => ["carrick-guest-nt pipe_names::model::a_new_pipe_wakes_who_waits_for_the_name" says "deadlock"];
    /// Somebody waits for a name, and its last server goes without a word.
    TheLastServerTellsNobody => ["carrick-guest-nt pipe_names::model::a_name_goes_and_comes_while_many_wait" says "deadlock"];
    /// A name goes and comes again with the same letters, and whoever has waited for the old one takes it for the same.
    WhoeverWaitsTakesAnyName => ["carrick-guest-nt pipe_names::model::a_name_goes_and_comes_while_many_wait" says "that is another name"];
    /// More threads wait for a name than wake in one hold, and nobody wakes the others.
    TheNewsStopsWithTheFirst => ["carrick-guest-nt pipe_names::model::all_who_wait_hear_of_one_pipe" says "deadlock"];
    /// A thread looks whether a pipe is free, and only then how much news there was. It sleeps although one has come in between.
    TheListIsAskedBeforeTheNews => ["carrick-guest-nt pipe_names::model::a_new_pipe_wakes_who_waits_for_the_name" says "deadlock"];
    /// Somebody has come and was killed, and the server doesn't hear that they came.
    TheDoorStaysOpen => ["carrick-guest-nt pipe_names::model::who_is_killed_has_come" says "nobody tells the server",
        "carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "the server hears nothing"];
    /// The first server of a name says how many there may be, and nobody counts.
    ANameHasNoLimit => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "a third of two"];
    /// Somebody wants to be the first with a name, and gets it although another one has it.
    NobodyHasToBeTheFirst => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "a second first one"];
    /// The server only reads, and whoever comes wants to read too, and may.
    AnybodyMayComeEitherWay => ["carrick-guest-nt pipe_names::model::who_may_make_and_who_may_come" says "the wrong way"];
    /// A program opens a pipe in other letters than its server has written, and finds none.
    APipesNameKeepsItsLetters => ["carrick-guest-nt pipe_names::tests::a_pipe_has_a_name" says "in other letters"];
    /// A program asks who has come to a pipe, and hears who has made it.
    TheTwoProgramsChangePlaces => ["carrick-nt a_side_tells_its_program_and_its_name" says "who has come, and who made it"];
    /// Somebody has written bytes that nobody has read yet, and the writer hears that all of the room is free.
    APipeIsAlwaysEmpty => ["carrick-nt both_sides_read_and_write" says "what each side says of the pipe"];
    /// The name of a pipe doesn't fit into a program's room, and nobody says that some of it is missing.
    ACutPipesNameLooksWhole => ["carrick-nt a_side_tells_its_program_and_its_name" says "some of the name is missing"];
}
