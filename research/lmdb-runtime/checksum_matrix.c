/* Disposable, independent native C compatibility fixture. */
#include "lmdb.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define CK(x) do { int r=(x); if(r){fprintf(stderr,"%s: %d %s\n",#x,r,mdb_strerror(r));exit(2);} } while(0)
static void crc(const MDB_val *src,MDB_val *dst,const MDB_val *key) {
    (void)key;
    uint32_t c=~0u; const unsigned char *p=src->mv_data;
    if(dst->mv_size!=4) abort();
    for(size_t i=0;i<src->mv_size;i++){c^=p[i];for(int j=0;j<8;j++)c=(c>>1)^((0u-(c&1u))&0x82f63b78u);}
    c=~c; unsigned char *d=dst->mv_data;
    for(int i=0;i<4;i++)d[i]=(unsigned char)(c>>(8*i));
}
static void wrong(const MDB_val *s,MDB_val *d,const MDB_val *k) {
    crc(s,d,k); ((unsigned char*)d->mv_data)[0]^=1;
}
static void encode(unsigned char b[4],unsigned n){for(int i=0;i<4;i++)b[i]=(unsigned char)(n>>(24-i*8));}
static size_t payload(unsigned char *b,unsigned n,int gen){
    size_t len=n%7==0?22001:n%5==0?10000:29+n%503;
    for(size_t i=0;i<len;i++)b[i]=(unsigned char)(n*17+i*31+gen);
    return len;
}
static MDB_env *openenv(const char *path,int mode,int page,int sum){
    MDB_env *e; CK(mdb_env_create(&e));CK(mdb_env_set_maxdbs(e,8));CK(mdb_env_set_mapsize(e,128*1024*1024));
    if(mode==1)CK(mdb_env_set_pagesize(e,page));
    if(sum==1)CK(mdb_env_set_checksum(e,crc,4));
    if(sum==2)CK(mdb_env_set_checksum(e,wrong,4));
    CK(mdb_env_open(e,path,MDB_NOSUBDIR|(mode==0?MDB_RDONLY:0)|(sum?MDB_REMAP_CHUNKS:0),0600));
    return e;
}
static void records(MDB_env *e,int write,int create,unsigned count,int gen){
    MDB_txn *t; MDB_dbi data,dups,empty;
    CK(mdb_txn_begin(e,NULL,write?0:MDB_RDONLY,&t));
    CK(mdb_dbi_open(t,"data",create?MDB_CREATE:0,&data));
    CK(mdb_dbi_open(t,"dups",create?(MDB_CREATE|MDB_DUPSORT|MDB_DUPFIXED):0,&dups));
    CK(mdb_dbi_open(t,"empty",create?MDB_CREATE:0,&empty));
    unsigned char k[4],v[22001],d[4];MDB_val key={4,k},val,dup={4,d};MDB_stat st;
    if(!write){CK(mdb_stat(t,data,&st));if(st.ms_entries!=count)abort();CK(mdb_stat(t,dups,&st));if(st.ms_entries!=(count?900:0))abort();CK(mdb_stat(t,empty,&st));if(st.ms_entries)abort();}
    for(unsigned i=0;i<count;i++){
        encode(k,i);size_t len=payload(v,i,gen);
        if(write){val.mv_size=len;val.mv_data=v;CK(mdb_put(t,data,&key,&val,0));}
        else{CK(mdb_get(t,data,&key,&val));if(val.mv_size!=len||memcmp(val.mv_data,v,len))abort();}
    }
    if(count){
        encode(k,0);
        if(write){for(unsigned j=0;j<900;j++){encode(d,j);CK(mdb_put(t,dups,&key,&dup,0));}}
        else{MDB_cursor *c;CK(mdb_cursor_open(t,dups,&c));CK(mdb_cursor_get(c,&key,&dup,MDB_FIRST));
            for(unsigned j=0;j<900;j++){encode(d,j);if(dup.mv_size!=4||memcmp(dup.mv_data,d,4))abort();if(j<899)CK(mdb_cursor_get(c,&key,&dup,MDB_NEXT));}
            if(mdb_cursor_get(c,&key,&dup,MDB_NEXT)!=MDB_NOTFOUND)abort();
            mdb_cursor_close(c);}
    }
    if(write){CK(mdb_txn_commit(t));CK(mdb_env_sync(e,1));}else mdb_txn_abort(t);
}
static void held(MDB_env *e,unsigned count,int gen){
    MDB_txn *t; MDB_dbi data; CK(mdb_txn_begin(e,NULL,MDB_RDONLY,&t)); CK(mdb_dbi_open(t,"data",0,&data));
    for(int pass=0;pass<2;pass++){
        for(unsigned i=0;i<count;i++){
            unsigned char k[4],v[22001];encode(k,i);size_t len=payload(v,i,gen);
            MDB_val key={4,k},val;CK(mdb_get(t,data,&key,&val));
            if(val.mv_size!=len||memcmp(val.mv_data,v,len))abort();
        }
        if(!pass){puts("READY");fflush(stdout);if(getchar()==EOF)abort();}
    }
    mdb_txn_abort(t);
}
int main(int argc,char **argv){
    if(argc<7)return 64;
    const char *op=argv[1],*path=argv[2];int page=atoi(argv[3]),sum=atoi(argv[4]),gen=atoi(argv[6]);unsigned n=(unsigned)atoi(argv[5]);
    int mode=!strcmp(op,"create")?1:!strcmp(op,"edit")?2:0;
    MDB_env *e=openenv(path,mode,page,sum);
    if(!strcmp(op,"empty")){} /* only named-empty fixture uses count=0 */
    else if(!strcmp(op,"hold"))held(e,n,gen);
    else if(!strcmp(op,"copy")){if(argc!=9)return 64;CK(mdb_env_copy2(e,argv[7],atoi(argv[8])?MDB_CP_COMPACT:0));}
    else if(!strcmp(op,"verify")||mode)records(e,mode!=0,mode==1,n,gen);
    else return 64;
    mdb_env_close(e);return 0;
}
