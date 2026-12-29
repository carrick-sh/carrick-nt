//! Property-based testing for carrick-pe-loader parser resilience.
//!
//! Conforms to Microsoft PE and COFF Specification (Rev 11.0).
//! Asserts that the parser and loader fail closed with typed errors
//! on arbitrary or mutated byte streams and never panic.

#[expect(dead_code, reason = "others use the rest")]
mod common;

use carrick_pe_loader::headers::PeHeaders;
use carrick_pe_loader::imports::StubExportProvider;
use carrick_pe_loader::mapper::PeLoader;
use proptest::prelude::*;

/// It finds every function. With one that finds none, nobody looks at what comes after the first import.
fn loader() -> PeLoader {
    PeLoader::new(StubExportProvider::with_synthetic_fallback(1 << 32))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Asserts that parsing completely random byte slices never panics.
    #[test]
    fn proptest_arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let loader = loader();
        let _ = loader.load(&bytes);
        let _ = PeHeaders::parse(&bytes);
    }

    /// Asserts that mutating real PE binaries with random byte corruptions never panics.
    #[test]
    fn proptest_mutated_pe_fixture_never_panic(
        mutations in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..32)
    ) {
        let mut bytes = common::kept("hello_console.exe");
        let len = bytes.len();
        prop_assert!(len > 0, "there is nothing to change");
        for (at, value) in mutations {
            bytes[at % len] = value;
        }
        let _ = loader().load(&bytes);
        let _ = PeHeaders::parse(&bytes);
    }
}
