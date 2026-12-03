//! Cross-platform read-only qualification of a fixture published on Unix.
use plybyte_core::*;
use plybyte_sealed_experiment::{ReadStrategy, Sealed};
use sha2::{Digest, Sha256};
use std::path::Path;
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    let root = Path::new(&args[1]);
    let c = Cancel::default();
    let mut digests = Vec::new();
    let mut games = 0u64;
    for strategy in [
        ReadStrategy::LegacySeek,
        ReadStrategy::Positioned,
        ReadStrategy::Buffered,
    ] {
        let r = Sealed::open_with(root, strategy)?;
        games = r.verify(&c)?.games;
        let mut hash = Sha256::new();
        r.stream(&c, &mut |g| {
            assert_eq!(r.game(g.header.id, &c)?, g);
            serde_json::to_writer(&mut hash, &g).map_err(|e| Error::Io(e.to_string()))?;
            hash.update(b"\n");
            Ok(())
        })?;
        digests.push(format!("{:x}", hash.finalize()));
    }
    assert!(digests.windows(2).all(|d| d[0] == d[1]));
    #[cfg(not(unix))]
    {
        let unused = root.join("never-created");
        assert!(!unused.exists());
        let sid = SnapshotId {
            source: [3; 16],
            generation: 1,
        };
        assert!(matches!(
            plybyte_sealed_experiment::create(&unused, sid, 0, std::iter::empty(), &c),
            Err(Error::Unsupported(_))
        ));
        assert!(!unused.exists());
        assert!(matches!(
            plybyte_sealed_experiment::append(root, sid, std::iter::empty(), &c),
            Err(Error::Unsupported(_))
        ));
        assert!(matches!(
            plybyte_sealed_experiment::compact(root, sid, &c),
            Err(Error::Unsupported(_))
        ));
    }
    println!(
        "{}",
        serde_json::json!({"games":games,"canonical_sha256":digests[0]})
    );
    Ok(())
}
