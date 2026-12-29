#!/usr/bin/env python3
"""Verify real normalized crate archives and compile an independent consumer.

The local patches refer exclusively to the unpacked publication archives.
A registry-only install is a separate post-publication gate.
"""
import argparse
import hashlib
import json
import pathlib
import shutil
import subprocess
import tarfile
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("stage", type=pathlib.Path)
    p.add_argument("output", type=pathlib.Path)
    p.add_argument("--manifest-only", action="store_true")
    a = p.parse_args()
    stage, out = a.stage.resolve(), a.output.resolve()
    out.mkdir(parents=True, exist_ok=False)
    report = json.loads((stage / "preflight.json").read_text())
    versions, order = report["versions"], report["order"]
    unpacked = out / "archives"
    unpacked.mkdir()
    packages = []
    paths = {}
    for name in order:
        version = versions[name]
        archive = stage / "target/package" / f"{name}-{version}.crate"
        with tarfile.open(archive) as t:
            t.extractall(unpacked, filter="data")
        d = unpacked / f"{name}-{version}"
        paths[name] = d
        m = tomllib.loads((d / "Cargo.toml").read_text())
        assert m["package"]["name"] == name and m["package"]["version"] == version
        for container in [m, *m.get("target", {}).values()]:
            for section in ("dependencies", "build-dependencies"):
                for key, dep in container.get(section, {}).items():
                    dep = {"version": dep} if isinstance(dep,str) else dep
                    assert not ({"path", "git", "workspace"} & dep.keys()), (name,key,dep)
                    logical = dep.get("package", key)
                    if logical in versions:
                        assert dep["version"] == "=" + versions[logical], (name,key,dep)
        assert (d / "README.md").is_file(), name
        assert any(f.name.startswith("LICENSE") for f in d.iterdir()), name
        packages.append({"name":name, "version":version,
                         "bytes":archive.stat().st_size,
                         "sha256":hashlib.sha256(archive.read_bytes()).hexdigest()})
    result = {**report, "archives": packages, "normalized_manifests": True,
              "external_archive_consumer_verified": False}
    (out / "report.json").write_text(json.dumps(result, indent=2) + "\n")
    if a.manifest_only:
        return
    consumer = out / "consumer"
    (consumer / "src").mkdir(parents=True)
    patches = "[patch.crates-io]\n" + "\n".join(
        name+"={path="+json.dumps(str(path))+"}" for name,path in paths.items()) + "\n"
    deps = "\n".join(name+"="+json.dumps("="+versions[name])
                     for name in ("gigachess","chessdb","cbvault"))
    (consumer / "Cargo.toml").write_text(
        '[package]\nname="coordinated-archive-consumer"\nversion="0.0.0"\nedition="2024"\n'
        '[dependencies]\n'+deps+'\nplybyte={version="='+versions["plybyte"]+'",features=["cbvault"]}\n'+patches)
    (consumer / "src/main.rs").write_text(r"""
use chessdb::query as q;
use plybyte::{Cancel, ProfileOptions, NativeDatabase, NativeOptions};
use std::io::Cursor as Input;
fn main() {
    let fen="4k3/8/8/8/8/8/8/4K3 w - - 0 1";
    let a=gigachess::fen::parse_fen_with_variant(fen,gigachess::Variant::Standard).unwrap();
    let b=gigachess::fen::parse_fen_with_variant(fen,gigachess::Variant::Chess960).unwrap();
    assert_ne!(q::ExactPosition::from_board(&a),q::ExactPosition::from_board(&b));
    use q::annotation::{Criterion,Inventory,Predicate,Scope};
    let query=q::Query::new(q::Expr::atom(q::RecordAtom::Annotation(Predicate{
        scope:Scope::Any,criterion:Criterion::WholeWord("marker".into())
    }))).with_annotation_inventory(Inventory::StoredLogical);
    // Compile-time nominal identity across every public entry point.
    let _: &cbvault::query::native_expression::contracts::Query=&query;
    let _: &plybyte::native_query::Query=&query;
    let c=Cancel::default();
    let path=std::path::PathBuf::from(std::env::args_os().nth(1).unwrap());
    let db=NativeDatabase::create(&path,ProfileOptions::BALANCED,NativeOptions{
        map_bytes:128*1024*1024,max_read_age:std::time::Duration::from_secs(30)
    }).unwrap();
    let pgn="[Result \"*\"]\n\n1. e4 {marker} *\n\n[Result \"*\"]\n\n1. d4 *\n";
    assert_eq!(db.import_pgn(Input::new(pgn),2,&c).unwrap().committed,2);
    db.read(&c,|s|{
        let p=s.shared_query_page(&query,&q::PageRequest::new(10).unwrap().with_total())?;
        assert_eq!(p.exact_total,Some(1));
        assert_eq!(p.ids[0].0,1);
        assert!(s.shared_query_page(&query.clone().with_annotation_inventory(Inventory::NativeSource),
            &q::PageRequest::new(10).unwrap()).is_err());
        Ok(())
    }).unwrap();
    db.close();
    println!("nominal shared types, explicit Chess960, annotation inventory and native import passed");
}
""")
    shutil.copyfile(stage / "Cargo.lock", consumer / "Cargo.lock")
    def run(*args):
        subprocess.run(list(map(str,args)), check=True)
    manifest = consumer / "Cargo.toml"
    run("cargo","metadata","--format-version","1","--manifest-path",manifest)
    run("cargo","run","--locked","--manifest-path",manifest,"--",out/"test.pbyte")
    result["external_archive_consumer_verified"]=True
    (out / "report.json").write_text(json.dumps(result,indent=2)+"\n")
    # Independently install both real binary packages from their normalized
    # archives, with patches only to other unpublished archive contents.
    installed = out/"installed"
    for name in ("cbvault-cli","plybyte-cli"):
        config = out/f"{name}.toml"
        config.write_text("[patch.crates-io]\n"+"\n".join(
            n+"={path="+json.dumps(str(path))+"}" for n,path in paths.items() if n!=name)+"\n")
        cli = paths[name]
        shutil.copyfile(stage/"Cargo.lock", cli/"Cargo.lock")
        run("cargo","metadata","--config",config,"--format-version","1","--manifest-path",cli/"Cargo.toml")
        run("cargo","install","--locked","--config",config,"--path",cli,"--root",installed)
    def exe(name):
        p=installed/"bin"/name
        return p if p.exists() else p.with_suffix(".exe")
    run(exe("cbvault"),"search","--help")
    run(__import__("sys").executable,ROOT/"scripts/native-preview-cli.py",exe("plybyte"))
    result["external_archive_consumer_verified"]=True
    result["both_cli_installs_verified"]=True
    result["registry_only_resolution"]="requires separately authorized publication"
    (out/"report.json").write_text(json.dumps(result,indent=2)+"\n")

if __name__=="__main__":
    main()
