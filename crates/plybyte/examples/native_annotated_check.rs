use plybyte::{cbvault_bridge::stream_annotated_pgn_projection, Cancel, Line};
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
    if args.len() != 4 {
        return Err("native-file games mainline-plies all-plies".into());
    }
    let expected: Vec<u64> = args[1..]
        .iter()
        .map(|a| a.to_str().unwrap().parse())
        .collect::<Result<_, _>>()?;
    let mut all = 0;
    let mut comments = 0;
    let mut nags = 0;
    let report = stream_annotated_pgn_projection(
        std::path::Path::new(&args[0]),
        &Cancel::default(),
        |_, g| {
            let (p, c, n) = count(&g.line);
            all += p;
            comments += c;
            nags += n;
            Ok(())
        },
    )?;
    println!(
        "{}",
        serde_json::json!({"games":report.games,"mainline_plies":report.plies,"all_plies":all,"comments":comments,"nags":nags,"skipped_non_games":report.skipped_non_games})
    );
    assert_eq!([report.games, report.plies, all], expected.as_slice());
    Ok(())
}
