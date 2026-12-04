//! Synthetic test-only native 2CBH corpus.
use cbvault_fixtures::{twocbh,TempDb};
use gigachess::Board;
fn main(){
    let temp=TempDb::create("shared-api-poc");
    let mut b=twocbh::Builder::new();
    b.player("Alpha","Alice");b.player("Beta","Bob");b.tournament_with_type("Test","",0,0);
    let lines=[
        "e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4 g8f6",
        "d2d4 d7d5 c2c4 e7e6 b1c3 g8f6",
        "g1f3 d7d5 g2g3 g8f6 f1g2 c7c6",
        "c2c4 e7e5 b1c3 g8f6 g2g3 d7d5",
    ];
    let words:Vec<_>=lines.iter().map(|line|twocbh::words(&mut Board::startpos(),line)).collect();
    for i in 0..25000{
        let w=&words[if i%100==0{3}else{i%3}];
        let m=b.moves(1,w);let r=b.game(m);twocbh::set_entities(r,0,1,0);r[0x30..0x40].fill(0xff);
    }
    b.write_to(&temp);let base=temp.base();let _dir=temp.keep();println!("{}",base.display());
}
