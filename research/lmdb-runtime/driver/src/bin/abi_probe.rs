//! Compare generated Rust bindings with independently compiled C layouts.
use raw::*;
use std::mem::{align_of, offset_of, size_of};
macro_rules! ty {
    ($t:ty) => {
        println!(
            "{}.size={}\n{}.align={}",
            stringify!($t),
            size_of::<$t>(),
            stringify!($t),
            align_of::<$t>()
        );
    };
}
macro_rules! fields {($t:ty,$($f:ident),+)=>{$(println!("{}.{}={}",stringify!($t),stringify!($f),offset_of!($t,$f));)+}}
macro_rules! constants {($($v:ident),+)=>{$(println!("{}={}",stringify!($v),$v);)+}}
fn main() {
    let (mut a, mut b, mut c) = (0, 0, 0);
    unsafe {
        mdb_version(&mut a, &mut b, &mut c);
    };
    println!("version={a}.{b}.{c}");
    ty!(MDB_val);
    fields!(MDB_val, mv_size, mv_data);
    ty!(MDB_stat);
    fields!(
        MDB_stat,
        ms_psize,
        ms_depth,
        ms_branch_pages,
        ms_leaf_pages,
        ms_overflow_pages,
        ms_entries
    );
    ty!(MDB_envinfo);
    fields!(
        MDB_envinfo,
        me_mapaddr,
        me_mapsize,
        me_last_pgno,
        me_last_txnid,
        me_maxreaders,
        me_numreaders
    );
    ty!(MDB_dbi);
    ty!(mdb_size_t);
    ty!(mdb_filehandle_t);
    constants!(
        MDB_NOTFOUND,
        MDB_BAD_CHECKSUM,
        MDB_READERS_FULL,
        MDB_MAP_FULL,
        MDB_RESERVE,
        MDB_APPEND,
        MDB_NEXT,
        MDB_CP_COMPACT
    );
}
