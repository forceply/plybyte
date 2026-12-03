import json,pathlib,hashlib,shutil,sys,tarfile,urllib.request,io
root=pathlib.Path(__file__).resolve().parent
def prepare(out):
    out=pathlib.Path(out).resolve()
    assert not out.exists()
    prov=json.loads((root/"bindings-provenance.json").read_text())["lmdb-master3-sys"]
    v=prov["version"];name=f"lmdb-master3-sys-{v}"
    b=urllib.request.urlopen(f"https://static.crates.io/crates/lmdb-master3-sys/{name}.crate",timeout=60).read()
    assert hashlib.sha256(b).hexdigest()==prov["crate_sha256"]
    out.mkdir()
    with tarfile.open(fileobj=io.BytesIO(b)) as t:
        for item in t.getmembers():
            rel=pathlib.PurePosixPath(item.name).relative_to(name)
            assert not rel.is_absolute() and ".." not in rel.parts
            if item.isdir():continue
            assert item.isfile()
            if rel.parts[0]=="lmdb":continue
            p=out.joinpath(*rel.parts);p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(t.extractfile(item).read())
    native=out/"lmdb/libraries/liblmdb";native.mkdir(parents=True)
    manifest=json.loads((root/"upstream.json").read_text())["1.0.3"]
    for name,h in manifest["files"].items():
        source=root/"upstream/1.0.3"/name
        assert hashlib.sha256(source.read_bytes()).hexdigest()==h
        shutil.copy2(source,native/name)
    p=out/"build.rs";s=p.read_text();needle='.file(lmdb.join("midl.c"))'
    assert needle in s
    s=s.replace(needle,needle+'\n        .file(lmdb.join("module.c"))')
    # 1.0's module loader on Linux. On macOS dlopen is in libSystem.
    s=s.replace('    builder.compile("liblmdb.a")','    if cfg!(target_os = "linux") { println!("cargo:rustc-link-lib=dl"); }\n    builder.compile("liblmdb.a")')
    p.write_text(s)
    # New official error constants need signed C int, not unsigned.
    p=out/"bindgen.rs";s=p.read_text()
    s=s.replace('fn int_macro(&self, name: &str, _value: i64) -> Option<IntKind> {','fn int_macro(&self, name: &str, value: i64) -> Option<IntKind> {\n        if value < 0 { return Some(IntKind::Int); }')
    p.write_text(s)
    print(out)
if __name__=="__main__":prepare(sys.argv[1])
