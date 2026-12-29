import pathlib
import tomllib
root=pathlib.Path(__file__).resolve().parent
registry="registry+https://github.com/rust-lang/crates.io-index"
for role,pins in {
    "current":{"plybyte":("0.4.0","99fb876273ea228b00828321196e2934b68c154739ba5c3e9c02adfe61f6b0c7"),"scidvault":("0.3.1","546ca6e3bf33c0f68a799a81ed568cb53032f3a5bf55fd2186278503fa401545"),"gigachess":("0.6.1","5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f"),"pgnvault-core":("0.4.1","eead62be2d818474542d0c86118c09c04bcac3e20fcd31df858c07d11d10998a"),"pgnvault-driver":("0.4.1","a1dca9230f1374e5a11c6c2b6c3bae649837697a39dd40e94a9ee9471ab037fe")},
    "legacy-cbvault":{"cbvault":("0.9.1","eeb1775bcda476d61b20f8e2b016bed8feb896fd2f700705c0c6dc567e1272d7"),"gigachess":("0.6.0","3b09ff077ebd66cddb3a28e73fc522fce514b41f7322c371d50dd74d60deca77")}
}.items():
    rows=tomllib.loads((root/role/"Cargo.lock").read_text())["package"]
    assert not any(p.get("source","").startswith("git+") for p in rows)
    for n,(v,h) in pins.items():
        p=[r for r in rows if r["name"]==n]
        assert len(p)==1 and (p[0]["version"],p[0]["checksum"],p[0]["source"])==(v,h,registry),(role,n,p)
    if role=="current":
        assert not any(p["name"].startswith("cbvault") for p in rows)
    print(role, "published registry identity verified")
