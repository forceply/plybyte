/* Disposable, independent native C compatibility fixture. */
#include "lmdb.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#ifndef _WIN32
#include <fcntl.h>
#include <unistd.h>
#endif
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
static MDB_env *openenv(const char *path,int mode,int page,int sum,unsigned extra){
    MDB_env *e; CK(mdb_env_create(&e));CK(mdb_env_set_maxdbs(e,8));CK(mdb_env_set_maxreaders(e,16));CK(mdb_env_set_mapsize(e,128*1024*1024));
    if(mode==1)CK(mdb_env_set_pagesize(e,page));
    if(sum==1)CK(mdb_env_set_checksum(e,crc,4));
    if(sum==2)CK(mdb_env_set_checksum(e,wrong,4));
    CK(mdb_env_open(e,path,MDB_NOSUBDIR|(mode==0?MDB_RDONLY:0)|(sum?MDB_REMAP_CHUNKS:0)|extra,0600));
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
/* All fault tests use a caller-owned disposable database. */
static void require_empty(MDB_env *e){
    MDB_txn *t; MDB_dbi d; MDB_stat st;
    CK(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));CK(mdb_dbi_open(t,NULL,0,&d));
    CK(mdb_stat(t,d,&st));if(st.ms_entries||st.ms_depth)abort();
    mdb_txn_abort(t);
}
static void crash_writer(MDB_env *e,unsigned n,int commit){
    MDB_txn *t;MDB_dbi d; CK(mdb_txn_begin(e,NULL,0,&t));CK(mdb_dbi_open(t,"data",0,&d));
    for(unsigned i=0;i<n;i++){
        unsigned char k[4],v[22001];encode(k,i);size_t len=payload(v,i,1);
        MDB_val key={4,k},val={len,v};CK(mdb_put(t,d,&key,&val,0));
    }
    if(commit){CK(mdb_txn_commit(t));CK(mdb_env_sync(e,1));}
    puts("READY");fflush(stdout);
    if(getchar()==EOF)abort();
    if(!commit)mdb_txn_abort(t);
}
static void reader_limit(MDB_env *e){
    unsigned count=0;CK(mdb_env_get_maxreaders(e,&count));if(count>1024||count==0)abort();
    MDB_txn **held=calloc(count,sizeof(*held));if(!held)abort();
    for(unsigned i=0;i<count;i++)CK(mdb_txn_begin(e,NULL,MDB_RDONLY,&held[i]));
    MDB_txn *extra=NULL;int rc=mdb_txn_begin(e,NULL,MDB_RDONLY,&extra);
    if(rc!=MDB_READERS_FULL){fprintf(stderr,"expected MDB_READERS_FULL got %d\n",rc);abort();}
    mdb_txn_abort(held[0]);CK(mdb_txn_begin(e,NULL,MDB_RDONLY,&extra));mdb_txn_abort(extra);
    for(unsigned i=1;i<count;i++)mdb_txn_abort(held[i]);
    free(held);
}
static void map_limit(MDB_env *e,unsigned n){
    CK(mdb_env_set_mapsize(e,8*1024*1024));
    MDB_txn *t;MDB_dbi d;CK(mdb_txn_begin(e,NULL,0,&t));CK(mdb_dbi_open(t,"map-fault",MDB_CREATE,&d));
    unsigned char *buf=malloc(1024*1024);if(!buf)abort();memset(buf,0x5a,1024*1024);
    MDB_val v={1024*1024,buf};int rc=0;
    for(unsigned i=0;i<32;i++){unsigned char k[4];encode(k,i);MDB_val key={4,k};rc=mdb_put(t,d,&key,&v,0);if(rc)break;}
    if(rc!=MDB_MAP_FULL){fprintf(stderr,"expected MDB_MAP_FULL got %d\n",rc);abort();}
    mdb_txn_abort(t);
    records(e,0,0,n,0);
    CK(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));if(mdb_dbi_open(t,"map-fault",0,&d)!=MDB_NOTFOUND)abort();mdb_txn_abort(t);
    CK(mdb_env_set_mapsize(e,16*1024*1024));
    CK(mdb_txn_begin(e,NULL,0,&t));CK(mdb_dbi_open(t,"map-fault",MDB_CREATE,&d));
    MDB_val key={1,"k"};CK(mdb_put(t,d,&key,&v,0));CK(mdb_txn_commit(t));CK(mdb_env_sync(e,1));
    free(buf);records(e,0,0,n,0);
}
#ifndef _WIN32
static void copy_fault(MDB_env *e){
    int fd=open("/dev/full",O_WRONLY);if(fd<0)abort();
    int rc=mdb_env_copyfd2(e,fd,0);close(fd);if(rc!=ENOSPC){fprintf(stderr,"ordinary full: %d\n",rc);abort();}
    fd=open("/dev/full",O_WRONLY);if(fd<0)abort();
    rc=mdb_env_copyfd2(e,fd,MDB_CP_COMPACT);close(fd);if(rc!=ENOSPC){fprintf(stderr,"compact full: %d\n",rc);abort();}
    int pipefd[2];if(pipe(pipefd))abort();close(pipefd[0]);
    rc=mdb_env_copyfd2(e,pipefd[1],MDB_CP_COMPACT);close(pipefd[1]);if(rc!=EPIPE){fprintf(stderr,"compact interrupted: %d\n",rc);abort();}
}
#endif
int main(int argc,char **argv){
    if(argc<7)return 64;
    const char *op=argv[1],*path=argv[2];int page=atoi(argv[3]),sum=atoi(argv[4]),gen=atoi(argv[6]);unsigned n=(unsigned)atoi(argv[5]);
    int mode=(!strcmp(op,"create")||!strcmp(op,"create-empty"))?1:
        (!strcmp(op,"edit")||!strcmp(op,"crash-before")||!strcmp(op,"crash-after")||!strcmp(op,"map-limit"))?2:0;
    MDB_env *e=openenv(path,mode,page,sum,!strcmp(op,"reader-limit")?MDB_NOTLS:0);
    if(!strcmp(op,"empty")){} /* open-only check */
    else if(!strcmp(op,"create-empty")||!strcmp(op,"verify-empty"))require_empty(e);
    else if(!strcmp(op,"crash-before")||!strcmp(op,"crash-after"))crash_writer(e,n,!strcmp(op,"crash-after"));
    else if(!strcmp(op,"reader-limit"))reader_limit(e);
    else if(!strcmp(op,"map-limit"))map_limit(e,n);
#ifndef _WIN32
    else if(!strcmp(op,"copy-fault")){copy_fault(e);records(e,0,0,n,0);}
#endif
    else if(!strcmp(op,"hold"))held(e,n,gen);
    else if(!strcmp(op,"copy")){if(argc!=9)return 64;CK(mdb_env_copy2(e,argv[7],atoi(argv[8])?MDB_CP_COMPACT:0));}
    else if(!strcmp(op,"verify")||mode)records(e,mode!=0,mode==1,n,gen);
    else return 64;
    mdb_env_close(e);return 0;
}
