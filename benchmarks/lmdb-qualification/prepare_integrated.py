#!/usr/bin/env python3
"""Prepare isolated experimental integration using unchanged heed3 API and pinned C.
Never change the ordinary workspace's engine dependencies.
"""
import pathlib,sys,subprocess,re,json
src=pathlib.Path(sys.argv[1]).resolve()
sysdir=pathlib.Path(sys.argv[2]).resolve()
for rel in ("research/transactional-storage/Cargo.toml","crates/plybyte-index-lab/Cargo.toml","crates/plybyte-native/Cargo.toml"):
    if not (src/rel).exists():continue
    p=src/rel;s=p.read_text()
    s,n=re.subn(r'heed = \{ (?:version = "[^"]+"|package = "heed3", path = "[^"]+"),', 'heed = { package = "heed3", version = "=0.22.1",',s)
    assert n==1,(rel,n)
    s=re.sub(r'raw-lmdb-official = \{ package = "lmdb-master3-sys", path = "[^"]+",', 'raw-lmdb-official = { package = "lmdb-master3-sys", version = "=0.2.6",',s)
    if rel.startswith("research/"):
        # Feature unification causes the sys package to regenerate from official headers.
        if 'raw-lmdb-official =' not in s:s=s.replace('[dependencies]','[dependencies]\nraw-lmdb-official = { package = "lmdb-master3-sys", version = "=0.2.6", features = ["bindgen"] }',1)
        s+='\n[patch.crates-io]\nlmdb-master3-sys = { path = '+json.dumps(str(sysdir))+' }\n'
    p.write_text(s)
