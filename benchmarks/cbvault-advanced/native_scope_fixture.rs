//! Test-only positive native analysis record fixture.
use cbvault_fixtures::{twocbh,TempDb};
use gigachess::Board;
fn main(){
    let temp=TempDb::create("p0_scope");
    let mut b=twocbh::Builder::new();
    b.player("Morphy","Paul");
    b.player("Anderssen","Adolf");
    b.tournament_with_type("Paris","FRA",0,0);
    let m=b.moves(1,&twocbh::words(&mut Board::startpos(),"e2e4 e7e5"));
    let r=b.game(m);
    twocbh::set_entities(r,0,1,0);
    r[0x30..0x40].fill(0xff);
    r[0x60..0x62].copy_from_slice(&2600u16.to_le_bytes());
    r[0x70..0x72].copy_from_slice(&2500u16.to_le_bytes());
    let m=b.moves(1,&twocbh::words(&mut Board::startpos(),"e2e4 e7e5"));
    let r=b.game(m);r[2]=2;r[0x30..0x40].fill(0xff);
    let m=b.moves(1,&twocbh::words(&mut Board::startpos(),"e2e4 e7e5"));
    let r=b.game(m);r[0]|=0x80;r[0x30..0x40].fill(0xff);
    let m=b.moves(1,&twocbh::words(&mut Board::startpos(),""));
    let r=b.game(m);r[2]=3;r[0x30..0x40].fill(0xff);
    b.write_to(&temp);
    let base=temp.base();
    let _dir=temp.keep();
    println!("{}",base.display());
}
