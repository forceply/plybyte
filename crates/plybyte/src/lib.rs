#![forbid(unsafe_code)]
//! Public facade for the versioned storage-independent API.
pub use plybyte_core::*;

#[cfg(feature = "cbvault")]
pub mod cbvault_bridge;

/// Native developer-preview database. Experimental on-disk format.
#[cfg(feature = "native")]
pub use plybyte_native::{
    advanced, CommitReceipt, DictionaryMaintenance, FragmentDiagnostics, ImportFailure,
    ImportReport, IndexOptions, MainlineMatcher, MainlineView, Mutation, MutationKey,
    NativeCapabilities, NativeDatabase, NativeOptions, ReadSnapshot, RecordHeaderProjection,
    VariationView,
};
#[cfg(all(feature = "native", feature = "cbvault"))]
pub mod native_import;
