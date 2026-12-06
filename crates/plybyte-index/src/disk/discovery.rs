//! Deterministic bounded-memory frequent-position discovery.
//! Misra-Gries counters use exact semantic keys, never fingerprints.
use super::*;
const MAX_CANDIDATES: usize = 65536;
#[derive(Clone, Copy, Debug)]
pub struct DiscoveryOptions {
    pub counters: usize,
    pub select: usize,
    pub min_lower_bound: u64,
}
impl Default for DiscoveryOptions {
    fn default() -> Self {
        Self {
            counters: 4096,
            select: 32,
            min_lower_bound: 128,
        }
    }
}
#[derive(Clone, Debug)]
pub struct DiscoveredPosition {
    /// Complete collision-free position identity.
    pub compact_key: [u8; 40],
    /// Guaranteed lower bound, not an exact frequency.
    pub lower_bound: u64,
}
#[derive(Clone, Debug)]
pub struct HotPlan {
    id: SnapshotId,
    selected: Vec<DiscoveredPosition>,
    observations: u64,
    decrement_rounds: u64,
    peak_counters: usize,
    game_count: u64,
    unselected_upper_bound: u64,
}
impl HotPlan {
    pub fn snapshot(&self) -> SnapshotId {
        self.id
    }
    pub fn selected(&self) -> &[DiscoveredPosition] {
        &self.selected
    }
    pub fn observations(&self) -> u64 {
        self.observations
    }
    pub fn error_bound(&self) -> u64 {
        self.decrement_rounds
    }
    pub fn peak_counters(&self) -> usize {
        self.peak_counters
    }
    /// Every position not in the selected plan has at most this many observations.
    pub fn unselected_upper_bound(&self) -> u64 {
        self.unselected_upper_bound
    }
    pub fn game_count(&self) -> u64 {
        self.game_count
    }
    pub(super) fn keys(&self) -> Vec<Key> {
        self.selected.iter().map(|p| Key(p.compact_key)).collect()
    }
}
/// Discover on the same immutable snapshot that will be built, using a replayable
/// source. A second pass builds the complete index; this plan is only an optimization.
/// For every key true_count is within [residual, residual + decrement_rounds].
/// Any untracked key has true_count <= decrement_rounds; unselected tracked keys
/// may be hotter. No false match can be introduced by an approximate frequency.
pub fn discover_hot_positions<'a>(
    id: SnapshotId,
    games: impl IntoIterator<Item = &'a Game>,
    options: DiscoveryOptions,
    cancel: &Cancel,
) -> Result<HotPlan> {
    if options.counters == 0
        || options.counters > MAX_CANDIDATES
        || options.select == 0
        || options.select > hot_stream::MAX_KEYS
        || options.select > options.counters
        || options.min_lower_bound == 0
    {
        return Err(Error::Invalid("invalid hot discovery limits".into()));
    }
    let mut counters = BTreeMap::<Key, u64>::new();
    let (mut observations, mut decrement_rounds, mut game_count) = (0u64, 0u64, 0u64);
    let mut peak_counters = 0usize;
    let mut previous = None;
    for g in games {
        cancel.check()?;
        if previous.is_some_and(|p| p >= g.header.id) {
            return Err(Error::Invalid(
                "discovery requires strictly ascending game IDs".into(),
            ));
        }
        previous = Some(g.header.id);
        game_count = game_count
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("game count overflow".into()))?;
        walk(g, Scope::AllVariations, cancel, |k, _| {
            observations = observations
                .checked_add(1)
                .ok_or_else(|| Error::Invalid("observation count overflow".into()))?;
            if let Some(n) = counters.get_mut(&k) {
                *n += 1;
            } else if counters.len() < options.counters {
                counters.insert(k, 1);
                peak_counters = peak_counters.max(counters.len());
            } else {
                decrement_rounds += 1;
                counters.retain(|_, n| {
                    *n -= 1;
                    *n != 0
                });
            }
            Ok(())
        })?;
    }
    cancel.check()?;
    let mut selected: Vec<_> = counters
        .into_iter()
        .map(|(k, lower_bound)| DiscoveredPosition {
            compact_key: k.0,
            lower_bound,
        })
        .collect();
    selected.sort_unstable_by(|a, b| {
        b.lower_bound
            .cmp(&a.lower_bound)
            .then_with(|| a.compact_key.cmp(&b.compact_key))
    });
    let keep = selected
        .iter()
        .take(options.select)
        .take_while(|p| p.lower_bound >= options.min_lower_bound)
        .count();
    let unselected_upper_bound =
        decrement_rounds.saturating_add(selected.get(keep).map_or(0, |p| p.lower_bound));
    selected.truncate(keep);
    Ok(HotPlan {
        id,
        selected,
        observations,
        decrement_rounds,
        peak_counters,
        game_count,
        unselected_upper_bound,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_discovery_guarantees_and_determinism() {
        let c = Cancel::default();
        let id = SnapshotId {
            source: [61; 16],
            generation: 1,
        };
        let mut counts = BTreeMap::<Key, u64>::new();
        let mut games = vec![];
        let base = plybyte_conformance::sample_game();
        for i in 0..1000u64 {
            let mut g = base.clone();
            g.header.id = GameId(i + 1);
            if i % 3 == 0 {
                g.start = Start::Fen {
                    fen: "4k3/8/8/8/8/8/8/4K3 w - - 0 1".into(),
                    chess960: false,
                };
                g.line.moves.clear();
                g.header.mainline_plies = 0;
            }
            walk(&g, Scope::AllVariations, &c, |k, _| {
                *counts.entry(k).or_default() += 1;
                Ok(())
            })
            .unwrap();
            games.push(g);
        }
        let opts = DiscoveryOptions {
            counters: 8,
            select: 8,
            min_lower_bound: 1,
        };
        let plan = discover_hot_positions(id, &games, opts, &c).unwrap();
        let again = discover_hot_positions(id, &games, opts, &c).unwrap();
        assert_eq!(plan.observations(), counts.values().sum::<u64>());
        assert!(plan.peak_counters() <= 8);
        assert_eq!(plan.game_count(), 1000);
        assert_eq!(
            plan.selected()
                .iter()
                .map(|p| (p.compact_key, p.lower_bound))
                .collect::<Vec<_>>(),
            again
                .selected()
                .iter()
                .map(|p| (p.compact_key, p.lower_bound))
                .collect::<Vec<_>>()
        );
        let limited =
            discover_hot_positions(id, &games, DiscoveryOptions { select: 1, ..opts }, &c).unwrap();
        for (k, n) in counts {
            if !limited.selected().iter().any(|p| p.compact_key == k.0) {
                assert!(n <= limited.unselected_upper_bound());
            }
            let estimate = plan
                .selected()
                .iter()
                .find(|p| p.compact_key == k.0)
                .map_or(0, |p| p.lower_bound);
            assert!(estimate <= n && n <= estimate + plan.error_bound());
        }
        assert!(plan
            .selected()
            .iter()
            .any(|p| p.compact_key == Key::of(&games[0].start.board().unwrap()).0));
        assert!(matches!(
            discover_hot_positions(id, games.iter().rev(), opts, &c),
            Err(Error::Invalid(_))
        ));
        c.cancel();
        assert!(matches!(
            discover_hot_positions(id, &games, opts, &c),
            Err(Error::Cancelled)
        ));
    }
}

#[cfg(test)]
#[test]
fn discovered_build_rejects_mismatch_before_manifest() {
    let c = Cancel::default();
    let id = SnapshotId {
        source: [71; 16],
        generation: 1,
    };
    let mut g = plybyte_conformance::sample_game();
    g.line.moves.clear();
    g.header.mainline_plies = 0;
    let games: Vec<_> = (1..=130)
        .map(|i| {
            let mut g = g.clone();
            g.header.id = GameId(i);
            g
        })
        .collect();
    let plan = discover_hot_positions(id, &games, DiscoveryOptions::default(), &c).unwrap();
    let limits = BuildLimits {
        max_scratch_bytes: 1,
        max_partition_records: 1,
    };
    let mut manifest = false;
    let result = build_disk_hybrid_discovered(
        id,
        games[..129].iter().cloned(),
        &std::env::temp_dir(),
        limits,
        (DiskBuildOptions::default(), &plan),
        &c,
        |k, _| {
            manifest |= k == MANIFEST;
            Ok(())
        },
    );
    assert!(matches!(result, Err(Error::Conflict)));
    assert!(!manifest);
    let mut other = id;
    other.generation += 1;
    assert!(matches!(
        build_disk_hybrid_discovered(
            other,
            games.iter().cloned(),
            &std::env::temp_dir(),
            limits,
            (DiskBuildOptions::default(), &plan),
            &c,
            |_, _| panic!("write on generation mismatch")
        ),
        Err(Error::Conflict)
    ));
}
