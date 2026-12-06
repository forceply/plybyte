#![forbid(unsafe_code)]
//! Public facade for the versioned storage-independent API.
pub use plybyte_core::*;

#[cfg(feature = "cbvault")]
pub mod cbvault_bridge;

/// Native developer-preview database. Experimental on-disk format.
#[cfg(feature = "native")]
pub use plybyte_native::{
    advanced, CommitReceipt, DictionaryMaintenance, FragmentDiagnostics, ImportFailure,
    ImportReport, IndexOptions, MainlineView, Mutation, MutationKey, NativeCapabilities,
    NativeDatabase, NativeOptions, ReadSnapshot, VariationView,
};
#[cfg(all(feature = "native", feature = "cbvault"))]
pub mod native_import;

/// Shared native fragment vocabulary. Exact PositionQuery remains distinct.
pub mod fragment {
    pub use chessdb_core_poc::{Fragment, Man, MoveNumbering, PositionQuery, SearchOptions};
}

/// The same concrete portable metadata query accepted by CBVault.
pub mod metadata {
    pub use chessdb_core_poc::metadata::*;
    pub use chessdb_core_poc::parse::{parse_fragment, parse_range};
}
pub use chessdb_core_poc::{BorrowedRecords, OccurrenceRef};

/// Coordinated expression API, experimental; legacy APIs are adapters.
pub use chessdb_core_poc::{query as native_query, BorrowedVariations, VariationLine};
