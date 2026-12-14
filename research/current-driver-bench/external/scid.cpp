// Original external benchmark adapter. Compile in the pinned GPL SCID checkout only.
#ifdef main
#undef main
#endif
#include "scidbase.h"
#include "searchpos.h"
// Upstream declaration, without Tcl UI-only type dependencies.
errorT search_index(const scidBaseT*, HFilter&, int, const char**, const Progress&);
#include <chrono>
#include <iostream>
#include <stdexcept>
#include <vector>
#include <string>
using Clock=std::chrono::steady_clock;
static auto ns(Clock::time_point t){return std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now()-t).count();}
static void check(bool ok,const char* msg){if(!ok) throw std::runtime_error(msg);}
int main(int argc,char**argv){
 try{
  if(argc!=4)return 2;
  std::string mode=argv[1],family=argv[2];scidBaseT db;
  auto t=Clock::now();
  if(mode=="import"){
   check(db.open(family,FMODE_Create,argv[3])==OK,"create");
   std::string error;
   check(db.importGames(ICodecDatabase::PGN,"common.pgn",Progress{},error)==OK,"import");
   auto n=db.numGames();db.Close();
   std::cout<<"{\"games\":"<<n<<",\"import_ns\":"<<ns(t)<<"}\n";return 0;
  }
  check(mode=="query","mode");
  check(db.open(family,FMODE_ReadOnly,argv[3])==OK,"open");auto open=ns(t);
  std::cout<<"{\"engine\":\"official-scid\",\"open_ns\":"<<open<<",\"results\":{";
  for(int w=0;w<4;w++){
   const char* label[]={"all","event","root","e4"};
   std::vector<long long> samples;
   std::vector<gamenumT> expected;
   size_t expectedCount=0;
   for(int r=-1;r<15;r++){
    auto begin=Clock::now();
    Filter storage(db.numGames());HFilter f(&storage);
    if(w==1){
     const char* args[]={"-event","\"Event07\""};
     check(search_index(&db,f,2,args,Progress{})==OK,"metadata");
    }else if(w>=2){
     Position p;
     const char* fen=w==2?"rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1":"rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
     check(p.ReadFromFEN(fen)==OK,"fen");
     SearchPos search(p);check(search.setFilter(db,f,Progress{}),"position search");
    }
    size_t count=f.size();std::vector<gamenumT> ids;
    for(auto i:f){if(ids.size()==25)break;ids.push_back(i+1);}
    auto elapsed=ns(begin);
    if(r==-1){expected=ids;expectedCount=count;}
    else{check(ids==expected && count==expectedCount,"unstable result");samples.push_back(elapsed);}
   }
   if(w)std::cout<<",";
   std::cout<<"\""<<label[w]<<"\":{\"output\":["<<expectedCount<<",[";
   for(size_t i=0;i<expected.size();i++){if(i)std::cout<<",";std::cout<<expected[i];}
   std::cout<<"]],\"samples_ns\":[";
   for(size_t i=0;i<samples.size();i++){if(i)std::cout<<",";std::cout<<samples[i];}
   std::cout<<"]}";
  }
  std::cout<<"},\"micro\":{";
  // Native open-handle count and first-25 filter page are distinct.
  // Compiler barrier prevents loop-invariant hoisting of the constant count.
  constexpr int batch=1024;
  for(int w=0;w<2;w++){
   std::vector<long long> samples;
   const auto expected=db.numGames();
   for(int r=0;r<30;r++){
    auto begin=Clock::now();
    for(int i=0;i<batch;i++){
     asm volatile("" : : "g"(&db) : "memory");
     if(w==0){
      auto n=db.numGames();asm volatile("" : : "g"(n) : "memory");
     }else{
      Filter storage(db.numGames());HFilter f(&storage);
      size_t n=f.size();std::vector<gamenumT> ids;
      for(auto id:f){if(ids.size()==25)break;ids.push_back(id+1);}
      asm volatile("" : : "g"(n), "g"(ids.data()), "g"(ids.size()) : "memory");
     }
    }
    samples.push_back(ns(begin));
   }
   if(w)std::cout<<",";
   std::cout<<"\""<<(w?"scoped_page":"scoped_native_count")<<"\":{\"output\":";
   if(w){
    Filter storage(db.numGames());HFilter f(&storage);
    std::cout<<"["<<f.size()<<",[";
    size_t n=0;for(auto id:f){if(n==25)break;if(n++)std::cout<<",";std::cout<<id+1;}
    std::cout<<"]]";
   }else{std::cout<<expected;}
   std::cout<<",\"batch\":"<<batch<<",\"batch_samples_ns\":[";
   for(size_t i=0;i<samples.size();i++){if(i)std::cout<<",";std::cout<<samples[i];}
   std::cout<<"]}";
  }
  std::cout<<"}}\n";
 }catch(const std::exception&e){std::cerr<<e.what()<<"\n";return 1;}
}
