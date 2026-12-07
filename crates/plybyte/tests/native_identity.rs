#![cfg(all(feature = "native", feature = "cbvault"))]
// One canonical nominal type through the real importer dependency graph.
// Compilation fails if either adapter resolves a distinct ChessDB crate.
use plybyte::query::{Cancellation, PageRequest, Query, QuerySession};
#[test]
fn both_native_sessions_use_one_contract() {
    fn accepts<S: QuerySession>(s: &S, q: &Query) -> Result<plybyte::query::Page, S::Error> {
        s.page(q, &PageRequest::new(1).unwrap(), Cancellation::default())
    }
    let _ = accepts::<plybyte::ReadSnapshot<'_>>;
    let _ = accepts::<cbvault::query::NativeQuerySession<'_>>;
    let query = Query::new(plybyte::query::Expr::True);
    let _: &cbvault::query::contracts::Query = &query;
    let _: &plybyte::query::Query = &query;
}
