#!/usr/bin/env python3
"""Verify all registry crates byte-for-byte against the approved release bundle."""
import hashlib
import json
from pathlib import Path
import sys
import urllib.request

bundle=Path(sys.argv[1])
manifest=json.loads((bundle/"manifest.json").read_text(encoding="utf-8"))
version=manifest["version"]
names=("plybyte-core","plybyte-lmdb-sys","plybyte-heed3","plybyte-index","plybyte-native","plybyte")
for n in names:
    file=bundle/"cargo"/f"{n}-{version}.crate"
    local=file.read_bytes()
    sha=hashlib.sha256(local).hexdigest()
    req=urllib.request.Request(f"https://crates.io/api/v1/crates/{n}/{version}",headers={"User-Agent":"PlyByte release verification (https://github.com/forceply/plybyte)"})
    with urllib.request.urlopen(req,timeout=30) as response:
        info=json.load(response)["version"]
    assert not info["yanked"] and info["checksum"]==sha,n
    with urllib.request.urlopen(f"https://static.crates.io/crates/{n}/{n}-{version}.crate",timeout=30) as response:
        assert response.read()==local,n
    print(n,version,sha,"verified")
