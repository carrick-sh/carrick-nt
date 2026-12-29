//! Differential black-box oracle harness and receipt verification.
//!
//! Subsystems:
//! - `receipt`: committed oracle observation schema (`oracle-receipt-v1.json`).
//! - `comparator`: differential conformance evaluator comparing Carrick runs against receipts.
//! - `harness`: automated Windows container test capture harness.
//! - `runs`: whether several runs of a program said the same.
//! - `answers`: the recordings that GitHub's Windows machine makes.
//! - `beside`: whether two kernels did the same for a program, if the clock cut one of them.
//! - `asked`: whether real Windows has been asked about each function that our libraries offer.

pub mod answers;
pub mod asked;
pub mod beside;
pub mod census;
pub mod comparator;
pub mod harness;
#[cfg(carrick_planted)]
pub mod mistakes;
pub mod programs;
pub mod receipt;
pub mod runs;

pub use census::{
    build_census_report, generate_markdown_report, parse_api_set_name, scan_binary_bytes,
    scan_binary_file, ApiSetContract, ApiSetGroup, CensusError, CensusReport, DiscoveredImport,
    FirstTargets, ProgramCensus, RankedImport,
};
pub use comparator::{ComparisonMismatch, ExecutionObservation, ReceiptComparator};
pub use harness::{
    classify_infrastructure_error, execute_capture, generate_execution_plan, CaptureConfig,
    ExecutionPlan, HarnessError, DEFAULT_PINNED_NANOSERVER_IMAGE,
};
pub use receipt::{
    compute_sha256, OracleHostInfo, OracleReceipt, ReceiptExecution, ReceiptMetadata,
    ORACLE_RECEIPT_SCHEMA_V1,
};
