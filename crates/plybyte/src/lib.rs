#![forbid(unsafe_code)]
//! Public facade for the versioned storage-independent API.
pub use plybyte_core::{
    fen_with_variant, pgn, projection, records, Annotation, Cancel, Entity, EntityId, Error, Fact,
    Game, GameId, Header, Line, MoveWord, Node, PartialDate, Result, Score, Snapshot, Start,
    CONTRACT_VERSION,
};
/// Internal research/oracle interfaces, not a supported consumer query model.
#[cfg(feature = "research")]
#[doc(hidden)]
pub mod research {
    pub use plybyte_core::{
        Cursor, Field, Filter, Hit, Occurrences, OpeningStats, Page, PageRequest, PieceMask,
        Position, PositionQuery, Query, Row, Scope, Sort, TextMatch,
    };
    pub use plybyte_native::advanced;
    pub use plybyte_native::research::{FragmentDiagnostics, IndexOptions};
}

#[cfg(feature = "cbvault")]
pub mod cbvault_bridge;

/// Native PlyByte `.pbyte` database. Pre-1.0 format.
#[cfg(feature = "native")]
pub use plybyte_native::{
    CommitReceipt, DatabaseFactory, DictionaryMaintenance, ImportFailure, ImportReport,
    MainlineView, Mutation, MutationKey, NativeCapabilities, NativeDatabase, NativeOptions,
    OpenOptions, ProfileOptions, ReadSnapshot, StorageProfile, VariationView, DATABASE_EXTENSION,
    FORMAT_REVISION, INDEX_VERSION,
};
#[cfg(all(feature = "native", feature = "cbvault"))]
pub mod native_import;

/// Canonical storage-independent query and borrowed evidence contracts.
pub use chessdb::{
    annotation, events, parse, query, text, BorrowedHeader, BorrowedMainline, BorrowedVariations,
    Fragment, Man, MoveNumbering, OccurrenceRef, VariationLine,
};
