//! Separate CBVault PGN-expressible annotation projection, not mainline timings.
use plybyte::cbvault_bridge::stream_annotated_pgn_projection;
use plybyte_core::*;
use plybyte_sealed_experiment::{create_from_producer, ReadStrategy, Sealed};
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path, time::Instant};

#[derive(Default, PartialEq, Eq, Debug)]
struct Counts {
    games: u64,
    mainline: u64,
    all: u64,
    comments: u64,
    nags: u64,
}
impl Counts {
    fn line(&mut self, l: &Line) {
        self.all += l.moves.len() as u64;
        self.comments += l.initial_comments.len() as u64;
        for n in &l.moves {
            self.comments += (n.annotation.before.len() + n.annotation.after.len()) as u64;
            self.nags += n.annotation.nags.len() as u64;
            for alt in &n.alternatives {
                self.line(alt);
            }
        }
    }
    fn game(&mut self, g: &Game) {
        self.games += 1;
        self.mainline += u64::from(g.header.mainline_plies);
        self.line(&g.line);
    }
}
fn digest(full: &mut Sha256, tree: &mut Sha256, g: &Game) -> Result<()> {
    serde_json::to_writer(&mut *full, g).map_err(|e| Error::Io(e.to_string()))?;
    full.update(b"\n");
    let b = serde_json::to_vec(&(g.header.id, &g.start, &g.line))
        .map_err(|e| Error::Io(e.to_string()))?;
    tree.update((b.len() as u64).to_le_bytes());
    tree.update(b);
    Ok(())
}
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let path = Path::new(&a[1]);
    let dest = Path::new(&a[2]);
    let expected: [u64; 3] = [
        a[3].parse().unwrap(),
        a[4].parse().unwrap(),
        a[5].parse().unwrap(),
    ];
    let sha = &a[6];
    assert_eq!(sha.len(), 64);
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .ok_or(Error::Invalid("native extension".into()))?;
    if !matches!(ext, "cbh" | "2cbh") {
        return Err(Error::Invalid("native extension".into()));
    }
    let h = Sha256::digest(format!("native-annotated-pgn-v1/{ext}:{sha}").as_bytes());
    let mut source = [0u8; 16];
    source.copy_from_slice(&h[..16]);
    let c = Cancel::default();
    let (mut input, mut tree, mut mapping) = (Sha256::new(), Sha256::new(), Sha256::new());
    let mut counts = Counts::default();
    let t = Instant::now();
    create_from_producer(
        dest,
        SnapshotId {
            source,
            generation: 1,
        },
        expected[0],
        &c,
        |emit| {
            let report = stream_annotated_pgn_projection(path, &c, |id, g| {
                counts.game(&g);
                digest(&mut input, &mut tree, &g)?;
                writeln!(mapping, "{},{}", g.header.id.0, id.0)
                    .map_err(|e| Error::Io(e.to_string()))?;
                emit(g)
            })?;
            if [counts.games, counts.mainline, counts.all] != expected
                || report.games != counts.games
                || report.plies != counts.mainline
            {
                return Err(Error::Corrupt(format!(
                    "annotated source counts: {counts:?}"
                )));
            }
            Ok(())
        },
    )?;
    let seal_ns = t.elapsed().as_nanos();
    let r = Sealed::open_with(dest, ReadStrategy::Buffered)?;
    let t = Instant::now();
    assert_eq!(r.verify(&c)?.games, expected[0]);
    let verify_ns = t.elapsed().as_nanos();
    let t = Instant::now();
    let (mut output, mut read_tree) = (Sha256::new(), Sha256::new());
    let mut actual = Counts::default();
    r.stream(&c, &mut |g| {
        actual.game(&g);
        digest(&mut output, &mut read_tree, &g)
    })?;
    assert_eq!(counts, actual);
    let sha = format!("{:x}", input.finalize());
    let tree_sha = format!("{:x}", tree.finalize());
    assert_eq!(sha, format!("{:x}", output.finalize()));
    assert_eq!(tree_sha, format!("{:x}", read_tree.finalize()));
    println!(
        "{}",
        serde_json::json!({"fixture":"native-annotated-pgn-v1","format":ext,"games":counts.games,"mainline_plies":counts.mainline,"all_plies":counts.all,"comments":counts.comments,"nags":counts.nags,"canonical_sha256":sha,"normalized_tree_sha256":tree_sha,"mapping_sha256":format!("{:x}",mapping.finalize()),"archive_sha256":a[6],"seal_ns":seal_ns,"verify_ns":verify_ns,"stream_digest_ns":t.elapsed().as_nanos(),"scope":"CBVault PGN-expressible annotation projection; exact full logical store equality, not raw native annotation fidelity"})
    );
    Ok(())
}
