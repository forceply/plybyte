//! Native replay attribution. Standard-start common PGN projection only.
//! SCID comparator uses the original ForcePly ordered UCI sink.
use gigachess::{
    move_event::{MoveAction, MoveEvent},
    Move,
};
use plybyte::{Cancel, GameId, NativeDatabase, Start};
use serde_json::json;
use std::{hint::black_box, path::Path, time::Instant};

struct Sink {
    hash: u64,
    moves: u64,
}
impl Sink {
    fn new() -> Self {
        Self {
            hash: 14695981039346656037,
            moves: 0,
        }
    }
    fn byte(&mut self, b: u8) {
        self.hash = (self.hash ^ u64::from(b)).wrapping_mul(1099511628211);
    }
    fn number(&mut self, n: u64) {
        for b in n.to_le_bytes() {
            self.byte(b);
        }
    }
    fn move_token(&mut self, mv: Move, facts: MoveEvent) {
        let mv = match facts.action {
            MoveAction::Piece {
                from,
                to,
                castle_rook: Some(_),
                ..
            } => Move::quiet(from, to),
            _ => mv,
        };
        let mut b = [0u8; 5];
        b[..2].copy_from_slice(&mv.from().to_alg());
        b[2..4].copy_from_slice(&mv.to().to_alg());
        let n = if mv.is_null() {
            b[..4].copy_from_slice(b"0000");
            4
        } else if let Some(p) = mv.promotion() {
            b[4] = p.char_upper().to_ascii_lowercase() as u8;
            5
        } else {
            4
        };
        self.byte(b'M');
        self.number(n as u64);
        for &x in &b[..n] {
            self.byte(x);
        }
        self.moves += 1;
    }
}
fn main() {
    let a: Vec<_> = std::env::args().collect();
    let path = Path::new(&a[1]);
    let t = Instant::now();
    let db = NativeDatabase::open(path, Default::default()).unwrap();
    let open_ns = t.elapsed().as_nanos() as u64;
    let c = Cancel::default();
    // Diagnostic only: certify the exact immutable fixture before using
    // trusted makes. This is not authorization to skip validation on an
    // arbitrary production database. Measure the certification separately.
    let t = Instant::now();
    let verified_snapshot = db
        .read(&c, |s| {
            assert_eq!(s.verify()? as u64, s.count()?);
            Ok(s.id())
        })
        .unwrap();
    let verify_ns = t.elapsed().as_nanos() as u64;
    // Independently compare final FEN of every game and every intermediate
    // FEN in a deterministic subset against checked full replay. Neither
    // transition timing nor UCI sink includes this verification.
    let t = Instant::now();
    db.read(&c, |s| {
        assert_eq!(s.id(), verified_snapshot);
        for i in 0..s.count()? {
            let v = s.mainline(GameId(i + 1))?;
            let mut checked = v.start().board()?;
            let mut fast = checked;
            let mut full = checked;
            for w in v.moves() {
                let m = Move::from_word(w);
                checked.play(m).unwrap();
                fast.make_move_fast(m);
                full.make_move_unchecked(m);
                if i % 257 == 0 {
                    assert_eq!(checked.to_fen(), fast.to_fen());
                    assert_eq!(checked.to_fen(), full.to_fen());
                }
            }
            assert_eq!(checked.to_fen(), fast.to_fen());
            assert_eq!(checked.to_fen(), full.to_fen());
        }
        Ok(())
    })
    .unwrap();
    let transition_parity_ns = t.elapsed().as_nanos() as u64;
    let mut results = serde_json::Map::new();
    for mode in [
        "raw-words",
        "fast-mainline",
        "checked-mainline",
        "trusted-fast-mainline",
        "trusted-full-mainline",
    ] {
        let mut samples = Vec::new();
        let mut expected = None;
        for r in -1..5 {
            let t = Instant::now();
            let (records, sink) = db
                .read(&c, |s| {
                    assert_eq!(s.id(), verified_snapshot);
                    let records = s.count()?;
                    let mut sink = Sink::new();
                    for i in 0..records {
                        let v = s.mainline(GameId(i + 1))?;
                        assert_eq!(v.start(), &Start::Standard);
                        sink.byte(b'G');
                        sink.number(i);
                        if mode == "raw-words" {
                            for word in v.moves() {
                                for b in word.to_le_bytes() {
                                    sink.byte(b);
                                }
                                sink.moves += 1;
                            }
                        } else {
                            let mut board = v.start().board().unwrap();
                            for word in v.moves() {
                                let mv = Move::from_word(word);
                                let facts = MoveEvent::from_validated(&board, mv)
                                    .expect("valid stored move");
                                sink.move_token(mv, facts);
                                match mode {
                                    "fast-mainline" => {
                                        board.play_fast(mv).unwrap();
                                    }
                                    "checked-mainline" => {
                                        board.play(mv).unwrap();
                                    }
                                    "trusted-fast-mainline" => {
                                        board.make_move_fast(mv);
                                    }
                                    "trusted-full-mainline" => {
                                        board.make_move_unchecked(mv);
                                    }
                                    _ => unreachable!(),
                                }
                            }
                            black_box(board);
                        }
                        sink.byte(b'Z');
                    }
                    Ok((records, sink))
                })
                .unwrap();
            let elapsed = t.elapsed().as_nanos() as u64;
            let value =
                json!({"records":records,"moves":sink.moves,"digest":format!("{:016x}",sink.hash)});
            if r < 0 {
                expected = Some(value);
            } else {
                assert_eq!(expected.as_ref(), Some(&value));
                samples.push(elapsed);
            }
        }
        results.insert(
            mode.into(),
            json!({"output":expected.unwrap(),"samples_ns":samples}),
        );
    }
    assert_eq!(
        results["fast-mainline"]["output"],
        results["checked-mainline"]["output"]
    );
    let tables = db.read(&c, |s| s.table_bytes()).unwrap();
    let original_bytes = std::fs::metadata(path).unwrap().len();
    let t = Instant::now();
    let compact_path = Path::new(&a[2]);
    db.compact_copy(compact_path).unwrap();
    let compact_ns = t.elapsed().as_nanos() as u64;
    let compact_bytes = std::fs::metadata(compact_path).unwrap().len();
    let copy = NativeDatabase::open_read_only(compact_path, Default::default()).unwrap();
    assert_eq!(
        copy.read(&c, |s| s.verify()).unwrap() as u64,
        results["fast-mainline"]["output"]["records"]
            .as_u64()
            .unwrap()
    );
    println!(
        "{}",
        json!({"open_ns":open_ns,"verify_ns":verify_ns,"transition_parity_ns":transition_parity_ns,"results":results,"physical":{"original_bytes":original_bytes,"compacted_bytes":compact_bytes,"compact_ns":compact_ns,"named_table_bytes":tables}})
    );
}
