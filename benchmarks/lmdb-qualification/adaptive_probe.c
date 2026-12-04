/* Experimental adaptive posting implementation. One native environment,
 * ordinary LMDB transactions, explicit canonical byte encoding. */
#define main baseline_main
#include "native_probe.c"
#undef main
#define WIDTH 16u
static unsigned rare_max=8, seg_shift=8, packed_rare=0, representative_schema=0;
#define RARE_MAX rare_max
#define DELTA_MAX 32u
#define SEG_SHIFT seg_shift
#define MAX_HITS (LIMIT/WIDTH)
typedef struct{unsigned char *a;size_t n,cap;} Hits;
typedef struct{MDB_dbi rare,hot,base,delta,headers,moves,ann,all,entities,metadata,aggregates;} A;
static void grow(Hits*h,size_t n){
 REQUIRE(n<=MAX_HITS);
 if(n<=h->cap)return;
 size_t c=h->cap?h->cap:16;while(c<n)c*=2;REQUIRE(c<=MAX_HITS);
 void*p=realloc(h->a,c*WIDTH);REQUIRE(p);h->a=p;h->cap=c;
}
static void push(Hits*h,const void*p){grow(h,h->n+1);memcpy(h->a+h->n*WIDTH,p,WIDTH);h->n++;}
static void clear(Hits*h){free(h->a);memset(h,0,sizeof *h);}
static void bewrite(unsigned char*p,uint64_t n,unsigned bytes){for(unsigned j=bytes;j;j--){p[j-1]=(unsigned char)n;n>>=8;}REQUIRE(!n);}
static MDB_val val(void*p,size_t n){MDB_val v={n,p};return v;}
static void put(MDB_txn*t,MDB_dbi d,MDB_val k,MDB_val v,unsigned flags){TRY(mdb_put(t,d,&k,&v,flags));}
static void del(MDB_txn*t,MDB_dbi d,MDB_val k,MDB_val*v){int rc=mdb_del(t,d,&k,v);REQUIRE(rc==0||rc==MDB_NOTFOUND);}
static int get(MDB_txn*t,MDB_dbi d,MDB_val k,MDB_val*v){int rc=mdb_get(t,d,&k,v);if(rc==MDB_NOTFOUND)return 0;TRY(rc);return 1;}
static void open_a(MDB_txn*t,A*a,unsigned create){
 TRY(mdb_dbi_open(t,"headers",create,&a->headers));
 TRY(mdb_dbi_open(t,"moves",create,&a->moves));
 TRY(mdb_dbi_open(t,"annotations",create,&a->ann));
 TRY(mdb_dbi_open(t,"all",create,&a->all));
 TRY(mdb_dbi_open(t,"ad-rare",create|((create&&!packed_rare)?(MDB_DUPSORT|MDB_DUPFIXED):0),&a->rare));
 MDB_dbi config;TRY(mdb_dbi_open(t,"ad-config",create,&config));
 unsigned char bytes[5]={1,(unsigned char)packed_rare,(unsigned char)rare_max,(unsigned char)seg_shift,(unsigned char)representative_schema};
 MDB_val ck=val("schema",6), cv=val(bytes,5),got;
 if(create)put(t,config,ck,cv,MDB_NOOVERWRITE);
 else{REQUIRE(get(t,config,ck,&got)&&eq(cv,got));}
 TRY(mdb_dbi_open(t,"ad-hot",create,&a->hot));
 TRY(mdb_dbi_open(t,"ad-base",create,&a->base));
 TRY(mdb_dbi_open(t,"ad-delta",create|(create?(MDB_DUPSORT|MDB_DUPFIXED):0),&a->delta));
 if(representative_schema){
  TRY(mdb_dbi_open(t,"entities",create,&a->entities));
  TRY(mdb_dbi_open(t,"metadata",create,&a->metadata));
  TRY(mdb_dbi_open(t,"aggregates",create,&a->aggregates));
 }
}
static void segkey(unsigned char*k,const unsigned char*pos,const unsigned char*hit){memcpy(k,pos,40);bewrite(k+40,be64(hit)>>SEG_SHIFT,8);}
static size_t vput(unsigned char*p,uint64_t n){size_t j=0;while(n>=128){p[j++]=(unsigned char)n|128;n>>=7;}p[j++]=(unsigned char)n;return j;}
static void encode(MDB_txn*t,A*a,const unsigned char*k,Hits*h){
 MDB_val key=val((void*)k,48);
 if(!h->n){del(t,a->base,key,NULL);return;}
 REQUIRE(h->n<=LIMIT/30);unsigned char*b=malloc(h->n*30);REQUIRE(b);size_t n=0;
 uint64_t last=be64(k+40)<<SEG_SHIFT;
 for(size_t i=0;i<h->n;i++){
  unsigned char*x=h->a+i*WIDTH;uint64_t id=be64(x);
  REQUIRE(id>=last&&(id>>SEG_SHIFT)==be64(k+40));
  n+=vput(b+n,id-last);last=id;n+=vput(b+n,be32(x+8));n+=vput(b+n,be32(x+12));
 }
 put(t,a->base,key,val(b,n),0);free(b);
}
static void decode(MDB_val v,const unsigned char*k,Hits*h){
 size_t at=0;uint64_t id=be64(k+40)<<SEG_SHIFT;
 while(at<v.mv_size){
  uint64_t d=var(v.mv_data,v.mv_size,&at);REQUIRE(d<=UINT64_MAX-id);id+=d;
  uint64_t ply=var(v.mv_data,v.mv_size,&at),move=var(v.mv_data,v.mv_size,&at);
  REQUIRE((id>>SEG_SHIFT)==be64(k+40)&&ply<=UINT32_MAX&&move<=65536);
  unsigned char x[16];bewrite(x,id,8);bewrite(x+8,ply,4);bewrite(x+12,move,4);
  REQUIRE(!h->n||memcmp(h->a+(h->n-1)*WIDTH,x,WIDTH)<0);push(h,x);
 }
}
static void modify(Hits*h,const unsigned char*x,int add){
 size_t lo=0,hi=h->n;while(lo<hi){size_t m=(lo+hi)/2;if(memcmp(h->a+m*WIDTH,x,WIDTH)<0)lo=m+1;else hi=m;}
 int found=lo<h->n&&!memcmp(h->a+lo*WIDTH,x,WIDTH);
 if(add&&!found){grow(h,h->n+1);memmove(h->a+(lo+1)*WIDTH,h->a+lo*WIDTH,(h->n-lo)*WIDTH);memcpy(h->a+lo*WIDTH,x,WIDTH);h->n++;}
 if(!add&&found){memmove(h->a+lo*WIDTH,h->a+(lo+1)*WIDTH,(h->n-lo-1)*WIDTH);h->n--;}
}
static void duplicates(MDB_txn*t,MDB_dbi d,MDB_val key,Hits*h){
 MDB_cursor*c;TRY(mdb_cursor_open(t,d,&c));MDB_val v;int rc=mdb_cursor_get(c,&key,&v,MDB_SET_KEY);
 while(rc==0){REQUIRE(v.mv_size==WIDTH);push(h,v.mv_data);rc=mdb_cursor_get(c,&key,&v,MDB_NEXT_DUP);}
 REQUIRE(rc==MDB_NOTFOUND);mdb_cursor_close(c);
}
/* Front-coded bounded rare blocks. Sorted exact keys; each block stores
 * its first full key as the LMDB key. Prefix compression is lossless. */
#define RB_MAX 64u
typedef struct {unsigned char key[40];Hits h;} RareItem;
typedef struct {RareItem item[RB_MAX+1];size_t n;} RareBlock;
static void rb_clear(RareBlock*b){for(size_t i=0;i<b->n;i++)clear(&b->item[i].h);memset(b,0,sizeof *b);}
static void rb_decode(MDB_val key,MDB_val v,RareBlock*b){
 REQUIRE(key.mv_size==40&&v.mv_size>=1);
 const unsigned char*p=v.mv_data;size_t at=0;unsigned count=p[at++];
 REQUIRE(count>0&&count<=RB_MAX);
 for(unsigned i=0;i<count;i++){
  RareItem*x=&b->item[b->n++];unsigned prefix=i?0:40;
  if(i){REQUIRE(at<v.mv_size);prefix=p[at++];REQUIRE(prefix<40&&at+40-prefix<=v.mv_size);memcpy(x->key,b->item[i-1].key,prefix);memcpy(x->key+prefix,p+at,40-prefix);at+=40-prefix;REQUIRE(memcmp(b->item[i-1].key,x->key,40)<0);}
  else memcpy(x->key,key.mv_data,40);
  uint64_t count_hits=var(p,v.mv_size,&at),id=0;REQUIRE(count_hits&&count_hits<=RARE_MAX);
  for(uint64_t j=0;j<count_hits;j++){
   uint64_t d=var(p,v.mv_size,&at);REQUIRE(d<=UINT64_MAX-id);id+=d;
   uint64_t ply=var(p,v.mv_size,&at),move=var(p,v.mv_size,&at);REQUIRE(ply<=UINT32_MAX&&move<=65536);
   unsigned char hit[16];bewrite(hit,id,8);bewrite(hit+8,ply,4);bewrite(hit+12,move,4);
   REQUIRE(!x->h.n||memcmp(x->h.a+(x->h.n-1)*WIDTH,hit,WIDTH)<0);push(&x->h,hit);
  }
 }
 REQUIRE(at==v.mv_size);
}
static void rb_write(MDB_txn*t,A*a,RareItem*items,size_t n){
 REQUIRE(n&&n<=RB_MAX);
 size_t cap=1+n*(41+10+RARE_MAX*30);unsigned char*p=malloc(cap);REQUIRE(p);size_t at=0;p[at++]=(unsigned char)n;
 for(size_t i=0;i<n;i++){
  RareItem*x=&items[i];REQUIRE(x->h.n&&x->h.n<=RARE_MAX);
  if(i){unsigned prefix=0;while(prefix<40&&items[i-1].key[prefix]==x->key[prefix])prefix++;
   REQUIRE(prefix<40&&memcmp(items[i-1].key,x->key,40)<0);p[at++]=(unsigned char)prefix;memcpy(p+at,x->key+prefix,40-prefix);at+=40-prefix;}
  at+=vput(p+at,x->h.n);uint64_t last=0;
  for(size_t j=0;j<x->h.n;j++){unsigned char*h=x->h.a+j*WIDTH;uint64_t id=be64(h);REQUIRE(id>=last);at+=vput(p+at,id-last);last=id;at+=vput(p+at,be32(h+8));at+=vput(p+at,be32(h+12));}
 }
 REQUIRE(at<=cap);put(t,a->rare,val(items[0].key,40),val(p,at),MDB_NOOVERWRITE);free(p);
}
static void rb_find(MDB_txn*t,A*a,MDB_val key,RareBlock*b){
 MDB_cursor*c;TRY(mdb_cursor_open(t,a->rare,&c));MDB_val k=key,v;int rc=mdb_cursor_get(c,&k,&v,MDB_SET_RANGE);
 if(rc==MDB_NOTFOUND)rc=mdb_cursor_get(c,&k,&v,MDB_LAST);
 else{TRY(rc);if(!eq(k,key))rc=mdb_cursor_get(c,&k,&v,MDB_PREV);}
 if(rc==0)rb_decode(k,v,b);else REQUIRE(rc==MDB_NOTFOUND);
 mdb_cursor_close(c);
}
static size_t rb_slot(RareBlock*b,MDB_val key){
 size_t i=0;while(i<b->n&&memcmp(b->item[i].key,key.mv_data,40)<0)i++;return i;
}
static void rb_read(MDB_txn*t,A*a,MDB_val key,Hits*h){
 RareBlock b={0};rb_find(t,a,key,&b);size_t i=rb_slot(&b,key);
 if(i<b.n&&!memcmp(b.item[i].key,key.mv_data,40)){*h=b.item[i].h;memset(&b.item[i].h,0,sizeof(Hits));}
 rb_clear(&b);
}
static void rb_replace(MDB_txn*t,A*a,MDB_val key,Hits*h){
 RareBlock b={0};rb_find(t,a,key,&b);size_t i=rb_slot(&b,key);
 if(b.n)del(t,a->rare,val(b.item[0].key,40),NULL);
 if(i<b.n&&!memcmp(b.item[i].key,key.mv_data,40)){
  clear(&b.item[i].h);
  if(!h->n){memmove(&b.item[i],&b.item[i+1],(b.n-i-1)*sizeof(RareItem));b.n--;}
  else{b.item[i].h=*h;memset(h,0,sizeof *h);}
 }else if(h->n){
  REQUIRE(b.n<=RB_MAX);memmove(&b.item[i+1],&b.item[i],(b.n-i)*sizeof(RareItem));memcpy(b.item[i].key,key.mv_data,40);
  b.item[i].h=*h;memset(h,0,sizeof *h);b.n++;
 }
 if(b.n>RB_MAX){size_t half=b.n/2;rb_write(t,a,b.item,half);rb_write(t,a,b.item+half,b.n-half);}
 else if(b.n)rb_write(t,a,b.item,b.n);
 rb_clear(&b);
}
static size_t rb_count(MDB_txn*t,A*a){
 MDB_cursor*c;TRY(mdb_cursor_open(t,a->rare,&c));MDB_val k,v;int rc=mdb_cursor_get(c,&k,&v,MDB_FIRST);size_t n=0;
 unsigned char last[40];int has=0;
 while(rc==0){RareBlock b={0};rb_decode(k,v,&b);if(has)REQUIRE(memcmp(last,b.item[0].key,40)<0);memcpy(last,b.item[b.n-1].key,40);has=1;n+=b.n;rb_clear(&b);rc=mdb_cursor_get(c,&k,&v,MDB_NEXT);}
 REQUIRE(rc==MDB_NOTFOUND);mdb_cursor_close(c);return n;
}
static void rare_read(MDB_txn*t,A*a,MDB_val key,Hits*h){
 if(packed_rare==2){rb_read(t,a,key,h);return;}
 if(!packed_rare){duplicates(t,a->rare,key,h);return;}
 MDB_val v;if(!get(t,a->rare,key,&v))return;
 size_t at=0;uint64_t id=0;
 while(at<v.mv_size){
  uint64_t d=var(v.mv_data,v.mv_size,&at);REQUIRE(d<=UINT64_MAX-id);id+=d;
  uint64_t ply=var(v.mv_data,v.mv_size,&at),move=var(v.mv_data,v.mv_size,&at);
  REQUIRE(ply<=UINT32_MAX&&move<=65536);
  unsigned char x[16];bewrite(x,id,8);bewrite(x+8,ply,4);bewrite(x+12,move,4);
  REQUIRE(!h->n||memcmp(h->a+(h->n-1)*WIDTH,x,WIDTH)<0);push(h,x);REQUIRE(h->n<=RARE_MAX);
 }
}
static void rare_write(MDB_txn*t,A*a,MDB_val key,Hits*h){
 REQUIRE(packed_rare&&h->n<=RARE_MAX);
 if(packed_rare==2){rb_replace(t,a,key,h);return;}
 if(!h->n){del(t,a->rare,key,NULL);return;}
 unsigned char b[32*30];size_t n=0;uint64_t last=0;
 for(size_t i=0;i<h->n;i++){
  unsigned char*x=h->a+i*WIDTH;uint64_t id=be64(x);REQUIRE(id>=last);
  n+=vput(b+n,id-last);last=id;n+=vput(b+n,be32(x+8));n+=vput(b+n,be32(x+12));
 }
 put(t,a->rare,key,val(b,n),0);
}
static void merged(MDB_txn*t,A*a,const unsigned char*k,Hits*h,size_t*nd){
 MDB_val key=val((void*)k,48),v;
 if(get(t,a->base,key,&v))decode(v,k,h);
 MDB_cursor*c;TRY(mdb_cursor_open(t,a->delta,&c));int rc=mdb_cursor_get(c,&key,&v,MDB_SET_KEY);*nd=0;
 while(rc==0){REQUIRE(v.mv_size==17);unsigned char*x=v.mv_data;REQUIRE(x[16]<=1);modify(h,x,x[16]);(*nd)++;rc=mdb_cursor_get(c,&key,&v,MDB_NEXT_DUP);}
 REQUIRE(rc==MDB_NOTFOUND);mdb_cursor_close(c);
}
static void create_hot(MDB_txn*t,A*a,unsigned char*pos,Hits*h){
 unsigned char marker=1;put(t,a->hot,val(pos,40),val(&marker,1),0);
 size_t i=0;
 while(i<h->n){size_t j=i+1;uint64_t segment=be64(h->a+i*WIDTH)>>SEG_SHIFT;
  while(j<h->n&&(be64(h->a+j*WIDTH)>>SEG_SHIFT)==segment)j++;
  unsigned char k[48];segkey(k,pos,h->a+i*WIDTH);
  Hits block={h->a+i*WIDTH,j-i,j-i};encode(t,a,k,&block);i=j;
 }
}
static void initial_group(MDB_txn*t,A*a,unsigned char*pos,Hits*h){
 if(h->n<=RARE_MAX){if(packed_rare)rare_write(t,a,val(pos,40),h);else for(size_t i=0;i<h->n;i++)put(t,a->rare,val(pos,40),val(h->a+i*WIDTH,WIDTH),MDB_NODUPDATA);}
 else create_hot(t,a,pos,h);
}
static void update(MDB_txn*t,A*a,unsigned char*pos,unsigned char*hit,int add){
 MDB_val k=val(pos,40),v;
 if(!get(t,a->hot,k,&v)){
  if(packed_rare){
   Hits h={0};rare_read(t,a,k,&h);size_t before=h.n;modify(&h,hit,add);
   REQUIRE(add?h.n==before+1:h.n+1==before);
   if(h.n>RARE_MAX){create_hot(t,a,pos,&h);if(packed_rare==2){Hits empty={0};rb_replace(t,a,k,&empty);}else del(t,a->rare,k,NULL);}
   else rare_write(t,a,k,&h);
   clear(&h);return;
  }
  if(add)put(t,a->rare,k,val(hit,WIDTH),MDB_NODUPDATA);
  else {MDB_val h=val(hit,WIDTH);TRY(mdb_del(t,a->rare,&k,&h));}
  if(add){Hits h={0};duplicates(t,a->rare,k,&h);if(h.n>RARE_MAX){create_hot(t,a,pos,&h);if(packed_rare==2){Hits empty={0};rb_replace(t,a,k,&empty);}else del(t,a->rare,k,NULL);}clear(&h);}
  return;
 }
 unsigned char s[48],d[17];segkey(s,pos,hit);memcpy(d,hit,16);
 MDB_val sk=val(s,48);d[16]=(unsigned char)!add;MDB_val opposite=val(d,17);
 // Last edit wins for exactly this occurrence, with canonical sorted key/value.
 del(t,a->delta,sk,&opposite);d[16]=(unsigned char)add;
 put(t,a->delta,sk,val(d,17),MDB_NODUPDATA);
 // Only inspect duplicate count, merge at threshold; no full hot position rewrite.
 MDB_cursor*c;TRY(mdb_cursor_open(t,a->delta,&c));MDB_val value;TRY(mdb_cursor_get(c,&sk,&value,MDB_SET_KEY));
 size_t count;TRY(mdb_cursor_count(c,&count));mdb_cursor_close(c);
 if(count>=DELTA_MAX){Hits h={0};size_t n;merged(t,a,s,&h,&n);encode(t,a,s,&h);clear(&h);del(t,a->delta,sk,NULL);}
}
static int minseg(MDB_cursor*c,const unsigned char*pos,unsigned char*s,int first){
 MDB_val k=val(s,48),v;int rc=mdb_cursor_get(c,&k,&v,first?MDB_SET_RANGE:MDB_NEXT_NODUP);
 if(rc==MDB_NOTFOUND)return 0;
 TRY(rc);REQUIRE(k.mv_size==48);
 if(memcmp(k.mv_data,pos,40))return 0;
 memcpy(s,k.mv_data,48);return 1;
}
static void lookup(MDB_txn*t,A*a,unsigned char*pos,Hits*h){
 MDB_val v;
 if(!get(t,a->hot,val(pos,40),&v)){rare_read(t,a,val(pos,40),h);return;}
 unsigned char b[48]={0},d[48]={0};memcpy(b,pos,40);memcpy(d,pos,40);
 MDB_cursor*bc,*dc;TRY(mdb_cursor_open(t,a->base,&bc));TRY(mdb_cursor_open(t,a->delta,&dc));
 int bh=minseg(bc,pos,b,1),dh=minseg(dc,pos,d,1);
 while(bh||dh){int cmp=!bh?1:!dh?-1:memcmp(b,d,48);
  unsigned char key[48];memcpy(key,cmp<=0?b:d,48);
  Hits block={0};size_t nd;merged(t,a,key,&block,&nd);REQUIRE(nd<DELTA_MAX);
  grow(h,h->n+block.n);if(block.n)memcpy(h->a+h->n*WIDTH,block.a,block.n*WIDTH);h->n+=block.n;clear(&block);
  if(cmp<=0)bh=minseg(bc,pos,b,0);
  if(cmp>=0)dh=minseg(dc,pos,d,0);
 }
 mdb_cursor_close(bc);mdb_cursor_close(dc);
}
typedef void (*Group)(MDB_txn*,A*,unsigned char*,Hits*,void*);
static void groups(MDB_txn*t,A*a,const char*root,Group f,void*context){
 FILE*fp=input(root,"dup");Row r;Hits h={0};unsigned char k[40];int has=0;
 while(next(fp,&r)){
  REQUIRE(r.k.mv_size==40&&r.v.mv_size==WIDTH);
  if(has&&memcmp(k,r.k.mv_data,40)){f(t,a,k,&h,context);h.n=0;has=0;}
  if(!has){memcpy(k,r.k.mv_data,40);has=1;}
  REQUIRE(!h.n||memcmp(h.a+(h.n-1)*WIDTH,r.v.mv_data,WIDTH)<0);
  push(&h,r.v.mv_data);release(&r);
 }
 if(has)f(t,a,k,&h,context);
 clear(&h);fclose(fp);
}
static void init_cb(MDB_txn*t,A*a,unsigned char*k,Hits*h,void*ctx){
 if(packed_rare!=2||h->n>RARE_MAX){initial_group(t,a,k,h);return;}
 RareBlock*b=ctx;
 if(b->n==RB_MAX){rb_write(t,a,b->item,b->n);rb_clear(b);}
 RareItem*x=&b->item[b->n++];memcpy(x->key,k,40);
 grow(&x->h,h->n);memcpy(x->h.a,h->a,h->n*WIDTH);x->h.n=h->n;
}
typedef struct{uint64_t deleted;size_t count,groups,rare,hot;RareBlock cache;} Check;
static void check_cb(MDB_txn*t,A*a,unsigned char*k,Hits*h,void*ctx){
 Check*c=ctx;Hits actual={0};
 if(packed_rare==2&&h->n<=RARE_MAX){
  RareBlock*b=&c->cache;
  if(!b->n||memcmp(k,b->item[0].key,40)<0||memcmp(k,b->item[b->n-1].key,40)>0){rb_clear(b);rb_find(t,a,val(k,40),b);}
  size_t i=rb_slot(b,val(k,40));if(i<b->n&&!memcmp(k,b->item[i].key,40)){Hits*x=&b->item[i].h;grow(&actual,x->n);memcpy(actual.a,x->a,x->n*WIDTH);actual.n=x->n;}
 }else lookup(t,a,k,&actual);
 size_t n=0;
 for(size_t i=0;i<h->n;i++){unsigned char*x=h->a+i*WIDTH;if(c->deleted&&be64(x)==c->deleted)continue;REQUIRE(n<actual.n&&!memcmp(x,actual.a+n*WIDTH,WIDTH));n++;}
 REQUIRE(n==actual.n);c->count+=n;c->groups++;
 if(h->n<=RARE_MAX)c->rare+=packed_rare?(n>0):n;else c->hot++;
 clear(&actual);
}
static void verify_game_table(MDB_txn*t,MDB_dbi d,const char*root,const char*name,uint64_t deleted,int game_offset){
 FILE*f=input(root,name);Row r;MDB_cursor*c;TRY(mdb_cursor_open(t,d,&c));MDB_val k,v;size_t count=0;
 while(next(f,&r)){
  if(game_offset>=0)REQUIRE(r.k.mv_size>=(size_t)game_offset+8);
  if(deleted&&game_offset>=0&&be64((unsigned char*)r.k.mv_data+game_offset)==deleted){release(&r);continue;}
  TRY(mdb_cursor_get(c,&k,&v,count?MDB_NEXT:MDB_FIRST));REQUIRE(eq(k,r.k)&&eq(v,r.v));count++;release(&r);
 }
 REQUIRE(mdb_cursor_get(c,&k,&v,count?MDB_NEXT:MDB_FIRST)==MDB_NOTFOUND);
 mdb_cursor_close(c);fclose(f);
}
static void verify_a(MDB_txn*t,A*a,const char*root,uint64_t deleted){
 Check c={0};c.deleted=deleted;groups(t,a,root,check_cb,&c);rb_clear(&c.cache);
 // All keys in these tables must originate from the fixture. The only edits
 // are removal/reinsertion of those same occurrences. Check orphan keys
 // by scanning rare + hot against the expected position count.
 MDB_stat st1,st2;TRY(mdb_stat(t,a->rare,&st1));TRY(mdb_stat(t,a->hot,&st2));REQUIRE((packed_rare==2?rb_count(t,a):st1.ms_entries)==c.rare&&st2.ms_entries==c.hot);
 MDB_dbi segments[]={a->base,a->delta};
 for(int i=0;i<2;i++){
  MDB_cursor*cursor;TRY(mdb_cursor_open(t,segments[i],&cursor));MDB_val k,v;int rc=mdb_cursor_get(cursor,&k,&v,MDB_FIRST);
  while(rc==0){REQUIRE(k.mv_size==48);MDB_val marker;REQUIRE(get(t,a->hot,val(k.mv_data,40),&marker));rc=mdb_cursor_get(cursor,&k,&v,MDB_NEXT_NODUP);}
  REQUIRE(rc==MDB_NOTFOUND);mdb_cursor_close(cursor);
 }
 verify_game_table(t,a->headers,root,"headers",deleted,0);verify_game_table(t,a->moves,root,"moves",deleted,0);
 verify_game_table(t,a->ann,root,"annotations",deleted,0);verify_game_table(t,a->all,root,"all",deleted,40);
 if(representative_schema){
  verify_game_table(t,a->entities,root,"entities",0,-1);
  verify_game_table(t,a->metadata,root,"metadata",deleted,5);
  verify_game_table(t,a->aggregates,root,deleted?"delete-aggregates":"aggregates",0,-1);
 }
 printf("{\"verified_occurrences\":%zu,\"position_groups\":%zu,\"deleted_id\":%llu}\n",c.count,c.groups,(unsigned long long)deleted);
}
static void build_a(MDB_env*e,const char*root){
 uint64_t t0=now_ns();MDB_txn*t;A a={0};TRY(mdb_txn_begin(e,NULL,0,&t));open_a(t,&a,MDB_CREATE);
 const char*names[]={"headers","moves","annotations","all","entities","metadata","aggregates"};MDB_dbi dbs[]={a.headers,a.moves,a.ann,a.all,a.entities,a.metadata,a.aggregates};
 for(int i=0;i<(representative_schema?7:4);i++){FILE*f=input(root,names[i]);Row r;while(next(f,&r)){put(t,dbs[i],r.k,r.v,MDB_APPEND);release(&r);}fclose(f);}
 RareBlock b={0};groups(t,&a,root,init_cb,&b);if(b.n){rb_write(t,&a,b.item,b.n);rb_clear(&b);}
 uint64_t pre=now_ns();TRY(mdb_txn_commit(t));printf("{\"adaptive_build_ns\":%llu,\"commit_ns\":%llu}\n",(unsigned long long)(now_ns()-t0),(unsigned long long)(now_ns()-pre));
}
static uint64_t first_id(const char*root){FILE*f=input(root,"headers");Row r;REQUIRE(next(f,&r));uint64_t id=be64(r.k.mv_data);release(&r);fclose(f);return id;}
static void edit_a(MDB_env*e,const char*root,int add,int commit){
 uint64_t start=now_ns();MDB_txn*t;A a={0};TRY(mdb_txn_begin(e,NULL,0,&t));open_a(t,&a,0);
 const char*names[]={"headers","moves","annotations"};MDB_dbi dbs[]={a.headers,a.moves,a.ann};
 for(int i=0;i<3;i++){FILE*f=input(root,names[i]);Row r;REQUIRE(next(f,&r));if(add)put(t,dbs[i],r.k,r.v,MDB_NOOVERWRITE);else TRY(mdb_del(t,dbs[i],&r.k,NULL));release(&r);fclose(f);}
 FILE*f=input(root,"delete-hits");Row r;size_t n=0;
 while(next(f,&r)){REQUIRE(r.k.mv_size==40&&r.v.mv_size==16);update(t,&a,r.k.mv_data,r.v.mv_data,add);n++;release(&r);}fclose(f);
 f=input(root,"delete-all");while(next(f,&r)){if(add)put(t,a.all,r.k,r.v,MDB_NOOVERWRITE);else TRY(mdb_del(t,a.all,&r.k,NULL));release(&r);}fclose(f);
 if(representative_schema){
  f=input(root,"delete-metadata");while(next(f,&r)){if(add)put(t,a.metadata,r.k,r.v,MDB_NOOVERWRITE);else TRY(mdb_del(t,a.metadata,&r.k,NULL));release(&r);}fclose(f);
  f=input(root,add?"aggregates":"delete-aggregates");while(next(f,&r)){put(t,a.aggregates,r.k,r.v,0);release(&r);}fclose(f);
 }
 uint64_t pre=now_ns();if(commit==2){puts("READY");fflush(stdout);REQUIRE(getchar()!=EOF);mdb_txn_abort(t);}
 else if(commit){TRY(mdb_txn_commit(t));if(commit==3){puts("READY");fflush(stdout);REQUIRE(getchar()!=EOF);}}
 else mdb_txn_abort(t);
 uint64_t end=now_ns();printf("{\"edit_ns\":%llu,\"commit_ns\":%llu,\"add\":%d,\"commit\":%d,\"postings\":%zu}\n",(unsigned long long)(end-start),(unsigned long long)(end-pre),add,commit,n);
}
static void query_a(MDB_txn*t,A*a,const char*root){
 FILE*f=input(root,"probes");Row r;
 while(next(f,&r)){
  REQUIRE(r.k.mv_size==40&&r.v.mv_size%16==0);
  printf("{\"probe_occurrences\":%zu,\"verified_samples_ns\":[",r.v.mv_size/16);
  for(int i=0;i<30;i++){
   Hits h={0};uint64_t start=now_ns();lookup(t,a,r.k.mv_data,&h);uint64_t ns=now_ns()-start;
   REQUIRE(h.n*16==r.v.mv_size&&!memcmp(h.a,r.v.mv_data,r.v.mv_size));clear(&h);
   printf("%s%llu",i?",":"",(unsigned long long)ns);
  }puts("]}");release(&r);
 }fclose(f);
}
static void transitions(MDB_env*e){
 MDB_txn*t;A a={0};TRY(mdb_txn_begin(e,NULL,0,&t));open_a(t,&a,0);
 unsigned char pos[40],hit[16]={0};memset(pos,255,40);MDB_val v;
 REQUIRE(!get(t,a.hot,val(pos,40),&v)&&!get(t,a.rare,val(pos,40),&v));
 for(uint64_t id=1;id<=64;id++){bewrite(hit,id,8);update(t,&a,pos,hit,1);}
 REQUIRE(get(t,a.hot,val(pos,40),&v));Hits h={0};lookup(t,&a,pos,&h);REQUIRE(h.n==64);clear(&h);
 for(uint64_t id=1;id<=40;id++){bewrite(hit,id,8);update(t,&a,pos,hit,0);}
 lookup(t,&a,pos,&h);REQUIRE(h.n==24&&be64(h.a)==41);clear(&h);
 if(packed_rare==2){
  unsigned char k[40];memset(k,254,40);memset(hit,0,16);bewrite(hit,77,8);
  for(unsigned j=0;j<160;j++){bewrite(k+38,j,2);update(t,&a,k,hit,1);}
  for(unsigned j=0;j<160;j++){bewrite(k+38,j,2);lookup(t,&a,k,&h);REQUIRE(h.n==1&&be64(h.a)==77);clear(&h);}
  for(unsigned j=0;j<160;j+=2){bewrite(k+38,j,2);update(t,&a,k,hit,0);}
  for(unsigned j=0;j<160;j++){bewrite(k+38,j,2);lookup(t,&a,k,&h);REQUIRE(h.n==(j%2));clear(&h);}
 }
 mdb_txn_abort(t);puts("{\"promotion_and_delta_merge_rollback\":true}");
}
static void stats_a(MDB_txn*t,A*a){if(representative_schema){stats(t,a->entities,"entities");stats(t,a->metadata,"metadata");stats(t,a->aggregates,"aggregates");}stats(t,a->headers,"headers");stats(t,a->moves,"moves");stats(t,a->ann,"annotations");stats(t,a->all,"all");stats(t,a->rare,"ad-rare");stats(t,a->hot,"ad-hot");stats(t,a->base,"ad-base");stats(t,a->delta,"ad-delta");}
int main(int argc,char**argv){
 REQUIRE(argc>=4);setvbuf(stdout,NULL,_IONBF,0);
 const char*rep=getenv("PLYBYTE_REPRESENTATIVE");representative_schema=rep&&!strcmp(rep,"1");
 const char*conf=getenv("PLYBYTE_ADAPTIVE_CONFIG");
 if(conf){
  if(!strcmp(conf,"packed8-256")){packed_rare=1;rare_max=8;seg_shift=8;}
  else if(!strcmp(conf,"packed32-1024")){packed_rare=1;rare_max=32;seg_shift=10;}
  else if(!strcmp(conf,"block8-1024")){packed_rare=2;rare_max=8;seg_shift=10;}
  else if(!strcmp(conf,"dup8-256")){}
  else REQUIRE(0);
 }
 printf("{\"packed_rare\":%u,\"rare_max\":%u,\"segment_shift\":%u,\"delta_max\":%u}\n",packed_rare,rare_max,seg_shift,DELTA_MAX);
 const char*mode=argv[1],*path=argv[2],*root=argv[3];
 int create=!strcmp(mode,"build");int ro=!strcmp(mode,"verify")||!strcmp(mode,"verify-deleted")||!strcmp(mode,"compact")||!strcmp(mode,"backup");
 MDB_env*e=open_env(path,ro,create,argc>4?atoi(argv[4]):0);
 if(create){build_a(e,root);}
 else if(!strcmp(mode,"edit")){
  uint64_t id=first_id(root);MDB_txn*t;A a={0};transitions(e);
  edit_a(e,root,0,0);TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));open_a(t,&a,0);verify_a(t,&a,root,0);mdb_txn_abort(t);
  edit_a(e,root,0,1);TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));open_a(t,&a,0);verify_a(t,&a,root,id);mdb_txn_abort(t);
  edit_a(e,root,1,1);TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));open_a(t,&a,0);verify_a(t,&a,root,0);mdb_txn_abort(t);
  for(int i=0;i<30;i++){edit_a(e,root,0,1);edit_a(e,root,1,1);}
 }else if(!strcmp(mode,"delete")){edit_a(e,root,0,1);}
 else if(!strcmp(mode,"hold-before")){edit_a(e,root,0,2);}
 else if(!strcmp(mode,"hold-after")){edit_a(e,root,0,3);}
 else if(!strcmp(mode,"verify-deleted")){
  MDB_txn*t;A a={0};TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));open_a(t,&a,0);verify_a(t,&a,root,first_id(root));mdb_txn_abort(t);
 }
 else if(!strcmp(mode,"verify")){
  MDB_txn*t;A a={0};TRY(mdb_txn_begin(e,NULL,MDB_RDONLY,&t));open_a(t,&a,0);verify_a(t,&a,root,0);query_a(t,&a,root);stats_a(t,&a);mdb_txn_abort(t);
 }else if(!strcmp(mode,"compact")||!strcmp(mode,"backup")){REQUIRE(argc==6);TRY(mdb_env_copy2(e,argv[5],!strcmp(mode,"compact")?MDB_CP_COMPACT:0));}
 else REQUIRE(0);
 mdb_env_close(e);return 0;
}
