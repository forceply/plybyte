// Neither application code nor the query type requires a wrapper.
use cbvault::query::{parse_fragment, GameDataQuery, PositionQuery};
use plybyte_core::{Cancel, Occurrences, Scope};
use plybyte_index_lab::advanced::{
    CompiledFragment, Fragment, FragmentQuery, SharedPositionQuery, Work,
};
fn main() {
    let q = GameDataQuery {
        position: Some(PositionQuery {
            look_for: parse_fragment("Pe4").unwrap(),
            include_variations: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let portable: &plybyte::metadata::MetadataQuery = &q;
    assert!(std::ptr::eq(portable, &q));
    let _compiled =
        plybyte_index_lab::advanced::records::CompiledMetadata::from_shared(portable).unwrap();
    let native = &q.position.as_ref().unwrap();
    // Compile-time identity: no From, Into, clone or new query allocation.
    let shared: &SharedPositionQuery = native;
    let public: &plybyte::fragment::PositionQuery = shared;
    assert!(std::ptr::eq(public, shared));
    assert!(std::ptr::eq(*native, shared));
    let game = plybyte_conformance::sample_game();
    let legacy = CompiledFragment::new(FragmentQuery {
        look_for: Fragment(shared.look_for.men.clone()),
        scope: Scope::AllVariations,
        ..Default::default()
    })
    .unwrap();
    let common = CompiledFragment::new_shared(shared).unwrap();
    let hits = |f: &CompiledFragment| {
        let mut v = vec![];
        f.visit_hits(
            &game,
            Occurrences::All,
            &Cancel::default(),
            &mut Work::default(),
            |h| {
                v.push(h);
                Ok(())
            },
        )
        .unwrap();
        v
    };
    let expected = hits(&legacy);
    assert!(!expected.is_empty());
    assert_eq!(hits(&common), expected);
    for h in &expected {
        let occurrence = plybyte_index_lab::advanced::occurrence_ref(h);
        assert!(occurrence.well_formed());
        assert_eq!(occurrence.variation.as_ptr(), h.variation.as_ptr());
    }
    println!(
        "identical native query type, same borrowed object, {} matching occurrence(s)",
        expected.len()
    );
}
