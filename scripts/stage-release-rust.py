#!/usr/bin/env python3
"""Stage registry-shaped Cargo sources without changing the development workspace."""
import argparse,json,pathlib,shutil,subprocess,tomllib
ROOT=pathlib.Path(__file__).resolve().parents[1]
ORDER=[
 ("vendor/lmdb-master3-sys","plybyte-lmdb-sys"),
 ("vendor/heed3","plybyte-heed3"),
 ("crates/plybyte-core","plybyte-core"),
 ("crates/plybyte-index-lab","plybyte-index"),
 ("crates/plybyte-native","plybyte-native"),
 ("crates/plybyte","plybyte"),
 ("crates/plybyte-cli","plybyte-cli"),
]
DESCRIPTIONS=[
 "Official LMDB bindings for PlyByte (preview support)",
 "Heed3 compatibility packaging for PlyByte",
 "Logical chess database records and query contracts",
 "Chess position matching and native indexing primitives",
 "Transactional native chess database implementation",
 "Native chess database library with transactional editing and advanced search",
 "Command-line tools for PlyByte chess databases",
]
def literal(x):
    if isinstance(x,dict):return "{"+", ".join(json.dumps(k)+" = "+literal(v) for k,v in x.items())+"}"
    if isinstance(x,list):return "["+", ".join(map(literal,x))+"]"
    return json.dumps(x,ensure_ascii=False)
def dump(p,d):
    p.write_text("\n".join(json.dumps(k)+" = "+literal(v) for k,v in d.items())+"\n",encoding="utf-8")
def stage(dest, *, version=None, external=None, validate=True):
    """Stage the original preview, or a coordinated registry-shaped workspace."""
    external = external or {}
    dest.mkdir(parents=True,exist_ok=False)
    root=tomllib.loads((ROOT/"Cargo.toml").read_text())["workspace"]
    version=version or root["package"]["version"]
    names={tomllib.loads((ROOT/p/"Cargo.toml").read_text())["package"]["name"]:n for p,n in ORDER}
    for (path,name),description in zip(ORDER,DESCRIPTIONS):
        src=ROOT/path;dst=dest/name;dst.mkdir()
        for p in src.iterdir():
            if p.name in ("src","lmdb","build.rs","bindgen.rs") or p.name.startswith("LICENSE"):
                if p.is_dir():shutil.copytree(p,dst/p.name)
                else:shutil.copyfile(p,dst/p.name)
        m=tomllib.loads((src/"Cargo.toml").read_text())
        old=m["package"]["name"]
        for k,v in list(m["package"].items()):
            if isinstance(v,dict) and v.get("workspace"):m["package"][k]=root["package"][k]
        m["package"].update(name=name,version=version,description=description,repository="https://github.com/itshak/plybyte",homepage="https://github.com/itshak/plybyte",readme="README.md",autoexamples=False,autotests=False,autobenches=False)
        m["package"].pop("publish",None)
        m["package"].pop("documentation",None)
        for k in ("example","test","bench","dev-dependencies"):m.pop(k,None)
        def deps(container):
            container.pop("dev-dependencies",None)
            for kind in ("dependencies","build-dependencies"):
                for key,v in list(container.get(kind,{}).items()):
                    if isinstance(v,dict) and v.get("workspace"):
                        extra={k:w for k,w in v.items() if k!="workspace"}
                        w=root["dependencies"][key]
                        v=({"version":w} if isinstance(w,str) else dict(w))|extra
                    if isinstance(v,dict) and v.get("package",key) in names:
                        dep=names[v.get("package",key)]
                        v=dict(v);v["path"]="../"+dep;v["version"]="="+version
                        if dep!=key:v["package"]=dep
                    # Coordinated release rehearsal: all native public dependencies
                    # resolve to the same versioned sibling crates, not Git pins.
                    dep_key = v.get("package", key) if isinstance(v, dict) else key
                    if dep_key in external:
                        dep, dep_version = external[dep_key]
                        v = dict(v) if isinstance(v, dict) else {}
                        for field in ("git", "rev", "branch", "tag", "registry"):
                            v.pop(field, None)
                        v.update(path="../"+dep, version="="+dep_version)
                        if dep != key:
                            v["package"] = dep
                    if isinstance(v,dict) and "path" in v:assert "version" in v,(name,key,v)
                    container[kind][key]=v
        deps(m)
        for t in m.get("target",{}).values():deps(t)
        if name=="plybyte-index":
            m["lib"]={"name":"plybyte_index_lab"}
            m["features"].pop("persistent",None)
            m["dependencies"].pop("redb",None)
            m["lints"]={"rust":{"unexpected_cfgs":{"level":"warn","check-cfg":['cfg(feature, values("persistent"))']}}}
        if name=="plybyte-heed3":
            p=dst/"build.rs";p.write_text(p.read_text().replace('"heed3" =>','"heed3" | "plybyte-heed3" =>'))
        if name=="plybyte-lmdb-sys":
            m["package"]["links"]="plybyte_lmdb"
            m["package"]["license"]="Apache-2.0 AND OLDAP-2.8"
            m["features"]["default"]=["bindgen"]
            for n in ("mdb.c","midl.c","module.c","lmdb.h","midl.h","LICENSE"):
                assert (dst/"lmdb/libraries/liblmdb"/n).read_bytes()==(ROOT/"benchmarks/lmdb-qualification/upstream/1.0.3"/n).read_bytes(),n
        m["package"]["rust-version"]="1.97"
        dump(dst/"Cargo.toml",m)
        if not path.startswith("vendor/"):shutil.copyfile(ROOT/"LICENSE",dst/"LICENSE")
        else:shutil.copyfile(ROOT/"vendor/PROVENANCE.md",dst/"NATIVE-PROVENANCE.md")
        (dst/"README.md").write_text(f"# {name}\n\n{description}.\n\nExperimental pre-1.0 API and physical database format. Keep canonical JSONL backups. No physical backward compatibility promise. Official LMDB 1.0.3, Heed3 0.22.1 packaging snapshot. Support crates are implementation details. See https://github.com/itshak/plybyte for source and documentation.\n",encoding="utf-8")
    dump(dest/"Cargo.toml",{"workspace":{"resolver":"2","members":[n for _,n in ORDER]}})
    if validate and version == "0.3.0":
        # The coordinated eleven-crate rehearsal is deliberately separate.
        # This path produces the final seven-crate publication bundle only
        # after the original source manifests use the published CBVault.
        for _,name in ORDER:
            m=tomllib.loads((dest/name/"Cargo.toml").read_text())
            for container in [m,*m.get("target",{}).values()]:
                for kind in ("dependencies","build-dependencies"):
                    for key,v in container.get(kind,{}).items():
                        if isinstance(v,dict):
                            assert not ({"git","rev","branch","tag"} & v.keys()), (name,key,"registry dependency required")
                            if "path" in v:
                                assert v["path"] in {"../"+n for _,n in ORDER}, (name,key,v)
        for dep,expected in (("cbvault","=0.5.0"),("cbvault-format","=0.5.0")):
            v=tomllib.loads((dest/"plybyte/Cargo.toml").read_text())["dependencies"][dep]
            assert v["version"]==expected and "path" not in v,(dep,v)
    if validate:
        lock=(ROOT/"release/Cargo.lock").read_bytes()
        (dest/"Cargo.lock").write_bytes(lock)
        subprocess.run(["cargo","metadata","--locked","--format-version","1","--manifest-path",str(dest/"Cargo.toml")],stdout=subprocess.DEVNULL,check=True)
    print("staged",version,[n for _,n in ORDER])
if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("destination",type=pathlib.Path)
    stage(p.parse_args().destination.resolve())
