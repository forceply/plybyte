#!/usr/bin/env python3
"""Verify small original special-position release assets, without republishing them."""
import hashlib,json,pathlib,subprocess,sys
root=pathlib.Path("benchmarks/upstream")
expanded=json.loads((root/"special-expanded-v3.manifest.json").read_text())
coverage=json.loads((root/"special-ctg-coverage-v3.manifest.json").read_text())
assets={"special-expanded-v3.pgn":expanded["sha256"],
        "special-ctg-standard-v3.pgn":expanded["standard_ctg_source"]["sha256"],
        "special-ctg-coverage-v3.pgn":coverage["sha256"]}
dest=pathlib.Path(sys.argv[1]);dest.mkdir(parents=True,exist_ok=False)
for name,expected in assets.items():
    path=dest/name
    url="https://github.com/itshak/cbvault/releases/download/benchmark-corpus-20261125-v1/"+name
    subprocess.run(["curl","--fail","--location","--retry","3",url,"-o",str(path)],check=True)
    actual=hashlib.sha256(path.read_bytes()).hexdigest()
    if actual!=expected:raise SystemExit(f"checksum mismatch: {name}")
print(json.dumps(assets,indent=2))
