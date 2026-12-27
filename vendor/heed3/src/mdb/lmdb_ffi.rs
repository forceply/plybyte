use std::ptr;

pub use ffi::{
    mdb_filehandle_t, pg_mdb_cursor_close, pg_mdb_cursor_del, pg_mdb_cursor_get,
    pg_mdb_cursor_open, pg_mdb_cursor_put, pg_mdb_dbi_open, pg_mdb_del, pg_mdb_drop,
    pg_mdb_env_close, pg_mdb_env_copyfd2, pg_mdb_env_create, pg_mdb_env_get_fd,
    pg_mdb_env_get_flags, pg_mdb_env_get_maxkeysize, pg_mdb_env_get_maxreaders, pg_mdb_env_info,
    pg_mdb_env_open, pg_mdb_env_set_flags, pg_mdb_env_set_mapsize, pg_mdb_env_set_maxdbs,
    pg_mdb_env_set_maxreaders, pg_mdb_env_stat, pg_mdb_env_sync, pg_mdb_get, pg_mdb_put,
    pg_mdb_reader_check, pg_mdb_set_compare, pg_mdb_set_dupsort, pg_mdb_stat, pg_mdb_txn_abort,
    pg_mdb_txn_begin, pg_mdb_txn_commit, pg_mdb_txn_id, pg_mdb_version, MDB_cursor, MDB_dbi,
    MDB_env, MDB_envinfo, MDB_stat, MDB_txn, MDB_val, MDB_CP_COMPACT, MDB_CURRENT, MDB_RDONLY,
    MDB_RESERVE,
};
#[cfg(master3)]
pub use ffi::{pg_mdb_env_set_encrypt, MDB_enc_func};
#[cfg(not(master3))]
use lmdb_master_sys as ffi;
#[cfg(master3)]
use plybyte_lmdb_sys as ffi;

pub mod cursor_op {
    use super::ffi::{self, MDB_cursor_op};

    pub const MDB_FIRST: MDB_cursor_op = ffi::MDB_FIRST;
    pub const MDB_FIRST_DUP: MDB_cursor_op = ffi::MDB_FIRST_DUP;
    pub const MDB_LAST: MDB_cursor_op = ffi::MDB_LAST;
    pub const MDB_LAST_DUP: MDB_cursor_op = ffi::MDB_LAST_DUP;
    pub const MDB_SET_RANGE: MDB_cursor_op = ffi::MDB_SET_RANGE;
    pub const MDB_SET: MDB_cursor_op = ffi::MDB_SET;
    pub const MDB_PREV: MDB_cursor_op = ffi::MDB_PREV;
    pub const MDB_PREV_NODUP: MDB_cursor_op = ffi::MDB_PREV_NODUP;
    pub const MDB_PREV_DUP: MDB_cursor_op = ffi::MDB_PREV_DUP;
    pub const MDB_NEXT: MDB_cursor_op = ffi::MDB_NEXT;
    pub const MDB_NEXT_NODUP: MDB_cursor_op = ffi::MDB_NEXT_NODUP;
    pub const MDB_NEXT_DUP: MDB_cursor_op = ffi::MDB_NEXT_DUP;
    pub const MDB_GET_CURRENT: MDB_cursor_op = ffi::MDB_GET_CURRENT;
}

pub fn reserve_size_val(size: usize) -> ffi::MDB_val {
    ffi::MDB_val {
        mv_size: size,
        mv_data: ptr::null_mut(),
    }
}

pub unsafe fn into_val(value: &[u8]) -> ffi::MDB_val {
    ffi::MDB_val {
        mv_data: value.as_ptr() as *mut libc::c_void,
        mv_size: value.len(),
    }
}

pub unsafe fn from_val<'a>(value: ffi::MDB_val) -> &'a [u8] {
    std::slice::from_raw_parts(value.mv_data as *const u8, value.mv_size)
}
