// Original isolated benchmark harness, compiled only inside the external
// SCID source checkout. No SCID code is linked into ScidVault.
#ifdef main
#undef main
#endif
#include "scidbase.h"
#include <chrono>
#include <cstdint>
#include <iomanip>
#include <iostream>
#include <stdexcept>
#include <string_view>
#include <string>
#include <algorithm>

using Clock = std::chrono::steady_clock;
static uint64_t ns(Clock::time_point t) {
    return std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now()-t).count();
}
struct Sink {
    uint64_t hash = 14695981039346656037ull;
    uint64_t moves=0, comments=0, nags=0, variations=0;
    void byte(unsigned char c) { hash = (hash ^ c) * 1099511628211ull; }
    void number(uint64_t n) { for (int i=0;i<8;++i) { byte(n & 255); n >>= 8; } }
    void text(std::string_view s) { number(s.size()); for (unsigned char c:s) byte(c); }
    void annotation(const moveT* n) {
        if (!n->comment.empty()) { byte('C'); text(n->comment); ++comments; }
        // Preserve exact order and values. The comparison refuses unequal
        // attachment/order rather than equating aggregate counts.
        for (unsigned i=0;i<n->nagCount;++i) { byte('N'); number(n->nags[i]); ++nags; }
    }
    void move(const simpleMoveT& m) {
        char str[6]{};
        auto end=m.toLongNotation(str);
        // Standard UCI; upstream internally represents castle to rook.
        if (m.isCastle()) str[2]=m.isCastle()>0?'g':'c';
        byte('M'); text(std::string_view(str,end-str)); ++moves;
    }
    void fast_move(const FullMove& m) {
        char str[6]{};
        unsigned len=4;
        if (m.getFrom()==m.getTo()) {
            std::copy_n("0000",4,str);
        } else {
            str[0]=square_FyleChar(m.getFrom());
            str[1]=square_RankChar(m.getFrom());
            str[2]=m.isCastle()?(m.getTo()>m.getFrom()?'g':'c'):square_FyleChar(m.getTo());
            str[3]=square_RankChar(m.getTo());
            if (m.isPromo()) { constexpr char p[]="  qrbn "; str[len++]=p[m.getPromo()]; }
        }
        byte('M'); text(std::string_view(str,len)); ++moves;
    }
    void line(const moveT* start, bool full) {
        if (!start || !start->startMarker()) throw std::runtime_error("line start");
        if (full) annotation(start);
        for (auto n=start->next; n && !n->endMarker(); n=n->next) {
            move(n->move());
            if (full) {
                annotation(n);
                for (auto alt=n->varChild; alt; alt=alt->varChild) {
                    byte('V'); ++variations;
                    line(alt, true);
                    byte('E');
                }
            }
        }
    }
    void header(const IndexEntry& e, const TagRoster& names) {
        auto c=e.GetRaw4bitsCounts();
        const uint64_t fields[] = {
            e.GetWhite(),e.GetBlack(),e.GetEvent(),e.GetSite(),e.GetRound(),
            (c>>4)&15u,c&15u,(c>>8)&15u,uint64_t(!e.isChessStd()),
            e.GetDate(),e.GetEventDate(),e.GetWhiteElo(),e.GetBlackElo(),
            e.GetWhiteRatingType(),e.GetBlackRatingType(),e.GetRawFlags(),
            e.GetNumHalfMoves(),e.GetOffset(),e.GetLength(),e.GetStoredLineCode(),
            e.GetFinalMatSig(),e.GetResult(),e.GetEcoCode()
        };
        for (auto v:fields) number(v);
        for (int j=0;j<9;++j) number(e.GetHomePawnData()[j]);
        for (auto name:{names.white,names.black,names.event,names.site,names.round}) text(name);
    }
};
int main(int argc,char** argv) {
    if(argc!=3) return 2;
    try {
        std::string_view mode=argv[2];
        if(mode!="header" && mode!="mainline" && mode!="tree" && mode!="fast-mainline") return 2;
        auto t=Clock::now();
        scidBaseT db;
        if(db.open("SCID5",FMODE_ReadOnly,argv[1])!=OK) throw std::runtime_error("SCID open failed");
        auto open=ns(t);
        t=Clock::now();
        Sink sink;
        Game game;
        for(gamenumT i=0;i<db.numGames();++i) {
            auto e=db.getIndexEntry(i);
            sink.byte('G'); sink.number(i);
            if(mode=="header") sink.header(*e,db.tagRoster(*e));
            else {
                if(!e->isChessStd()) throw std::runtime_error("standard-only timed body workload");
                if(mode=="fast-mainline") {
                    auto view=db.getGame(e);
                    view.mainLine([&](const FullMove& m){sink.fast_move(m);return true;});
                } else {
                if(db.getGame(*e,game)!=OK) throw std::runtime_error("game decode failed at "+std::to_string(i));
                sink.line(game.movetree(), mode=="tree");
                }
            }
            sink.byte('Z');
        }
        auto scan=ns(t);
        std::cout<<"{\"records\":"<<db.numGames()<<",\"moves\":"<<sink.moves
                 <<",\"comments\":"<<sink.comments<<",\"nags\":"<<sink.nags
                 <<",\"variations\":"<<sink.variations<<",\"digest\":\""<<std::hex<<std::setw(16)<<std::setfill('0')<<sink.hash
                 <<"\",\"open_ns\":"<<std::dec<<open<<",\"scan_ns\":"<<scan<<"}\n";
        db.Close();
    } catch(const std::exception& e) {std::cerr<<e.what()<<'\n'; return 1;}
}
