/* Independent checksum length regression. Public synthetic values only. */
#include "lmdb.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define CK(x) do { int r=(x); if(r){fprintf(stderr,"%s: %d %s\n",#x,r,mdb_strerror(r));return 2;} } while(0)
static void sum(const MDB_val *s,MDB_val *d,const MDB_val *key){
 (void)key; unsigned char x=0;
 for(size_t i=0;i<s->mv_size;i++)x^=((const unsigned char*)s->mv_data)[i];
 memset(d->mv_data,x,d->mv_size);
}
int main(int argc,char**argv){
 if(argc!=4)return 64;
 MDB_env *e; MDB_txn *t; MDB_dbi db; int read=!strcmp(argv[1],"read");
 CK(mdb_env_create(&e)); CK(mdb_env_set_mapsize(e,32*1024*1024));
 CK(mdb_env_set_pagesize(e,4096)); CK(mdb_env_set_checksum(e,sum,(unsigned)atoi(argv[3])));
 CK(mdb_env_open(e,argv[2],MDB_NOSUBDIR|MDB_REMAP_CHUNKS|(read?MDB_RDONLY:0),0600));
 CK(mdb_txn_begin(e,NULL,read?MDB_RDONLY:0,&t)); CK(mdb_dbi_open(t,NULL,0,&db));
 unsigned char body[3000];memset(body,0x5a,sizeof body);MDB_val k={1,"k"},v={sizeof body,body};
 if(read){CK(mdb_get(t,db,&k,&v));if(v.mv_size!=sizeof body||memcmp(v.mv_data,body,sizeof body))return 3;mdb_txn_abort(t);}
 else{CK(mdb_put(t,db,&k,&v,0));CK(mdb_txn_commit(t));CK(mdb_env_sync(e,1));}
 mdb_env_close(e);return 0;
}
