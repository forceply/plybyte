#!/usr/bin/env python3
"""Apply the experiment only to scratch copies. Pin exact released CBVault
and preserve the native scanner/replay/compiler algorithm. No upstream writes.
"""
import argparse,pathlib,subprocess
HERE=pathlib.Path(__file__).resolve().parent
p=argparse.ArgumentParser()
p.add_argument("cbvault",type=pathlib.Path)
p.add_argument("plybyte",type=pathlib.Path)
a=p.parse_args()
cb=a.cbvault.resolve();pb=a.plybyte.resolve()
def rewrite(p,old,new):
    s=p.read_text()
    assert old in s,(p,old)
    p.write_text(s.replace(old,new,1))
def dep(p,name,path):
    rewrite(p,"[dependencies]","[dependencies]\n"+name+' = { path = "'+str(path)+'" }')
# Extract actual public CBVault field layout, not a parallel model. The
# shared file is committed and its provenance can be verified from source.
pos=cb/"crates/cbvault/src/query/position.rs"
s=pos.read_text()
start=s.index("/// What may stand")
end=s.index("/// One board compiled")
assert "pub struct PositionQuery" in s[start:end]
expected=s[start:end].replace("    fn swapped(self)", "    pub fn swapped(self)").replace("pub(crate) fn validate(&self) -> Result<(), super::QueryError>", "pub fn validate(&self) -> Result<(), ValidationError>").replace("use super::QueryError::{Invalid, Unsupported};","use ValidationError::{Invalid, Unsupported};")
assert expected in (HERE/"src/lib.rs").read_text(), "CBVault query extraction differs from pinned source"
pos.write_text(s[:start]+"pub use chessdb_core_poc::{Man, Fragment, MoveNumbering, PositionQuery};\n\n"+s[end:])
# Private validator now uses shared validation error; public CBVault
# GameDataQuery::validate and its error type are unchanged.
rewrite(pos,"Err(crate::query::QueryError::Unsupported(_))","Err(chessdb_core_poc::ValidationError::Unsupported(_))")
m=cb/"crates/cbvault/src/query/mod.rs"
rewrite(m,"/// The result of compiling or running a query.",'''impl From<chessdb_core_poc::ValidationError> for QueryError {
    fn from(e:chessdb_core_poc::ValidationError)->Self {
        match e {
            chessdb_core_poc::ValidationError::Invalid(s)=>Self::Invalid(s),
            chessdb_core_poc::ValidationError::Unsupported(s)=>Self::Unsupported(s),
        }
    }
}

/// The result of compiling or running a query.''')
scan=cb/"crates/cbvault/src/query/scan.rs"
s=scan.read_text();i=s.index("/// How to run a search.");j=s.index("/// Every game of ",i)
scan.write_text(s[:i]+'''pub use chessdb_core_poc::SearchOptions;
/// Native search membership and completion counters.
pub type Found = chessdb_core_poc::Membership<u32>;

// Optional static-dispatch trait directly on the native Database.
impl chessdb_core_poc::ReadSearch<GameDataQuery> for Database {
    type Id=u32;
    type Error=QueryError;
    #[inline]
    fn search(&self,q:&GameDataQuery,opts:SearchOptions<'_>)->QueryResult<Found>{
        search_with(self,q,opts)
    }
}

'''+s[j:])
manifest=cb/"crates/cbvault/Cargo.toml"
dep(manifest,"chessdb-core-poc",HERE)
# P3: same shared borrowed board lists; compiled masks and scalar settings
# only. No allocation of another query or copying its Vecs.
manifest=pb/"crates/plybyte-index-lab/Cargo.toml"
dep(manifest,"chessdb-core-poc",HERE)
f=pb/"crates/plybyte-index-lab/src/advanced.rs";s=f.read_text()
i=s.index("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Man")
j=s.index("#[derive(Clone, Debug, PartialEq, Eq)]\npub struct FragmentQuery",i)
s=s[:i]+'''pub use chessdb_core_poc::{Man,MoveNumbering,PositionQuery as SharedPositionQuery};
#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub struct Fragment(pub Vec<(u8,Man)>);
'''+s[j:]
s=s.replace("fn masks(f: &Fragment, h: bool, v: bool)","fn masks(f: &[(u8,Man)], h: bool, v: bool)").replace("in &f.0 {","in f {",1)
s=s.replace("    query: FragmentQuery,\n    orientations:",'''    query: FragmentSettings,
    orientations:''',1)
i=s.index("#[derive(Clone, Debug)]\npub struct CompiledFragment")
s=s[:i]+'''#[derive(Clone, Copy, Debug)]
struct FragmentSettings {
    first:u16,last:u16,length:u16,numbering:MoveNumbering,scope:Scope,
    horizontal:bool,vertical:bool,has_exclude:bool,
}
'''+s[i:]
i=s.index("    pub fn new(q: FragmentQuery)");j=s.index("    pub fn scope(",i)
old=s[i:j]
# Keep exact old validation + mask generation (only field access differs).
body=old[old.index("        if q.first"):].replace("q.look_for","look").replace("q.either","either").replace("q.exclude","exclude")
body=body.replace("[&look, &either, &exclude]","[look, either, exclude]").replace("f.0.is_empty()","f.is_empty()").replace("f.0.iter()","f.iter()").replace("in &look.0","in look").replace("masks(&look","masks(look").replace("masks(&either","masks(either").replace("masks(&exclude","masks(exclude").replace("either.0.is_empty()","either.is_empty()")
s=s[:i]+'''    pub fn new(q: FragmentQuery)->Result<Self>{
        Self::compile_borrowed(&q.look_for.0,&q.either.0,&q.exclude.0,
            FragmentSettings{first:q.first,last:q.last,length:q.length,numbering:q.numbering,
            scope:q.scope,horizontal:q.horizontal,vertical:q.vertical,has_exclude:!q.exclude.0.is_empty()})
    }
    /// Shared native input: no adapter object, no Vec cloning.
    pub fn new_shared(q:&SharedPositionQuery)->Result<Self>{
        q.validate().map_err(|e|match e {
            chessdb_core_poc::ValidationError::Invalid(s)=>invalid(s),
            chessdb_core_poc::ValidationError::Unsupported(s)=>Error::Unsupported(s),
        })?;
        Self::compile_borrowed(&q.look_for.men,&q.or.men,&q.exclude.men,
            FragmentSettings{first:q.first,last:q.last,length:q.length,numbering:q.numbering,
            scope:if q.include_variations{Scope::AllVariations}else{Scope::Mainline},
            horizontal:q.mirror_horizontal,vertical:q.mirror_vertical,has_exclude:!q.exclude.is_empty()})
    }
    fn compile_borrowed(look:&[(u8,Man)],either:&[(u8,Man)],exclude:&[(u8,Man)],q:FragmentSettings)->Result<Self>{
'''+body+s[j:]
f.write_text(s)
rewrite(pb/"crates/plybyte-index-lab/src/advanced/compact.rs","q.query.exclude.0.is_empty()","!q.query.has_exclude")
# Compile cross-library type identity and borrow proof in a test consumer,
# not in either library's production dependency graph.
consumer=pb/"research/shared-api-consumer"
consumer.mkdir(parents=True,exist_ok=True);(consumer/"src").mkdir(exist_ok=True)
(consumer/"Cargo.toml").write_text('''[package]
name = "shared-api-consumer"
version = "0.0.0"
edition = "2021"
publish = false
[workspace]
[dependencies]
cbvault = { path = "'''+str(cb/"crates/cbvault")+'''" }
plybyte-index-lab = { path = "../../crates/plybyte-index-lab", features = ["experiments"] }
plybyte-core = { path = "../../crates/plybyte-core" }
plybyte-conformance = { path = "../../crates/plybyte-conformance" }
''')
(consumer/"src/main.rs").write_text((HERE/"consumer.rs").read_text())
