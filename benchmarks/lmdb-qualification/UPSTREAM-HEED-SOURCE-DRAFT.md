# Draft: maintained official LMDB release dependency for heed3

Not submitted; owner authorization required.

## Official-release support for heed3

Request a maintained sys release pinned to upstream LMDB 1.0.3 (d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402), rather than development 0.9.90 source. Preserve C license and notices, reproducible generated bindings, explicit native version provenance, data and lock ABI checks, and expose supported page-size/integrity APIs. Consider unique links metadata after compatibility review. Normal Cargo consumers must not need a workspace patch or installed native library. Lab evidence: 47232409078 private sparse registry (not crates.io), 47227401499 typed/raw native checks. No publication or upstream submission authorized.

## Reproduction and acceptance
Use the pristine sources and hashes in upstream.json, prepare_official_binding.py and prepare_integrated.py. The private sparse-registry experiment (47232409078) demonstrates normal dependency resolution with a separately packaged sys crate, without workspace patches. It does not make the package publicly available. The requested upstream release must pass normal external Cargo install, exact native-version/ABI checks, 4 KiB file interchange, and symbol coexistence. Review OpenLDAP Public License 2.8 notices and links metadata before publishing. Do not require a maintained high-level wrapper fork.
