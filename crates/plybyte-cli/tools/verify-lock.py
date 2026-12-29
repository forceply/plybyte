import pathlib,tomllib
root=pathlib.Path(__file__).resolve().parents[1]
rows=tomllib.loads((root/"Cargo.lock").read_text())["package"]
pins={"plybyte":("0.4.0","99fb876273ea228b00828321196e2934b68c154739ba5c3e9c02adfe61f6b0c7"),
      "cbvault":("0.10.0","3ddc2d883598e2dc094142999ae44b6792f11a7e57027fcf7112e0d2a81dd966"),
      "cbvault-format":("0.10.0","4d1c5ac49f08620bd202130da40d4562bc919bc82371f1700c450172c8bd6c76"),
      "cbvault-chess":("0.10.0","2172252f5400b23cde6b5919e22b9f153b37cebdc78ac95314ffaefde0419182"),
      "gigachess":("0.6.1","5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f"),
      "pgnvault-core":("0.4.1","eead62be2d818474542d0c86118c09c04bcac3e20fcd31df858c07d11d10998a"),
      "pgnvault-driver":("0.4.1","a1dca9230f1374e5a11c6c2b6c3bae649837697a39dd40e94a9ee9471ab037fe"),
      "chessdb":("0.5.0","24e2f57de6b29ffaa7cb43b5bca9afb8718a28c8cc5dbad07f354d1e3bb84682")}
for n,(v,h) in pins.items():
 p=[x for x in rows if x["name"]==n]
 assert len(p)==1 and (p[0]["version"],p[0]["checksum"],p[0]["source"])==(v,h,"registry+https://github.com/rust-lang/crates.io-index"),(n,p)
assert all(x["name"]=="plybyte-cli" or x.get("source","").startswith("registry+") for x in rows)
print("one exact published registry identity; no Git or path dependencies")
