"""Three controlled application-level arms in a disposable checkout.

Baseline: untouched pinned Heed3. Optimized: inlining hints only.
Direct: byte-table FFI specialization inside Heed's existing txn owner.
The last arm is NOT a complete replacement driver; cursor/range/index
adapter and transaction management remain Heed. All share actual semantic
code and compiler profile. No production source files are edited.
"""
import argparse,hashlib,json,os,pathlib,platform,shutil,statistics,subprocess,time
HERE=pathlib.Path(__file__).resolve().parent
ROOT=HERE.parents[1]
DIRECT_METHODS=r'''
// P6 experimental byte-only calls; transaction/environment checks retained.
impl Database<types::Bytes, types::Bytes> {
    /// P6 research-only direct byte lookup, borrowed from normal mmap txn.
    #[inline(always)]
    pub fn p6_get<'txn>(&self, txn: &'txn RoTxn, key: &[u8]) -> Result<Option<&'txn [u8]>> {
        assert_eq_env_db_txn!(self, txn);
        let mut k=ffi::MDB_val{mv_size:key.len(),mv_data:key.as_ptr() as *mut _};
        let mut v=mem::MaybeUninit::<ffi::MDB_val>::uninit();
        let rc=unsafe{ffi::mdb_get(txn.txn_ptr().as_mut(),self.dbi,&mut k,v.as_mut_ptr())};
        match mdb_result(rc) {
            Ok(()) => {
                let v=unsafe{v.assume_init()};
                if v.mv_size==0 {Ok(Some(&[]))}
                else {Ok(Some(unsafe{std::slice::from_raw_parts(v.mv_data.cast(),v.mv_size)}))}
            }
            Err(e) if e.not_found()=>Ok(None),
            Err(e)=>Err(e.into()),
        }
    }
    /// P6 research-only direct byte write; ordinary durable txn unchanged.
    #[inline(always)]
    pub fn p6_put(&self, txn: &mut RwTxn, key:&[u8], value:&[u8])->Result<()> {
        assert_eq_env_db_txn!(self,txn);
        let mut k=ffi::MDB_val{mv_size:key.len(),mv_data:key.as_ptr() as *mut _};
        let mut v=ffi::MDB_val{mv_size:value.len(),mv_data:value.as_ptr() as *mut _};
        unsafe{mdb_result(ffi::mdb_put(txn.txn_ptr().as_mut(),self.dbi,&mut k,&mut v,0))?;}
        Ok(())
    }
}
'''
TABLE_WRAPPER=r'''
#[derive(Clone,Copy)]
struct Table(Kv<Bytes,Bytes>);
impl std::ops::Deref for Table {
    type Target=Kv<Bytes,Bytes>;
    fn deref(&self)->&Self::Target {&self.0}
}
impl Table {
    #[inline(always)]
    fn get<'a>(&self,t:&'a RoTxn,k:&[u8])->heed::Result<Option<&'a[u8]>>{self.0.p6_get(t,k)}
    #[inline(always)]
    fn put(&self,t:&mut RwTxn,k:&[u8],v:&[u8])->heed::Result<()>{self.0.p6_put(t,k,v)}
}
'''
def run(cmd,**kw):
    return subprocess.run([str(x) for x in cmd],check=True,**kw)
def sha(path):
    with path.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def configure(root,arm,originals):
    dbfile=root/"vendor/heed3/src/databases/database.rs"
    ufile=root/"crates/plybyte-native/src/unified_api.rs"
    db,unified=originals
    if arm!="baseline":
        for method in ("get<'a, 'txn>","put<'a>","iter<'txn>"):
            needle="    pub fn "+method
            assert db.count(needle)==1
            db=db.replace(needle,"    #[inline(always)]\n"+needle)
    if arm=="direct":
        db+=DIRECT_METHODS
        assert unified.count("type Table = Kv<Bytes, Bytes>;")==1
        unified=unified.replace("type Table = Kv<Bytes, Bytes>;",TABLE_WRAPPER)
        a="env.create_database::<Bytes, Bytes>(t, Some(n)).map_err(io)"
        assert unified.count(a)==1
        unified=unified.replace(a,"env.create_database::<Bytes, Bytes>(t, Some(n)).map(Table).map_err(io)")
        a='.ok_or_else(|| bad("missing table"))'
        assert unified.count(a)==1
        unified=unified.replace(a,'.map(Table)\n                '+a)
        assert unified.count("table: self.tables.index,")==7
        unified=unified.replace("table: self.tables.index,","table: self.tables.index.0,")
    dbfile.write_text(db);ufile.write_text(unified)
    return {"heed_database_sha256":sha(dbfile),"native_api_sha256":sha(ufile)}
def main():
    p=argparse.ArgumentParser();p.add_argument("--tier",choices=("smoke","rich","standard"),required=True);p.add_argument("--corpus",type=pathlib.Path,required=True);p.add_argument("--scratch",type=pathlib.Path,required=True);p.add_argument("--output",type=pathlib.Path,required=True);p.add_argument("--build-only",action="store_true");a=p.parse_args()
    out=a.output.resolve();out.mkdir(parents=True,exist_ok=True);scratch=a.scratch.resolve();scratch.mkdir(parents=True,exist_ok=False)
    tree=scratch/"source";tree.mkdir()
    with subprocess.Popen(["git","archive","HEAD"],cwd=ROOT,stdout=subprocess.PIPE) as proc:
        run(["tar","-x","-C",tree],stdin=proc.stdout);assert proc.wait()==0
    example=tree/"crates/plybyte-native/examples/p6_workflow.rs";example.parent.mkdir(exist_ok=True)
    shutil.copyfile(HERE/"workflow_probe.rs",example)
    originals=tuple((tree/p).read_text() for p in ("vendor/heed3/src/databases/database.rs","crates/plybyte-native/src/unified_api.rs"))
    target=scratch/"target"
    env=dict(os.environ,CARGO_TARGET_DIR=str(target),CARGO_INCREMENTAL="0",CARGO_BUILD_JOBS="2")
    manifest=json.loads((ROOT/"benchmarks/upstream/native-manifest.json").read_text())["tiers"][a.tier]
    n=manifest["games"];source=a.corpus.resolve()/"native"/(manifest["stem"]+".2cbh")
    if not a.build_only:assert json.loads((a.corpus/"verified.json").read_text())==manifest["members"]
    report={"tier":a.tier,"games":n,"source_archive_sha256":manifest["sha256"],"git":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),"platform":platform.platform(),"rustc":subprocess.check_output(["rustc","-Vv"],text=True),"arms":{}}
    order=("baseline","optimized","direct") if a.tier=="smoke" else ("direct","baseline","optimized") if a.tier=="rich" else ("optimized","direct","baseline")
    expected=None
    for arm in order:
        print("ARM",arm,flush=True)
        hashes=configure(tree,arm,originals)
        run(["cargo","build","--release","--locked","-p","plybyte-cli"],cwd=tree,env=env,timeout=3600)
        run(["cargo","build","--release","--locked","-p","plybyte-native","--example","p6_workflow"],cwd=tree,env=env,timeout=3600)
        if a.build_only:continue
        row={"sources":hashes,"stages":{}}
        report["arms"][arm]=row
        work=scratch/"data";work.mkdir();db=work/"db";compacted=work/"compacted"
        cli=target/"release/plybyte"
        def call(label,*args):
            t=time.perf_counter_ns()
            result=subprocess.check_output([str(cli),*map(str,args)],text=True,timeout=14400)
            row["stages"][label]={"ns":time.perf_counter_ns()-t,"result":json.loads(result)}
        try:
            call("create","create",db,"compact")
            call("bulk-import","import",db,source)
            assert row["stages"]["bulk-import"]["result"]["committed"]==n
            for stage,coverage in (("advanced-build","advanced"),("metadata-build","metadata,advanced"),("exact-build","reference")):
                call(stage,"indexes",db,coverage)
            row["database_bytes"]=db.stat().st_size
            with (out/(arm+".jsonl")).open("w") as f:
                run([target/"release/examples/p6_workflow",db,compacted,n],stdout=f,timeout=14400)
            rows=[json.loads(x) for x in (out/(arm+".jsonl")).read_text().splitlines()]
            v=next(x for x in rows if x["kind"]=="verification")
            sig={k:v[k] for k in ("signature","before","after","final_record","verified","reader_snapshot_preserved")}
            if expected is None:expected=sig
            assert sig==expected,(arm,sig,expected)
            row["verification"]=v
            row["profile"]=next(x for x in rows if x["kind"]=="profile")
            timings={}
            for item in rows:
                if item["kind"]=="timing":timings.setdefault(item["operation"],[]).append(item["ns"])
            row["median_ns"]={k:statistics.median(v[1:] if k in ("random-game-1024","sequential-record-scan","exact-position","opening-aggregate","advanced-fragment") else v) for k,v in timings.items()}
            row["samples"]={k:len(v) for k,v in timings.items()}
            (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
        finally:shutil.rmtree(work)
    if not a.build_only:
        report["semantic_equality"]=True
        (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
if __name__=="__main__":main()
