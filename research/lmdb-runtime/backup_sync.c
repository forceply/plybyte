/* Linux linker-wrapped sync failure injection; no real filesystem damage. */
#include "lmdb.h"
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <fcntl.h>
#include <unistd.h>
static int armed, fail_sync, calls;
int __real_fsync(int fd);
int __real_fdatasync(int fd);
int __wrap_fsync(int fd) {
    if(armed){calls++;if(fail_sync){errno=EIO;return -1;}}
    return __real_fsync(fd);
}
int __wrap_fdatasync(int fd) {
    if(armed){calls++;if(fail_sync){errno=EIO;return -1;}}
    return __real_fdatasync(fd);
}
static void sum(const MDB_val *s,MDB_val *d,const MDB_val *k) {
    (void)k;unsigned char x=0;
    for(size_t i=0;i<s->mv_size;i++)x^=((unsigned char*)s->mv_data)[i];
    memset(d->mv_data,x,d->mv_size);
}
#define CK(x) do {int rc=(x);if(rc){fprintf(stderr,"%s: %d\n",#x,rc);exit(2);}}while(0)
int main(int argc,char **argv) {
    if(argc!=7)return 64;
    MDB_env *e; MDB_txn *t; MDB_dbi db;
    int checksum=atoi(argv[3]), compact=atoi(argv[4]), inject=atoi(argv[5]), fdapi=atoi(argv[6]);
    CK(mdb_env_create(&e));CK(mdb_env_set_mapsize(e,32*1024*1024));
    if(checksum)CK(mdb_env_set_checksum(e,sum,4));
    CK(mdb_env_open(e,argv[1],MDB_NOSUBDIR|(checksum?MDB_REMAP_CHUNKS:0),0600));
    CK(mdb_txn_begin(e,NULL,0,&t));CK(mdb_dbi_open(t,NULL,0,&db));
    unsigned char buf[20000];memset(buf,0x5a,sizeof(buf));MDB_val k={1,"k"},v={sizeof(buf),buf};
    CK(mdb_put(t,db,&k,&v,0));CK(mdb_txn_commit(t));CK(mdb_env_sync(e,1));
    int fd=-1;if(fdapi){fd=open(argv[2],O_CREAT|O_EXCL|O_WRONLY,0600);if(fd<0)abort();}
    fail_sync=inject;armed=1;
    int rc=fdapi?mdb_env_copyfd2(e,fd,compact?MDB_CP_COMPACT:0):mdb_env_copy2(e,argv[2],compact?MDB_CP_COMPACT:0);
    armed=0;if(fdapi)close(fd);mdb_env_close(e);
    printf("{\"rc\":%d,\"sync_calls\":%d}\n",rc,calls);
    return 0;
}
