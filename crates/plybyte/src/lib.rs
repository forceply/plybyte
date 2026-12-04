#![forbid(unsafe_code)]
//! Public facade for the versioned storage-independent API.
pub use plybyte_core::*;

#[cfg(feature = "cbvault")]
pub mod cbvault_bridge;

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
