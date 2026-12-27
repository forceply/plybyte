/* Deterministic build-time symbol namespace mapping for PlyByte's bundled
 * official LMDB 1.0.3 (revision d4dc8e21ddbcb0c3d6a53b3c19c87559fad2b402).
 *
 * Maps all externally visible LMDB-defined functions and global data
 * (public API, midl helpers, module helpers, debug helpers, and Windows
 * TLS callback pointer) onto the pg_ prefix so PlyByte can safely coexist
 * with independent LMDB implementations in the same native process.
 * Standard C/system-library symbols are untouched.
 * Upstream LMDB license: OpenLDAP Public License 2.8 (LICENSE-LMDB).
 */
#ifndef PG_MDB_NAMESPACE_H
#define PG_MDB_NAMESPACE_H

#define mdb_cmp pg_mdb_cmp
#define mdb_cursor_chk pg_mdb_cursor_chk
#define mdb_cursor_close pg_mdb_cursor_close
#define mdb_cursor_count pg_mdb_cursor_count
#define mdb_cursor_dbi pg_mdb_cursor_dbi
#define mdb_cursor_del pg_mdb_cursor_del
#define mdb_cursor_get pg_mdb_cursor_get
#define mdb_cursor_is_db pg_mdb_cursor_is_db
#define mdb_cursor_open pg_mdb_cursor_open
#define mdb_cursor_put pg_mdb_cursor_put
#define mdb_cursor_renew pg_mdb_cursor_renew
#define mdb_cursor_txn pg_mdb_cursor_txn
#define mdb_dbi_close pg_mdb_dbi_close
#define mdb_dbi_flags pg_mdb_dbi_flags
#define mdb_dbi_open pg_mdb_dbi_open
#define mdb_dcmp pg_mdb_dcmp
#define mdb_del pg_mdb_del
#define mdb_dkey pg_mdb_dkey
#define mdb_drop pg_mdb_drop
#define mdb_env_close pg_mdb_env_close
#define mdb_env_copy pg_mdb_env_copy
#define mdb_env_copy2 pg_mdb_env_copy2
#define mdb_env_copyfd pg_mdb_env_copyfd
#define mdb_env_copyfd2 pg_mdb_env_copyfd2
#define mdb_env_create pg_mdb_env_create
#define mdb_env_get_fd pg_mdb_env_get_fd
#define mdb_env_get_flags pg_mdb_env_get_flags
#define mdb_env_get_maxkeysize pg_mdb_env_get_maxkeysize
#define mdb_env_get_maxreaders pg_mdb_env_get_maxreaders
#define mdb_env_get_path pg_mdb_env_get_path
#define mdb_env_get_userctx pg_mdb_env_get_userctx
#define mdb_env_incr_dump pg_mdb_env_incr_dump
#define mdb_env_incr_dumpfd pg_mdb_env_incr_dumpfd
#define mdb_env_incr_loadfd pg_mdb_env_incr_loadfd
#define mdb_env_info pg_mdb_env_info
#define mdb_env_open pg_mdb_env_open
#define mdb_env_rollback pg_mdb_env_rollback
#define mdb_env_set_assert pg_mdb_env_set_assert
#define mdb_env_set_checksum pg_mdb_env_set_checksum
#define mdb_env_set_encrypt pg_mdb_env_set_encrypt
#define mdb_env_set_flags pg_mdb_env_set_flags
#define mdb_env_set_mapsize pg_mdb_env_set_mapsize
#define mdb_env_set_maxdbs pg_mdb_env_set_maxdbs
#define mdb_env_set_maxreaders pg_mdb_env_set_maxreaders
#define mdb_env_set_pagesize pg_mdb_env_set_pagesize
#define mdb_env_set_userctx pg_mdb_env_set_userctx
#define mdb_env_stat pg_mdb_env_stat
#define mdb_env_sync pg_mdb_env_sync
#define mdb_env_sync0 pg_mdb_env_sync0
#define mdb_get pg_mdb_get
#define mdb_mid2l_alloc pg_mdb_mid2l_alloc
#define mdb_mid2l_append pg_mdb_mid2l_append
#define mdb_mid2l_free pg_mdb_mid2l_free
#define mdb_mid2l_insert pg_mdb_mid2l_insert
#define mdb_mid2l_need pg_mdb_mid2l_need
#define mdb_mid2l_search pg_mdb_mid2l_search
#define mdb_mid3l_insert pg_mdb_mid3l_insert
#define mdb_mid3l_search pg_mdb_mid3l_search
#define mdb_midl_alloc pg_mdb_midl_alloc
#define mdb_midl_append pg_mdb_midl_append
#define mdb_midl_append_list pg_mdb_midl_append_list
#define mdb_midl_append_range pg_mdb_midl_append_range
#define mdb_midl_free pg_mdb_midl_free
#define mdb_midl_insert pg_mdb_midl_insert
#define mdb_midl_need pg_mdb_midl_need
#define mdb_midl_search pg_mdb_midl_search
#define mdb_midl_shrink pg_mdb_midl_shrink
#define mdb_midl_sort pg_mdb_midl_sort
#define mdb_midl_xmerge pg_mdb_midl_xmerge
#define mdb_modload pg_mdb_modload
#define mdb_modsetup pg_mdb_modsetup
#define mdb_modunload pg_mdb_modunload
#define mdb_page_list pg_mdb_page_list
#define mdb_put pg_mdb_put
#define mdb_reader_check pg_mdb_reader_check
#define mdb_reader_list pg_mdb_reader_list
#define mdb_set_compare pg_mdb_set_compare
#define mdb_set_dupsort pg_mdb_set_dupsort
#define mdb_set_relctx pg_mdb_set_relctx
#define mdb_set_relfunc pg_mdb_set_relfunc
#define mdb_stat pg_mdb_stat
#define mdb_strerror pg_mdb_strerror
#define mdb_tls_cbp pg_mdb_tls_cbp
#define mdb_txn_abort pg_mdb_txn_abort
#define mdb_txn_begin pg_mdb_txn_begin
#define mdb_txn_commit pg_mdb_txn_commit
#define mdb_txn_env pg_mdb_txn_env
#define mdb_txn_flags pg_mdb_txn_flags
#define mdb_txn_id pg_mdb_txn_id
#define mdb_txn_prepare pg_mdb_txn_prepare
#define mdb_txn_renew pg_mdb_txn_renew
#define mdb_txn_reset pg_mdb_txn_reset
#define mdb_version pg_mdb_version

#endif /* PG_MDB_NAMESPACE_H */
