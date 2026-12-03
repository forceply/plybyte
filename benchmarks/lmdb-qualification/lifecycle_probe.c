/* Official release lifecycle screen. All faults are against disposable fixtures. */
#define main baseline_main
#include "native_probe.c"
#undef main
#include <errno.h>
static MDB_env* create_env(const char*file,int create,int ro,size_t mib,int slots,int sum){
 MDB_env*e=NULL;TRY(mdb_env_create(&e));TRY(mdb_env_set_maxdbs(e,16));TRY(mdb_env_set_maxreaders(e,(unsigned)slots));
 TRY(mdb_env_set_mapsize(e,mib*1024*1024));
 unsigned flags=MDB_NOSUBDIR|MDB_NOTLS|(ro?MDB_RDONLY:0);
#if MDB_VERSION_MAJOR>=1
 if(create)TRY(mdb_env_set_pagesize(e,4096));
 if(sum)flags|=MDB_REMAP_CHUNKS;
#else
 REQUIRE(!sum);
#endif
 TRY(mdb_env_open(e,file,flags,0600));return e;
}
static void last(MDB_env*e,const char*label){
 MDB_envinfo info;TRY(mdb_env_info(e,&info));
 printf("{\"phase\":\"%s\",\"last_page\":%zu,\"last_txn\":%zu,\"mapsize\":%zu}\n",label,(size_t)info.me_last_pgno,(size_t)info.me_last_txnid,(size_t)info.me_mapsize);
}
static Row first(const char*root){FILE*f=input(root,"headers");Row r;REQUIRE(next(f,&r));fclose(f);return r;}
static void pinned(MDB_env*e,const char*root,unsigned slots){
 MDB_txn*held[64]={0};MDB_dbi db;Row r=first(root);REQUIRE(slots<=64);
 // Register named DBI in a short completed read transaction before shared use.
 MDB_txn*setup;TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&setup));TRY(mdb_dbi_open(setup,"headers",0,&db));TRY(mdb_txn_commit(setup));
 for(unsigned i=0;i<slots;i++){
  TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&held[i]));MDB_val v;TRY(mdb_get(held[i],db,&r.k,&v));REQUIRE(eq(r.v,v));
 }
 if(slots==16){
  MDB_txn*extra=NULL;int rc=mdb_txn_begin(e,NULL,MDB_RDONLY,&extra);REQUIRE(rc==MDB_READERS_FULL);
  printf("{\"reader_exhaustion\":%d}\n",rc);
 }
 last(e,"before");
 patch(e,root,200);
 last(e,"after_200_edits");
 for(unsigned i=0;i<slots;i++){MDB_val v;TRY(mdb_get(held[i],db,&r.k,&v));REQUIRE(eq(r.v,v));mdb_txn_abort(held[i]);}
 release(&r);
 verify(e,root,0);
 patch(e,root,200);
 last(e,"after_release_200_edits");
 verify(e,root,0);
 MDB_txn*t;TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));mdb_txn_reset(t);TRY(mdb_txn_renew(t));mdb_txn_abort(t);
 printf("{\"slots\":%u,\"pinned_snapshot_verified\":true,\"renew_verified\":true}\n",slots);
}
static int space(MDB_env*e,int expect_mapfull,int n){
 MDB_txn*t;MDB_dbi d;TRY(mdb_txn_begin(e,NULL,0,&t));TRY(mdb_dbi_open(t,"fault-space",MDB_CREATE,&d));
 char*buf=malloc(1024*1024);REQUIRE(buf);memset(buf,0xa5,1024*1024);
 int rc=0;
 for(int i=0;i<n;i++){unsigned char k[4]={(unsigned char)(i>>24),(unsigned char)(i>>16),(unsigned char)(i>>8),(unsigned char)i};MDB_val key={sizeof k,k},value={1024*1024,buf};rc=mdb_put(t,d,&key,&value,0);if(rc)break;}
 free(buf);
 if(rc)mdb_txn_abort(t);else rc=mdb_txn_commit(t);
 printf("{\"space_result\":%d,\"mapfull\":%s,\"requested_mib\":%d}\n",rc,rc==MDB_MAP_FULL?"true":"false",n);
 if(expect_mapfull)REQUIRE(rc==MDB_MAP_FULL);
 return rc;
}
#if MDB_VERSION_MAJOR>=1
static void crc32(const MDB_val*src,MDB_val*dst,const MDB_val*key){
 (void)key;REQUIRE(dst->mv_size==4);
 const unsigned char*p=src->mv_data;uint32_t c=~0u;
 for(size_t i=0;i<src->mv_size;i++){c^=p[i];for(unsigned b=0;b<8;b++)c=(c>>1)^((0u-(c&1u))&0x82f63b78u);}
 c=~c;unsigned char*d=dst->mv_data;d[0]=(unsigned char)c;d[1]=(unsigned char)(c>>8);d[2]=(unsigned char)(c>>16);d[3]=(unsigned char)(c>>24);
}
static MDB_env* check_env(const char*path,int create,int ro,int checksum){
 MDB_env*e;TRY(mdb_env_create(&e));TRY(mdb_env_set_mapsize(e,32*1024*1024));TRY(mdb_env_set_maxdbs(e,16));
 unsigned flags=MDB_NOSUBDIR|(ro?MDB_RDONLY:0);
 if(create)TRY(mdb_env_set_pagesize(e,4096));
 if(checksum){TRY(mdb_env_set_checksum(e,crc32,4));flags|=MDB_REMAP_CHUNKS;}
 TRY(mdb_env_open(e,path,flags,0600));return e;
}
static void make_check(MDB_env*e,const char*root){
 build(e,root,1);
 MDB_txn*t;MDB_dbi d;TRY(mdb_txn_begin(e,NULL,0,&t));TRY(mdb_dbi_open(t,"check-overflow",MDB_CREATE,&d));
 unsigned char marker[8192];for(size_t i=0;i<sizeof marker;i++)marker[i]=(unsigned char)((i*29+17)&255);
 MDB_val k={8,"overflow"},v={sizeof marker,marker};TRY(mdb_put(t,d,&k,&v,0));TRY(mdb_txn_commit(t));
}
static void read_check(MDB_env*e,const char*root){
 verify(e,root,0);probes(e,root);
 MDB_txn*t;MDB_dbi d;TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));TRY(mdb_dbi_open(t,"check-overflow",0,&d));
 MDB_val k={8,"overflow"},v;TRY(mdb_get(t,d,&k,&v));REQUIRE(v.mv_size==8192);
 for(size_t i=0;i<v.mv_size;i++)REQUIRE(((unsigned char*)v.mv_data)[i]==(unsigned char)((i*29+17)&255));
 uint64_t start=now_ns();for(int i=0;i<1000;i++){TRY(mdb_get(t,d,&k,&v));REQUIRE(v.mv_size==8192);}
 printf("{\"overflow_1000_get_ns\":%llu}\n",(unsigned long long)(now_ns()-start));mdb_txn_abort(t);
}
#endif
int main(int argc,char**argv){
 REQUIRE(argc>=4);setvbuf(stdout,NULL,_IONBF,0);choose("split-dup");
 const char*mode=argv[1],*path=argv[2],*root=argv[3];
 if(!strcmp(mode,"pinned")){
  REQUIRE(argc==5);MDB_env*e=create_env(path,1,0,32,16,0);build(e,root,1);pinned(e,root,(unsigned)atoi(argv[4]));mdb_env_close(e);
 }else if(!strcmp(mode,"mapfull")){
  MDB_env*e=create_env(path,1,0,16,16,0);build(e,root,1);space(e,1,32);verify(e,root,0);
  TRY(mdb_env_set_mapsize(e,64*1024*1024));REQUIRE(space(e,0,32)==0);verify(e,root,0);last(e,"resized");mdb_env_close(e);
 }else if(!strcmp(mode,"enospc")){
  MDB_env*e=create_env(path,0,0,64,16,0);
  int rc=space(e,0,32);mdb_env_close(e);REQUIRE(rc!=0);printf("{\"disk_fault\":%d}\n",rc);
 }else if(!strcmp(mode,"stale")){
  MDB_env*e=create_env(path,0,0,32,16,0);int dead=0;TRY(mdb_reader_check(e,&dead));printf("{\"dead_readers_reclaimed\":%d}\n",dead);mdb_env_close(e);
#if MDB_VERSION_MAJOR>=1
 }else if(!strcmp(mode,"check-build")||!strcmp(mode,"check-read")){
  REQUIRE(argc==5);int create=!strcmp(mode,"check-build"),checksum=atoi(argv[4]);
  MDB_env*e=check_env(path,create,!create,checksum);
  if(create)make_check(e,root);else read_check(e,root);
  mdb_env_close(e);
#endif
 }else REQUIRE(0);
 return 0;
}
