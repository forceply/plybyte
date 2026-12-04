/* Original lab code; links only one verified official C generation per process. */
#include "lmdb.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <unistd.h>
#endif
#define LIMIT (64u*1024u*1024u)
#define TRY(x) do{int pb_error=(x);if(pb_error){fprintf(stderr,"%s: %d %s\n",#x,pb_error,mdb_strerror(pb_error));exit(2);}}while(0)
#define REQUIRE(x) do{if(!(x)){fprintf(stderr,"assert: %s\n",#x);exit(3);}}while(0)
typedef struct{MDB_val k,v;} Row;
typedef struct{const char* name;unsigned flags;} Table;
static Table tables[8];static int nt;
static uint64_t now_ns(void){
#ifdef _WIN32
 LARGE_INTEGER t,f;QueryPerformanceCounter(&t);QueryPerformanceFrequency(&f);return (uint64_t)((double)t.QuadPart*1e9/f.QuadPart);
#else
 struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return (uint64_t)t.tv_sec*1000000000ull+t.tv_nsec;
#endif
}
static unsigned os_page(void){
#ifdef _WIN32
 SYSTEM_INFO s;GetSystemInfo(&s);return s.dwPageSize;
#else
 return (unsigned)sysconf(_SC_PAGESIZE);
#endif
}
static void path(char* dst,size_t n,const char* root,const char* name){REQUIRE(snprintf(dst,n,"%s/%s.bin",root,name)>0);}
static FILE* input(const char* root,const char* name){char p[4096];path(p,sizeof p,root,name);FILE* f=fopen(p,"rb");REQUIRE(f);return f;}
static unsigned u32(const unsigned char*p){return (unsigned)p[0]|(unsigned)p[1]<<8|(unsigned)p[2]<<16|(unsigned)p[3]<<24;}
static int next(FILE*f,Row*r){
 unsigned char b[8];size_t n=fread(b,1,8,f);if(!n){REQUIRE(feof(f));return 0;}REQUIRE(n==8);
 unsigned k=u32(b),v=u32(b+4);REQUIRE(k&&k<=LIMIT&&v<=LIMIT);
 r->k.mv_size=k;r->v.mv_size=v;r->k.mv_data=malloc(k);r->v.mv_data=malloc(v?v:1);REQUIRE(r->k.mv_data&&r->v.mv_data);
 REQUIRE(fread(r->k.mv_data,1,k,f)==k);REQUIRE(fread(r->v.mv_data,1,v,f)==v);return 1;
}
static void release(Row*r){free(r->k.mv_data);free(r->v.mv_data);}
static int eq(MDB_val a,MDB_val b){return a.mv_size==b.mv_size&&(!a.mv_size||memcmp(a.mv_data,b.mv_data,a.mv_size)==0);}
static void choose(const char* layout){
 nt=0;
 if(!strncmp(layout,"mono-",5))tables[nt++]=(Table){"mono",0};
 else if(!strncmp(layout,"split-",6)){
  tables[nt++]=(Table){"headers",0};tables[nt++]=(Table){"moves",0};tables[nt++]=(Table){"annotations",0};
 }else REQUIRE(0);
 if(strstr(layout,"-flat"))tables[nt++]=(Table){"flat",0};
 else if(strstr(layout,"-dup"))tables[nt++]=(Table){"dup",MDB_DUPSORT|MDB_DUPFIXED};
 else if(strstr(layout,"-list"))tables[nt++]=(Table){"list",0};
 else REQUIRE(0);
 tables[nt++]=(Table){"all",0}; /* Empty for large mainline-only corpus. */
}
#if MDB_VERSION_MAJOR>=1
/* CRC32C (Castagnoli), reflected, init/final xor all ones, little-endian
 * four-byte result. Initialise before opening env; callback is read-only. */
static uint32_t crc_table[256];
static void crc_init(void){
 for(unsigned i=0;i<256;i++){uint32_t c=i;for(unsigned j=0;j<8;j++)c=(c>>1)^((0u-(c&1u))&0x82f63b78u);crc_table[i]=c;}
}
static uint32_t crc_bytes(const unsigned char*p,size_t n){
 uint32_t c=~0u;for(size_t i=0;i<n;i++)c=(c>>8)^crc_table[(c^p[i])&255u];return ~c;
}
static void pb_crc32c(const MDB_val*src,MDB_val*dst,const MDB_val*key){
 (void)key;REQUIRE(dst->mv_size==4);
 uint32_t c=crc_bytes(src->mv_data,src->mv_size);
 unsigned char*d=dst->mv_data;d[0]=(unsigned char)c;d[1]=(unsigned char)(c>>8);d[2]=(unsigned char)(c>>16);d[3]=(unsigned char)(c>>24);
}
#endif
static MDB_env* open_env(const char* file,int ro,int create,int page){
 MDB_env*e=NULL;TRY(mdb_env_create(&e));TRY(mdb_env_set_maxdbs(e,16));TRY(mdb_env_set_maxreaders(e,64));
 size_t map_size=(size_t)2*1024*1024*1024;
 const char* override=getenv("PLYBYTE_LAB_MAP_MIB");
 if(override){unsigned long mib=strtoul(override,NULL,10);REQUIRE(mib>=16&&mib<=16384);map_size=(size_t)mib*1024*1024;}
 TRY(mdb_env_set_mapsize(e,map_size));
#if MDB_VERSION_MAJOR >= 1
 if(create&&page)TRY(mdb_env_set_pagesize(e,page));
#else
 REQUIRE(page==0);
#endif
 unsigned flags=MDB_NOSUBDIR|(ro?MDB_RDONLY:0);
 const char*immutable=getenv("PLYBYTE_LAB_IMMUTABLE");
 if(immutable){REQUIRE(ro&&!strcmp(immutable,"1"));flags|=MDB_NOLOCK;}
 const char* checksum=getenv("PLYBYTE_LAB_CHECKSUM");
 if(checksum&&strcmp(checksum,"off")){
#if MDB_VERSION_MAJOR>=1
  REQUIRE(!strcmp(checksum,"crc32c"));crc_init();REQUIRE(crc_bytes((const unsigned char*)"123456789",9)==0xe3069283u);
  TRY(mdb_env_set_checksum(e,pb_crc32c,4));flags|=MDB_REMAP_CHUNKS;
#else
  REQUIRE(0);
#endif
 }
 uint64_t before_open=now_ns();TRY(mdb_env_open(e,file,flags,0600));
 uint64_t open_ns=now_ns()-before_open;
 MDB_stat st;TRY(mdb_env_stat(e,&st));if(create&&page)REQUIRE(st.ms_psize==(unsigned)page);
 int ma,mi,pa; mdb_version(&ma,&mi,&pa); REQUIRE(ma==MDB_VERSION_MAJOR&&mi==MDB_VERSION_MINOR&&pa==MDB_VERSION_PATCH);
 printf("{\"version\":\"%d.%d.%d\",\"os_page\":%u,\"db_page\":%u,\"max_key\":%d,\"pointer_bytes\":%zu}\n",ma,mi,pa,os_page(),st.ms_psize,mdb_env_get_maxkeysize(e),sizeof(void*));fflush(stdout);
 printf("{\"native_open_ns\":%llu,\"checksum\":\"%s\"}\n",(unsigned long long)open_ns,checksum?checksum:"off");
 return e;
}
static void stats(MDB_txn*t,MDB_dbi d,const char*name){
 MDB_stat st;TRY(mdb_stat(t,d,&st));
 printf("{\"table\":\"%s\",\"depth\":%u,\"branch\":%zu,\"leaf\":%zu,\"overflow\":%zu,\"entries\":%zu}\n",name,st.ms_depth,(size_t)st.ms_branch_pages,(size_t)st.ms_leaf_pages,(size_t)st.ms_overflow_pages,(size_t)st.ms_entries);
}
static void build(MDB_env*e,const char*root,int append){
 uint64_t start=now_ns();MDB_txn*t;TRY(mdb_txn_begin(e,NULL,0,&t));
 for(int j=0;j<nt;j++){
  Table s=tables[j];MDB_dbi d;TRY(mdb_dbi_open(t,s.name,MDB_CREATE|s.flags,&d));
  FILE*f=input(root,s.name);Row r={0},prior={0};int has=0;uint64_t count=0;
  while(next(f,&r)){
   unsigned fl=append?((s.flags&&has&&eq(prior.k,r.k))?MDB_APPENDDUP:MDB_APPEND):0;
   TRY(mdb_put(t,d,&r.k,&r.v,fl));count++;
   if(has){release(&prior);}prior=r;has=1;
  }
  if(has){release(&prior);}fclose(f);stats(t,d,s.name);
  printf("{\"loaded\":\"%s\",\"count\":%llu}\n",s.name,(unsigned long long)count);
 }
 uint64_t pre=now_ns();TRY(mdb_txn_commit(t));uint64_t end=now_ns();
 printf("{\"build_ns\":%llu,\"commit_ns\":%llu}\n",(unsigned long long)(end-start),(unsigned long long)(end-pre));
}
static void verify(MDB_env*e,const char*root,int patched){
 MDB_txn*t;TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));
 for(int j=0;j<nt;j++){
  Table s=tables[j];MDB_dbi d;TRY(mdb_dbi_open(t,s.name,0,&d));
  unsigned flags;TRY(mdb_dbi_flags(t,d,&flags));REQUIRE(flags==s.flags);
  FILE*f=input(root,s.name);MDB_cursor*c;TRY(mdb_cursor_open(t,d,&c));MDB_val k,v;Row r;int rc;uint64_t count=0;
  while(next(f,&r)){
   if(patched&&count==0&&(!strcmp(s.name,"mono")||!strcmp(s.name,"headers")||!strcmp(s.name,"moves")||!strcmp(s.name,"annotations"))){
    char name[64];snprintf(name,sizeof name,"%s%s",patched==2?"patch-header-":patched==3?"patch-annotation-":"patch-",s.name);FILE*pf=input(root,name);Row p;REQUIRE(next(pf,&p));REQUIRE(eq(p.k,r.k));release(&r);r=p;fclose(pf);
   }
   rc=mdb_cursor_get(c,&k,&v,count?MDB_NEXT:MDB_FIRST);TRY(rc);
   REQUIRE(eq(k,r.k)&&eq(v,r.v));count++;release(&r);
  }
  REQUIRE(mdb_cursor_get(c,&k,&v,count?MDB_NEXT:MDB_FIRST)==MDB_NOTFOUND);
  mdb_cursor_close(c);fclose(f);stats(t,d,s.name);
 }
 mdb_txn_abort(t);
 printf("{\"verified\":true,\"patched\":%d}\n",patched);
}
static uint32_t be32(const unsigned char*b){return (uint32_t)b[0]<<24|(uint32_t)b[1]<<16|(uint32_t)b[2]<<8|b[3];}
static uint64_t be64(const unsigned char*b){uint64_t n=0;for(int i=0;i<8;i++)n=n*256+b[i];return n;}
static uint64_t var(const unsigned char*b,size_t n,size_t*i){uint64_t v=0;for(unsigned s=0;s<64;s+=7){REQUIRE(*i<n);unsigned x=b[(*i)++];v|=(uint64_t)(x&127)<<s;if(x<128)return v;}REQUIRE(0);return 0;}
static void probes(MDB_env*e,const char*root){
 Table s=tables[nt-2];MDB_txn*t;TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));MDB_dbi d;TRY(mdb_dbi_open(t,s.name,0,&d));
 FILE*f=input(root,"probes");Row p;while(next(f,&p)){
  REQUIRE(p.k.mv_size==40&&p.v.mv_size%16==0);unsigned char* expected=p.v.mv_data;
  uint64_t timing[30];size_t count=p.v.mv_size/16;
  for(int rep=0;rep<30;rep++){
   MDB_val k=p.k,v;MDB_cursor*c=NULL;size_t got=0;uint64_t start=now_ns();
   if(!strcmp(s.name,"list")){
    TRY(mdb_get(t,d,&k,&v));size_t i=0;uint64_t id=0;
    while(i<v.mv_size){id+=var(v.mv_data,v.mv_size,&i);uint64_t ply=var(v.mv_data,v.mv_size,&i),move=var(v.mv_data,v.mv_size,&i);
     REQUIRE(got<count);unsigned char*b=expected+16*got;REQUIRE(id==be64(b)&&ply==be32(b+8)&&move==be32(b+12));got++;
    }
   }else{
    TRY(mdb_cursor_open(t,d,&c));int rc;
    if(s.flags){
     rc=mdb_cursor_get(c,&k,&v,MDB_SET_KEY);
     while(rc==0){REQUIRE(got<count&&v.mv_size==16&&!memcmp(v.mv_data,expected+16*got,16));got++;rc=mdb_cursor_get(c,&k,&v,MDB_NEXT_DUP);}
    }else{
     unsigned char key[56];memcpy(key,p.k.mv_data,40);memset(key+40,0,16);k.mv_data=key;k.mv_size=56;
     rc=mdb_cursor_get(c,&k,&v,MDB_SET_RANGE);
     while(rc==0&&k.mv_size==56&&!memcmp(k.mv_data,p.k.mv_data,40)){REQUIRE(got<count&&!memcmp((unsigned char*)k.mv_data+40,expected+16*got,16));got++;rc=mdb_cursor_get(c,&k,&v,MDB_NEXT);}
    }
    REQUIRE(rc==0||rc==MDB_NOTFOUND);mdb_cursor_close(c);
   }
   timing[rep]=now_ns()-start;REQUIRE(got==count);
  }
  printf("{\"probe_occurrences\":%zu,\"verified_samples_ns\":[",count);for(int r=0;r<30;r++)printf("%s%llu",r?",":"",(unsigned long long)timing[r]);puts("]}");
  release(&p);
 }fclose(f);mdb_txn_abort(t);
}
static void read_bench(MDB_env*e,const char*root){
 // Sample actual logical rows from each partition; verify exact bytes and
 // distinguish point access, complete verified scan, and occurrence lookup.
 for(int j=0;j<nt-2;j++){
  Table s=tables[j];FILE*f=input(root,s.name);Row sample[128];unsigned n=0;
  // 128 reproducible IDs spread across the input, bounded sample memory.
  Row r;uint64_t count=0;
  while(next(f,&r)){
   count++;
   if(n<128){sample[n++]=r;}
   else {uint64_t x=count*6364136223846793005ull+1442695040888963407ull;uint64_t slot=x%count;
    if(slot<128){release(&sample[slot]);sample[slot]=r;}else release(&r);}
  }
  fclose(f);REQUIRE(n);
  MDB_txn*t;MDB_dbi d;TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));TRY(mdb_dbi_open(t,s.name,0,&d));
  for(unsigned i=0;i<n;i++){MDB_val v;TRY(mdb_get(t,d,&sample[i].k,&v));REQUIRE(eq(v,sample[i].v));}
  printf("{\"table\":\"%s\",\"point_batch\":%u,\"point_ns\":[",s.name,n);
  for(int j=0;j<30;j++){
   uint64_t start=now_ns();size_t total=0;
   for(unsigned i=0;i<n;i++){MDB_val v;TRY(mdb_get(t,d,&sample[i].k,&v));REQUIRE(v.mv_size==sample[i].v.mv_size);total+=v.mv_size;}
   printf("%s%llu",j?",":"",(unsigned long long)(now_ns()-start));REQUIRE(total>0);
  }
  puts("]}");
  for(unsigned i=0;i<n;i++){MDB_val v;TRY(mdb_get(t,d,&sample[i].k,&v));REQUIRE(eq(v,sample[i].v));release(&sample[i]);}
  mdb_txn_abort(t);
 }
}
static void patch_kind(MDB_env*e,const char*root,int repeat,const char*kind){
 const char*prefix=!strcmp(kind,"header")?"patch-header-":!strcmp(kind,"annotation")?"patch-annotation-":"patch-";
 for(int i=0;i<(repeat<0?-repeat:repeat);i++){
  uint64_t start=now_ns();MDB_txn*t;TRY(mdb_txn_begin(e,NULL,0,&t));int patched=(repeat<0?0:i%2==0);unsigned writes=0;
  for(int j=0;j<nt-2;j++){
   Table s=tables[j];
   if(!strcmp(kind,"header")&&strcmp(s.name,"mono")&&strcmp(s.name,"headers"))continue;
   if(!strcmp(kind,"annotation")&&strcmp(s.name,"mono")&&strcmp(s.name,"annotations"))continue;
   MDB_dbi d;TRY(mdb_dbi_open(t,s.name,0,&d));char name[64];snprintf(name,sizeof name,"%s%s",patched?prefix:"",s.name);
   FILE*f=input(root,name);Row r;REQUIRE(next(f,&r));fclose(f);
   MDB_val prior;TRY(mdb_get(t,d,&r.k,&prior));if(!eq(prior,r.v)){TRY(mdb_put(t,d,&r.k,&r.v,0));writes++;}release(&r);
  }
  if(strcmp(kind,"both"))REQUIRE(writes==1);
  uint64_t pre=now_ns();TRY(mdb_txn_commit(t));uint64_t end=now_ns();
  printf("{\"patch_ns\":%llu,\"commit_ns\":%llu,\"kind\":\"%s\",\"changed_records\":%u,\"posting_writes\":0}\n",(unsigned long long)(end-start),(unsigned long long)(end-pre),kind,writes);
 }
}
static void patch(MDB_env*e,const char*root,int repeat){patch_kind(e,root,repeat,"both");}
int main(int argc,char**argv){
 setvbuf(stdout,NULL,_IONBF,0);
 REQUIRE(argc>=5);const char* mode=argv[1],*db=argv[2],*root=argv[3];choose(argv[4]);
 int page=argc>5?atoi(argv[5]):0;
 int creating=!strcmp(mode,"build")||!strcmp(mode,"header-build");
 int header_only=!strcmp(mode,"header-build")||!strcmp(mode,"header-read");
 if(header_only){nt=1;tables[0].name="headers";tables[0].flags=0;}
 int ro=!strcmp(mode,"verify")||!strcmp(mode,"verify-patched")||!strcmp(mode,"verify-header")||!strcmp(mode,"verify-annotation")||!strcmp(mode,"compact")||!strcmp(mode,"backup")||!strcmp(mode,"header-read")||!strcmp(mode,"read-bench")||!strcmp(mode,"hold");
 MDB_env*e=open_env(db,ro,creating,page);
 if(creating)build(e,root,argc>6?atoi(argv[6]):0);
 else if(!strcmp(mode,"verify")||!strcmp(mode,"verify-patched")||!strcmp(mode,"header-read")){verify(e,root,!strcmp(mode,"verify-patched"));if(!header_only)probes(e,root);}
 else if(!strcmp(mode,"read-bench")){uint64_t t=now_ns();verify(e,root,0);printf("{\"verified_scan_ns\":%llu}\n",(unsigned long long)(now_ns()-t));read_bench(e,root);probes(e,root);}
 else if(!strcmp(mode,"patch"))patch(e,root,argc>6?atoi(argv[6]):1);
 else if(!strcmp(mode,"patch-header")||!strcmp(mode,"patch-annotation"))patch_kind(e,root,argc>6?atoi(argv[6]):1,!strcmp(mode,"patch-header")?"header":"annotation");
 else if(!strcmp(mode,"reset-header")||!strcmp(mode,"reset-annotation"))patch_kind(e,root,-1,!strcmp(mode,"reset-header")?"header":"annotation");
 else if(!strcmp(mode,"verify-header")||!strcmp(mode,"verify-annotation")){verify(e,root,!strcmp(mode,"verify-header")?2:3);probes(e,root);}
 else if(!strcmp(mode,"compact")||!strcmp(mode,"backup")){REQUIRE(argc==7);TRY(mdb_env_copy2(e,argv[6],!strcmp(mode,"compact")?MDB_CP_COMPACT:0));}
 else if(!strcmp(mode,"hold")){
  MDB_txn*t;MDB_dbi d;TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));TRY(mdb_dbi_open(t,"headers",0,&d));
  FILE*f=input(root,"headers");Row row;REQUIRE(next(f,&row));fclose(f);
  MDB_val v;TRY(mdb_get(t,d,&row.k,&v));REQUIRE(eq(v,row.v));
  puts("READY");fflush(stdout);REQUIRE(getchar()!=EOF);
  TRY(mdb_get(t,d,&row.k,&v));REQUIRE(eq(v,row.v));release(&row);mdb_txn_abort(t);
 }
 else REQUIRE(0);
 MDB_envinfo info;TRY(mdb_env_info(e,&info));printf("{\"last_page\":%zu,\"last_txn\":%zu}\n",(size_t)info.me_last_pgno,(size_t)info.me_last_txnid);mdb_env_close(e);return 0;
}
