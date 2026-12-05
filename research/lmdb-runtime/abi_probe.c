/* Public 1.0.3 C ABI: compile independently against pinned headers. */
#include "lmdb.h"
#include <stddef.h>
#include <stdio.h>
#define TYPE(t) printf("%s.size=%zu\n%s.align=%zu\n",#t,sizeof(t),#t,_Alignof(t))
#define FIELD(t,f) printf("%s.%s=%zu\n",#t,#f,offsetof(t,f))
#define CONST(v) printf("%s=%lld\n",#v,(long long)(v))
int main(void){
 int a,b,c;mdb_version(&a,&b,&c);printf("version=%d.%d.%d\n",a,b,c);
 TYPE(MDB_val);FIELD(MDB_val,mv_size);FIELD(MDB_val,mv_data);
 TYPE(MDB_stat);FIELD(MDB_stat,ms_psize);FIELD(MDB_stat,ms_depth);FIELD(MDB_stat,ms_branch_pages);FIELD(MDB_stat,ms_leaf_pages);FIELD(MDB_stat,ms_overflow_pages);FIELD(MDB_stat,ms_entries);
 TYPE(MDB_envinfo);FIELD(MDB_envinfo,me_mapaddr);FIELD(MDB_envinfo,me_mapsize);FIELD(MDB_envinfo,me_last_pgno);FIELD(MDB_envinfo,me_last_txnid);FIELD(MDB_envinfo,me_maxreaders);FIELD(MDB_envinfo,me_numreaders);
 TYPE(MDB_dbi);TYPE(mdb_size_t);TYPE(mdb_filehandle_t);
 CONST(MDB_NOTFOUND);CONST(MDB_BAD_CHECKSUM);CONST(MDB_READERS_FULL);CONST(MDB_MAP_FULL);CONST(MDB_RESERVE);CONST(MDB_APPEND);CONST(MDB_NEXT);CONST(MDB_CP_COMPACT);
 return 0;
}
