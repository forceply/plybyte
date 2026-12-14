// External adapter, executed only in the pinned RuruChess checkout.
import {GameDatabase} from "./src/server/db/store.ts";
import {importPgnFile} from "./src/server/db/importer.ts";
import {PositionIndex} from "./src/server/db/posindex.ts";
import {Position} from "./src/core/chess.ts";
import fs from "node:fs";
import {performance} from "node:perf_hooks";
const [pgn,base,oraclePath]=process.argv.slice(2);
const oracle=JSON.parse(fs.readFileSync(oraclePath,"utf8"));
const ns=()=>process.hrtime.bigint();
let t=ns();const db=new GameDatabase(base+".sqlite",{create:true});
const imported=await importPgnFile(pgn,db,base,{maxPly:16});
if(imported.phase!=="done" || imported.errors || imported.skipped || db.count()!==oracle.all[0])throw Error(JSON.stringify(imported));
let build=Number(ns()-t);
db.close();t=ns();const reader=new GameDatabase(base+".sqlite",{reader:true});const index=new PositionIndex(base);const open=Number(ns()-t);
const workloads:any={all:()=>[reader.count(),Array.from(reader.allIds().slice(0,25))],event:()=>{const a=reader.search({event:"Event07"});return [a.length,Array.from(a.slice(0,25))]}};
for(const [label,fen] of [["root","rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"],["e4","rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"]]){
 const p=Position.fromFen(fen);workloads[label]=()=>{const a=index.edgeGameIds(p.hashHi,p.hashLo,25,false);return [a.total,Array.from(a.ids)]}
}
const results:any={};
for(const [label,fn] of Object.entries(workloads)){
 const f=fn as ()=>any;const samples=[];
 for(let i=-1;i<15;i++){
  t=ns();const v=f();const elapsed=Number(ns()-t);
  if(JSON.stringify(v)!==JSON.stringify(oracle[label]))throw Error(label+" parity "+JSON.stringify(v)+" vs "+JSON.stringify(oracle[label]));
  if(i>=0)samples.push(elapsed);
 }
 results[label]={output:oracle[label],samples_ns:samples};
}
index.close();reader.close();
console.log(JSON.stringify({engine:"ruruchess",build_ns:build,open_ns:open,results}));
