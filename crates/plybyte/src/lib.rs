#![forbid(unsafe_code)]
//! Public facade for the versioned storage-independent API.
pub use plybyte_core::*;

#[cfg(feature = "cbvault")]
pub mod cbvault_bridge;

/// Native developer-preview database. Experimental on-disk format.
#[cfg(feature = "native")]
pub use plybyte_native::{
    advanced, DictionaryMaintenance, FragmentDiagnostics, ImportFailure, ImportReport,
    IndexOptions, MainlineView, Mutation, NativeDatabase, NativeOptions, ReadSnapshot,
};
#[cfg(all(feature = "native", feature = "cbvault"))]
pub mod native_import;
