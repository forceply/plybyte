#!/usr/bin/env python3
"""Unpublished alternate-registry rehearsal of an upstream official sys release.
The consumer has no patch, path, git or system LMDB dependency. The local
registry is a deliberate simulation, not a crates.io publication.
"""
import hashlib,http.server,json,pathlib,shutil,subprocess,sys,tarfile,threading,tomllib,urllib.request,tempfile
HERE=pathlib.Path(__file__).resolve().parent
sys.path.insert(0,str(HERE))
from prepare_official_binding import prepare
out=pathlib.Path(sys.argv[1]).resolve();out.mkdir()
temp=tempfile.TemporaryDirectory(prefix="plybyte-external-registry-");work=pathlib.Path(temp.name)
archives={}
entries={}
def hashfile(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def fetch(url):
    with urllib.request.urlopen(url,timeout=60) as f:return f.read()
def idx(name):
    n=name.lower()
    return n if len(n)>3 and "/" in n else ("1/"+n if len(n)==1 else "2/"+n if len(n)==2 else "3/"+n[0]+"/"+n if len(n)==3 else n[:2]+"/"+n[2:4]+"/"+n)
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path=self.path.lstrip("/")
        try:
            if path=="config.json":
                data=json.dumps({"dl":f"http://127.0.0.1:{self.server.server_port}/crate/{{crate}}/{{version}}","api":None}).encode()
            elif path.startswith("crate/"):
                _,n,v=path.split("/")
                data=archives[(n,v)].read_bytes() if (n,v) in archives else fetch(f"https://static.crates.io/crates/{n}/{n}-{v}.crate")
            else:
                name=path.rsplit("/",1)[-1]
                try:data=fetch("https://index.crates.io/"+path)
                except urllib.error.HTTPError as e:
                    if e.code!=404 or name not in entries:raise
                    data=b""
                if name in entries:data=data.rstrip(b"\n")+b"\n"+json.dumps(entries[name],separators=(",",":")).encode()+b"\n"
            self.send_response(200);self.send_header("Content-Length",str(len(data)));self.end_headers();self.wfile.write(data)
        except Exception as e:
            self.send_error(getattr(e,"code",502),str(e))
    def log_message(self,*args):pass
server=http.server.ThreadingHTTPServer(("127.0.0.1",0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
index=f"sparse+http://127.0.0.1:{server.server_port}/"
def conf(p):
    d=p/".cargo";d.mkdir(exist_ok=True)
    (d/"config.toml").write_text('[registries.qualification]\nindex = '+json.dumps(index)+'\n')
def run(*cmd,cwd):
    print("RUN",*cmd,flush=True)
    return subprocess.check_output(list(map(str,cmd)),cwd=cwd,text=True)
def package(p,name,version,registry=False):
    cmd=["cargo","package","--allow-dirty","--no-verify"]
    if registry:cmd+=["--registry","qualification"]
    print(run(*cmd,cwd=p))
    f=p/"target/package"/f"{name}-{version}.crate";assert f.is_file()
    dst=out/f.name;shutil.copyfile(f,dst);archives[name,version]=dst
    with tarfile.open(dst) as t:
        m=tomllib.loads(t.extractfile(f"{name}-{version}/Cargo.toml").read().decode())
    # Registry metadata is derived from Cargo's normalized manifest. The
    # hypothetical release is available only on this localhost index.
    deps=[]
    def add(section,kind,target=None):
        for alias,dep in section.items():
            d={"version":dep} if isinstance(dep,str) else dep
            assert "path" not in d and "git" not in d
            e={"name":alias,"req":d["version"],"features":d.get("features",[]),"optional":d.get("optional",False),"default_features":d.get("default-features",True),"target":target,"kind":kind,"registry":None}
            if "package" in d:e["package"]=d["package"]
            deps.append(e)
    for t,k in [("dependencies","normal"),("build-dependencies","build"),("dev-dependencies","dev")]:
        add(m.get(t,{}),k)
        for target,val in m.get("target",{}).items():add(val.get(t,{}),k,target)
    entries[name]={"name":name,"vers":version,"deps":deps,"cksum":hashfile(dst),"features":m.get("features",{}),"yanked":False,"links":m["package"].get("links"),"v":2}
    return m
try:
    native=work/"native";prepare(native)
    m=native/"Cargo.toml";s=m.read_text().replace('version = "0.2.6"','version = "0.2.999"',1)
    # Build-generated declarations go in OUT_DIR, never registry source.
    s=s.replace('default = []','default = ["bindgen"]',1)
    s=s.replace('license = "Apache-2.0"','license = "Apache-2.0 AND OLDAP-2.8"')
    m.write_text(s)
    # Preserve normalized package manifest but remove stale original metadata
    # from the downloaded archive so cargo package generates it anew.
    for f in ("Cargo.toml.orig",".cargo_vcs_info.json",".cargo-ok","Cargo.lock"):
        p=native/f
        if p.exists():p.unlink()
    p=native/"bindgen.rs";s=p.read_text().replace('PathBuf::from(&env::var("CARGO_MANIFEST_DIR").unwrap());\n    out_path.push("src");','PathBuf::from(&env::var("OUT_DIR").unwrap());')
    p.write_text(s)
    p=native/"src/lib.rs";p.write_text(p.read_text().replace('include!("bindings.rs");','#[cfg(feature = "bindgen")]\ninclude!(concat!(env!("OUT_DIR"), "/bindings.rs"));\n#[cfg(not(feature = "bindgen"))]\ncompile_error!("qualification package requires bindgen");'))
    # In package verification the path is not writable; generated code stays
    # in target. Original source snapshots and licenses are shipped unchanged.
    (native/"OFFICIAL-PROVENANCE.json").write_text((HERE/"upstream.json").read_text())
    conf(native)
    package(native,"lmdb-master3-sys","0.2.999")
    lib=work/"lib";lib.mkdir();(lib/"src").mkdir();conf(lib)
    (lib/"Cargo.toml").write_text('''[package]
name = "plybyte-lmdb-distribution-probe"
version = "0.0.1"
edition = "2021"
description = "Unpublished PlyByte official native distribution rehearsal"
license = "MIT"

[dependencies]
heed = { package = "heed3", version = "=0.23.1", default-features = false, registry = "qualification" }
native = { package = "lmdb-master3-sys", version = "=0.2.999", registry = "qualification" }
''')
    (lib/"src/lib.rs").write_text('''use heed::{types::Bytes, CommitOrAbort, EnvOpenOptions};
pub fn version()->String {
    let v=heed::lmdb_version();
    assert_eq!(native::MDB_VERSION_MAJOR,1);
    assert_eq!(native::MDB_VERSION_MINOR,0);
    assert_eq!(native::MDB_VERSION_PATCH,3);
    format!("{}.{}.{}",v.major,v.minor,v.patch)
}
pub fn roundtrip(path:&std::path::Path)->Result<(),Box<dyn std::error::Error>> {
    std::fs::create_dir(path)?;
    let env=unsafe{EnvOpenOptions::new().max_dbs(2).map_size(16*1024*1024).open(path)?};
    let tx=env.write_txn()?;
    let db=env.create_databases_and_commit(tx,|dbo,tx|->Result<_,heed::Error>{
        let db=dbo.create_database::<Bytes,Bytes>(tx,Some("headers"))?;
        db.put(tx,b"game",b"verified")?;
        Ok(CommitOrAbort::<_,()>::Commit(db))
    })?.unwrap_commit();
    let tx=env.read_txn()?;
    assert_eq!(db.get(&tx,b"game")?,Some(&b"verified"[..]));
    drop(tx);env.prepare_for_closing().wait();
    Ok(())
}
''')
    package(lib,"plybyte-lmdb-distribution-probe","0.0.1",True)
    consumer=work/"external-consumer";consumer.mkdir();(consumer/"src").mkdir();conf(consumer)
    (consumer/"Cargo.toml").write_text('''[package]
name="external-consumer"
version="0.0.1"
edition="2021"
[dependencies]
plybyte-lmdb-distribution-probe={version="=0.0.1",registry="qualification"}
''')
    (consumer/"src/main.rs").write_text('''fn main(){
    assert_eq!(plybyte_lmdb_distribution_probe::version(),"1.0.3");
    plybyte_lmdb_distribution_probe::roundtrip(std::path::Path::new("fixture-db")).unwrap();
    println!("official LMDB 1.0.3 external registry roundtrip passed");
}
''')
    # Exact dependency tree and archive hashes are retained.
    print(run("cargo","run","--release",cwd=consumer))
    tree=run("cargo","tree","--locked",cwd=consumer)
    (out/"consumer-tree.txt").write_text(tree)
    lock=tomllib.loads((consumer/"Cargo.lock").read_text())
    native_rows=[p for p in lock["package"] if p["name"]=="lmdb-master3-sys"]
    assert len(native_rows)==1 and native_rows[0]["version"]=="0.2.999" and native_rows[0]["checksum"]==hashfile(archives["lmdb-master3-sys","0.2.999"])
    shutil.copyfile(consumer/"Cargo.lock",out/"consumer.lock")
    assert all(p.get("source","").startswith(("registry+","sparse+")) for p in lock["package"] if p["name"]!="external-consumer")
    shutil.copyfile(consumer/"Cargo.toml",out/"consumer-manifest.toml")
    (out/"report.json").write_text(json.dumps({"native":"1.0.3","simulation":True,"consumer_verified":True,"archives":{p.name:hashfile(p) for p in archives.values()}},indent=2))
finally:
    server.shutdown();temp.cleanup()
