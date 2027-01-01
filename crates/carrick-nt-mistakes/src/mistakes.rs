//! What can go wrong in this crate, and who notices.
carrick_wire::mistakes! {
    /// The kernel is built while the test's clock runs. On a busy machine the first mistake after a change is an error then, and the second run is green.
    TheClockRunsWhileAKernelIsBuilt => ["carrick-nt-mistakes a_kernel_is_built_before_the_clock_starts" says "nobody builds it before"];
}
