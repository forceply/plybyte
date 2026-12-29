use plybyte::{cbvault_bridge::stream_playable_records, Cancel, Line};
use sha2::{Digest, Sha256};
use std::io::{BufWriter, Write};
fn count(l: &Line) -> (u64, u64, u64) {
    let mut plies = l.moves.len() as u64;
    let mut comments = l.initial_comments.len() as u64;
    let mut nags = 0;
    for n in &l.moves {
        comments += (n.annotation.before.len() + n.annotation.after.len()) as u64;
        nags += n.annotation.nags.len() as u64;
        for alt in &n.alternatives {
            let (p, c, n) = count(alt);
            plies += p;
            comments += c;
            nags += n;
        }
    }
    (plies, comments, nags)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(4..=5).contains(&args.len()) {
        return Err("native-file games mainline-plies all-plies [diagnostic-jsonl]".into());
    }
    let expected: Vec<u64> = args[1..4]
        .iter()
        .map(|a| a.to_str().unwrap().parse())
        .collect::<Result<_, _>>()?;
    let mut records = args
        .get(4)
        .map(std::fs::File::create)
        .transpose()?
        .map(BufWriter::new);
    let mut tree_hash = Sha256::new();
    let mut all = 0;
    let mut mainline = 0u64;
    let mut coverage = plybyte::cbvault_bridge::NativeCoverage::default();
    let mut comments = 0;
    let mut nags = 0;
    let report = stream_playable_records(
        std::path::Path::new(&args[0]),
        plybyte::records::Eligibility::Games,
        &Cancel::default(),
        |r| {
            coverage.accumulate(&r.coverage);
            let g = r.record.game;
            let tree = serde_json::to_vec(&(g.header.id, &g.start, &g.line))
                .map_err(|e| plybyte::Error::Io(e.to_string()))?;
            if let Some(out) = records.as_mut() {
                out.write_all(&tree)
                    .and_then(|()| out.write_all(b"\n"))
                    .map_err(|e| plybyte::Error::Io(e.to_string()))?;
            }
            tree_hash.update((tree.len() as u64).to_le_bytes());
            tree_hash.update(tree);
            mainline += g.line.moves.len() as u64;
            let (p, c, n) = count(&g.line);
            all += p;
            comments += c;
            nags += n;
            Ok(())
        },
    )?;
    if let Some(out) = records.as_mut() {
        out.flush()?;
    }
    println!(
        "{}",
        serde_json::json!({"games":report.selected,"catalogue":report,"mainline_plies":mainline,"all_plies":all,"comments":comments,"nags":nags,"coverage":coverage,"normalized_tree_sha256":format!("{:x}",tree_hash.finalize())})
    );
    assert_eq!([report.selected, mainline, all], expected.as_slice());
    Ok(())
}
