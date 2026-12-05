/* Run only against a private, bounded test filesystem. No injected I/O. */
#include "lmdb.h"
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define CK(x) do{int rc=(x);if(rc){fprintf(stderr,"%s: %d (%s)\n",#x,rc,mdb_strerror(rc));exit(2);}}while(0)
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
 CK(mdb_txn_begin(e,NULL,0,&t));CK(mdb_dbi_open(t,NULL,0,&d));
 int rc=mdb_put(t,d,&k,&v,0);
 for(unsigned i=0;extra&&!rc&&i<128;i++){unsigned char kb[4]={0,(unsigned char)i,1,2};MDB_val x={4,kb};rc=mdb_put(t,d,&x,&v,0);}
 if(rc){mdb_txn_abort(t);return rc;}
 return mdb_txn_commit(t);
}
int main(int argc,char **argv){
 if(argc!=4)return 64;
 MDB_env *e=open_db(argv[2],atoi(argv[3]));
 const char *op=argv[1];
 if(!strcmp(op,"create")){CK(update(e,0x11,0));CK(mdb_env_sync(e,1));verify(e,0x11);}
 else if(!strcmp(op,"fail")){
  verify(e,0x11);int rc=update(e,0x22,1);
  printf("{\"transaction_rc\":%d}\n",rc);fflush(stdout);
  if(rc!=ENOSPC&&rc!=MDB_SHORT_WRITE){mdb_env_close(e);return 3;}
 }else if(!strcmp(op,"verify"))verify(e,0x11);
 else if(!strcmp(op,"retry")){verify(e,0x11);CK(update(e,0x33,0));CK(mdb_env_sync(e,1));}
 else if(!strcmp(op,"verify-retry"))verify(e,0x33);
 else{mdb_env_close(e);return 64;}
 mdb_env_close(e);return 0;
}
