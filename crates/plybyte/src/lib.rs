#![forbid(unsafe_code)]
//! Public facade for the versioned storage-independent API.
pub use plybyte_core::*;

#[cfg(feature = "cbvault")]
pub mod cbvault_bridge;

/// Shared native fragment vocabulary. Exact PositionQuery remains distinct.
pub mod fragment {
    pub use chessdb_core_poc::{Fragment, Man, MoveNumbering, PositionQuery, SearchOptions};
}
