/* Standalone LMDB 1.0.3 checksum compact-copy reproduction.
 * Invoke with a new empty scratch directory; no PlyByte dependency. */
#include "lmdb.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define CHECK(x) do { int rc=(x); if(rc){fprintf(stderr,"%s: %d %s\n",#x,rc,mdb_strerror(rc));exit(2);} } while(0)
static void crc(const MDB_val *src,MDB_val *dst,const MDB_val *key){
    (void)key;
    uint32_t c=~0u; const unsigned char *p=src->mv_data;
    if(dst->mv_size!=4)abort();
    for(size_t i=0;i<src->mv_size;i++){c^=p[i];for(int j=0;j<8;j++)c=(c>>1)^((0u-(c&1u))&0x82f63b78u);}
    c=~c; unsigned char *d=dst->mv_data;
    for(int i=0;i<4;i++)d[i]=(unsigned char)(c>>(8*i));
}
static int open_db(MDB_env **out,const char *path,int create,int checksum){
    MDB_env *e; CHECK(mdb_env_create(&e)); CHECK(mdb_env_set_mapsize(e,32*1024*1024));
    if(create)CHECK(mdb_env_set_pagesize(e,4096));
    if(checksum)CHECK(mdb_env_set_checksum(e,crc,4));
    int rc=mdb_env_open(e,path,MDB_NOSUBDIR|(create?0:MDB_RDONLY)|(checksum?MDB_REMAP_CHUNKS:0),0600);
    if(rc){mdb_env_close(e);return rc;} *out=e;return 0;
}
static int verify(const char *path,int checksum){
    MDB_env *e;int rc=open_db(&e,path,0,checksum);if(rc)return rc;
    MDB_txn *t;MDB_dbi d;CHECK(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));CHECK(mdb_dbi_open(t,NULL,0,&d));
    unsigned char expected[8192];for(size_t i=0;i<sizeof expected;i++)expected[i]=(unsigned char)(i*31);
    MDB_val k={1,"k"},v;rc=mdb_get(t,d,&k,&v);
    if(!rc && (v.mv_size!=sizeof expected||memcmp(v.mv_data,expected,sizeof expected)))rc=MDB_CORRUPTED;
    mdb_txn_abort(t);mdb_env_close(e);return rc;
}
static int marker(const char *path){
    FILE *f=fopen(path,"rb");if(!f)abort();unsigned char b[4096];
    if(fread(b,1,sizeof b,f)!=sizeof b)abort();fclose(f);
    /* Native format is qualified only on little-endian 64-bit targets. */
    return b[4094]|(b[4095]<<8);
}
int main(int argc,char **argv){
    if(argc!=4){fprintf(stderr,"usage: repro NEW-db NEW-compact NEW-backup\n");return 1;}
    MDB_env *e;MDB_txn *t;MDB_dbi d;CHECK(open_db(&e,argv[1],1,1));
    CHECK(mdb_txn_begin(e,NULL,0,&t));CHECK(mdb_dbi_open(t,NULL,0,&d));
    unsigned char buf[8192];for(size_t i=0;i<sizeof buf;i++)buf[i]=(unsigned char)(i*31);
    MDB_val k={1,"k"},v={sizeof buf,buf};CHECK(mdb_put(t,d,&k,&v,0));CHECK(mdb_txn_commit(t));CHECK(mdb_env_sync(e,1));mdb_env_close(e);
    CHECK(verify(argv[1],1));CHECK(open_db(&e,argv[1],0,1));
    int compact=mdb_env_copy2(e,argv[2],MDB_CP_COMPACT);
    int backup=mdb_env_copy2(e,argv[3],0);mdb_env_close(e);
    int cv=compact?compact:verify(argv[2],1),bv=backup?backup:verify(argv[3],1);
    int wrong=verify(argv[1],0);
    printf("{\"version\":\"%s\",\"source_marker\":%d,\"compact_marker\":%d,\"compact_rc\":%d,\"compact_verify\":%d,\"backup_marker\":%d,\"backup_rc\":%d,\"backup_verify\":%d,\"without_callback\":%d}\n",MDB_VERSION_STRING,marker(argv[1]),compact?-1:marker(argv[2]),compact,cv,backup?-1:marker(argv[3]),backup,bv,wrong);
    return 0;
}
