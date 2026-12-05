/* Deterministic Linux dirty-page write fault; never fills the host disk. */
#define _GNU_SOURCE
#include "lmdb.h"
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/uio.h>
static int armed, fail_at, calls, fired;
ssize_t __real_pwrite(int,const void*,size_t,off_t);
ssize_t __real_pwritev(int,const struct iovec*,int,off_t);
ssize_t __real_writev(int,const struct iovec*,int);
static int inject(void){if(armed && ++calls==fail_at){fired=1;errno=ENOSPC;return 1;}return 0;}
ssize_t __wrap_pwrite(int f,const void *b,size_t n,off_t o){if(inject())return -1;return __real_pwrite(f,b,n,o);}
ssize_t __wrap_pwritev(int f,const struct iovec *v,int n,off_t o){if(inject())return -1;return __real_pwritev(f,v,n,o);}
ssize_t __wrap_writev(int f,const struct iovec *v,int n){if(inject())return -1;return __real_writev(f,v,n);}
#define CK(x) do{int rc=(x);if(rc){fprintf(stderr,"%s: %d\n",#x,rc);exit(2);}}while(0)
static void sum(const MDB_val *s,MDB_val *d,const MDB_val *k){
 (void)k;unsigned char x=0;for(size_t i=0;i<s->mv_size;i++)x^=((unsigned char*)s->mv_data)[i];memset(d->mv_data,x,d->mv_size);
}
static MDB_env *open_db(const char *path,int checksum){
 MDB_env *e;CK(mdb_env_create(&e));CK(mdb_env_set_mapsize(e,64*1024*1024));CK(mdb_env_set_pagesize(e,4096));
 if(checksum)CK(mdb_env_set_checksum(e,sum,4));
 CK(mdb_env_open(e,path,MDB_NOSUBDIR|(checksum?MDB_REMAP_CHUNKS:0),0600));return e;
}
static void verify(MDB_env *e,unsigned char expected){
 MDB_txn *t;MDB_dbi d;MDB_val k={1,"k"},v;CK(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));CK(mdb_dbi_open(t,NULL,0,&d));CK(mdb_get(t,d,&k,&v));
 if(v.mv_size!=20000)abort();for(size_t i=0;i<v.mv_size;i++)if(((unsigned char*)v.mv_data)[i]!=expected)abort();
 MDB_stat st;CK(mdb_stat(t,d,&st));if(st.ms_entries!=1)abort();mdb_txn_abort(t);
}
static int update(MDB_env *e,unsigned char value,int extra){
 MDB_txn *t;MDB_dbi d;MDB_val k={1,"k"};unsigned char b[20000];memset(b,value,sizeof b);MDB_val v={sizeof b,b};
 CK(mdb_txn_begin(e,NULL,0,&t));CK(mdb_dbi_open(t,NULL,0,&d));CK(mdb_put(t,d,&k,&v,0));
 if(extra)for(unsigned i=0;i<64;i++){unsigned char kb[4]={0,(unsigned char)i,1,2};MDB_val x={4,kb};CK(mdb_put(t,d,&x,&v,0));}
 return mdb_txn_commit(t);
}
int main(int argc,char **argv){
 if(argc!=4)return 64;int checksum=atoi(argv[2]);fail_at=atoi(argv[3]);
 MDB_env *e=open_db(argv[1],checksum);CK(update(e,0x11,0));CK(mdb_env_sync(e,1));verify(e,0x11);
 armed=1;int rc=update(e,0x22,1);armed=0;mdb_env_close(e);
 if(!fired||rc!=ENOSPC){fprintf(stderr,"rc=%d fired=%d calls=%d\n",rc,fired,calls);return 3;}
 e=open_db(argv[1],checksum);verify(e,0x11);CK(update(e,0x33,0));CK(mdb_env_sync(e,1));mdb_env_close(e);
 e=open_db(argv[1],checksum);verify(e,0x33);mdb_env_close(e);
 printf("{\"commit_rc\":%d,\"write_calls\":%d,\"rollback_verified\":true,\"retry_verified\":true}\n",rc,calls);
 return 0;
}
