# Draft only — maintainer discussion, not posted

We are developing PlyByte, a separate native chess database using LMDB,
and experimenting with shared Rust query types and reusable chess
database semantics between CBVault and PlyByte, analogous to our
shared use of GigaChess. CBVault remains independently optimized and
read-only; ordinary development and contributions should continue.
The experimental branch will not be merged until practical maturity,
semantic/performance qualification, migration documentation and explicit
maintainer approval. Existing CTG and ChessBase-specific capabilities
remain native. We intend to consolidate any justified breaking changes
into a deliberate future minor release rather than repeatedly disrupt
users. Reviews of shared query semantics, borrowed record access,
occurrence identities and existing user requirements are welcome;
there is no request to change current contributor workflows.
