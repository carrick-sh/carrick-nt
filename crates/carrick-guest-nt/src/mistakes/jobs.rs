//! What can go wrong in `jobs`, and who notices.
carrick_wire::mistakes! {
    /// A job is closed, and has given its list away. Somebody who has it in hand still puts a program in, and nobody ever tells that one.
    AClosedJobTakesPrograms => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "a program is in a job that has told everybody"];
    /// A program ends while somebody puts it into a job. It has looked for its jobs already, and nobody takes it out.
    AnEndedProgramStaysInItsJob => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "an ended program is in a job"];
    /// A job closes while somebody puts a program into it. The program keeps the job in its list, and its record, for as long as it runs.
    AClosedJobStaysInAList => ["carrick-guest-nt jobs::tests::whatever_comes_first" says "a closed job is in a program's list"];
    /// A job tells all of its programs in one stretch, however many there are.
    AJobTellsAllAtOnce => ["carrick-guest-nt jobs::tests::a_job_tells_a_stretch_at_a_time" says "in one stretch"];
    /// The last handle of a job goes, and its programs run on.
    TheLastHandleTellsNobody => ["carrick-nt a_job_ends_its_programs_with_its_last_handle" says "what ended it"];
    /// A job has a second handle, and closes with the first.
    ASecondHandleOfAJobCountsForNobody => ["carrick-nt a_job_ends_its_programs_with_its_last_handle" says "a job has another handle"];
    /// A program has ended, and is still in its jobs.
    AnEndedProgramKeepsItsJobs => ["carrick-nt a_job_ends_its_programs_with_its_last_handle" says "an ended program is in a job"];
    /// A program in a job starts another one, and that one stays out.
    AChildStaysOutOfItsMakersJob => ["carrick-nt a_new_program_is_in_its_makers_jobs" says "whether it's in its maker's job"];
    /// A program is in a job, and whoever puts it in once more hears no.
    NobodyGoesIntoAJobTwice => ["carrick-nt children::jobs_are_as_on_windows" says "what Windows says of jobs"];
    /// A program sets a limit that we don't have, and hears that all is well.
    ALimitIsLeftOut => ["carrick-nt which_limits_a_job_takes" says "a limit that isn't there"];
    /// A program makes jobs until the kernel has no memory left.
    AJobCountsForNobody => ["carrick-nt each_kind_of_record_has_a_limit" says "so many jobs fit"];
    /// A program goes into one job after the other, and nobody counts that.
    AnEntryOfAJobCountsForNobody => ["carrick-nt a_programs_place_in_a_job_has_a_limit" says "so much is left beside the jobs"];
}
