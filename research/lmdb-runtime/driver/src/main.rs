//! Bounded research driver, intentionally not part of the production workspace.
//! Scope: one environment, one owner thread, checksum-free normal mappings.
use heed::{byteorder::BigEndian, types::{Bytes, U64}, EnvFlags, EnvOpenOptions};
use raw as ffi;
use std::{ffi::CString, hint::black_box, marker::PhantomData, path::Path, ptr::{self, NonNull}, rc::Rc, slice, time::Instant};
type Result<T> = std::result::Result<T,i32>;
const MAP:usize=1024*1024*1024;
const DB:&[u8]=b"records\0";
fn check(rc:i32)->Result<()> { if rc==0 {Ok(())} else {Err(rc)} }
fn val(bytes:&[u8])->ffi::MDB_val {ffi::MDB_val{mv_data:bytes.as_ptr().cast_mut().cast(),mv_size:bytes.len()}}
fn empty()->ffi::MDB_val {ffi::MDB_val{mv_data:ptr::null_mut(),mv_size:0}}
unsafe fn bytes<'a>(v:ffi::MDB_val)->&'a[u8] {
    if v.mv_size==0 { &[] } else { unsafe{slice::from_raw_parts(v.mv_data.cast(),v.mv_size)} }
}
struct Env{p:NonNull<ffi::MDB_env>, _thread:PhantomData<Rc<()>>}
impl Env {
    // Safety: caller owns the database file, no duplicate environment in this
    // process, no incompatible concurrent external modifications, no checksums.
    unsafe fn open(path:&Path)->Result<Self>{
        let name=CString::new(path.to_str().ok_or(22)?).map_err(|_|22)?;
        let mut p=ptr::null_mut();check(unsafe{ffi::mdb_env_create(&mut p)})?;
        let e=Self{p:NonNull::new(p).ok_or(22)?,_thread:PhantomData};
        check(unsafe{ffi::mdb_env_set_mapsize(p,MAP)})?;
        check(unsafe{ffi::mdb_env_set_maxdbs(p,4)})?;
        check(unsafe{ffi::mdb_env_open(p,name.as_ptr(),ffi::MDB_NOSUBDIR,0o600)})?;
        Ok(e)
    }
    fn txn(&mut self,read:bool)->Result<Txn<'_>>{
        let mut p=ptr::null_mut();
        check(unsafe{ffi::mdb_txn_begin(self.p.as_ptr(),ptr::null_mut(),if read {ffi::MDB_RDONLY}else{0},&mut p)})?;
        Ok(Txn{p:Some(NonNull::new(p).ok_or(22)?),_env:PhantomData})
    }
    fn read(&mut self)->Result<Read<'_>>{
        let t=self.txn(true)?;let d=t.db(false)?;Ok(Read{t,d})
    }
    fn write(&mut self)->Result<Write<'_>>{
        let t=self.txn(false)?;let d=t.db(true)?;Ok(Write{t,d})
    }
}
impl Drop for Env{fn drop(&mut self){unsafe{ffi::mdb_env_close(self.p.as_ptr())}}}
struct Txn<'e>{p:Option<NonNull<ffi::MDB_txn>>,_env:PhantomData<&'e mut Env>}
impl Txn<'_>{
    fn p(&self)->*mut ffi::MDB_txn{self.p.unwrap().as_ptr()}
    fn db(&self,create:bool)->Result<ffi::MDB_dbi>{
        let mut d=0;
        check(unsafe{ffi::mdb_dbi_open(self.p(),DB.as_ptr().cast(),if create{ffi::MDB_CREATE}else{0},&mut d)})?;
        Ok(d)
    }
    fn commit(mut self)->Result<()>{check(unsafe{ffi::mdb_txn_commit(self.p.take().unwrap().as_ptr())})}
}
impl Drop for Txn<'_>{fn drop(&mut self){if let Some(p)=self.p.take(){unsafe{ffi::mdb_txn_abort(p.as_ptr())}}}}
struct Read<'e>{t:Txn<'e>,d:ffi::MDB_dbi}
impl Read<'_>{
    fn get(&self,key:u64)->Result<Option<&[u8]>>{
        let key=key.to_be_bytes();let mut k=val(&key);let mut v=empty();
        match unsafe{ffi::mdb_get(self.t.p(),self.d,&mut k,&mut v)}{
            0=>Ok(Some(unsafe{bytes(v)})),ffi::MDB_NOTFOUND=>Ok(None),rc=>Err(rc)
        }
    }
    fn cursor(&self)->Result<Cursor<'_>>{
        let mut p=ptr::null_mut();
        check(unsafe{ffi::mdb_cursor_open(self.t.p(),self.d,&mut p)})?;
        Ok(Cursor{p:NonNull::new(p).ok_or(22)?,started:false,_txn:PhantomData})
    }
}
struct Cursor<'r>{p:NonNull<ffi::MDB_cursor>,started:bool,_txn:PhantomData<&'r ()>}
impl Cursor<'_>{
    fn next(&mut self)->Result<Option<(&[u8],&[u8])>>{
        let(mut k,mut v)=(empty(),empty());
        let op=if self.started{ffi::MDB_NEXT}else{ffi::MDB_FIRST};
        self.started=true;
        match unsafe{ffi::mdb_cursor_get(self.p.as_ptr(),&mut k,&mut v,op)}{
            0=>Ok(Some(unsafe{(bytes(k),bytes(v))})),ffi::MDB_NOTFOUND=>Ok(None),rc=>Err(rc)
        }
    }
}
impl Drop for Cursor<'_>{fn drop(&mut self){unsafe{ffi::mdb_cursor_close(self.p.as_ptr())}}}
struct Write<'e>{t:Txn<'e>,d:ffi::MDB_dbi}
impl Write<'_>{
    fn put(&mut self,key:u64,value:&[u8],append:bool)->Result<()>{
        let key=key.to_be_bytes();let mut k=val(&key);let mut v=val(value);
        check(unsafe{ffi::mdb_put(self.t.p(),self.d,&mut k,&mut v,if append{ffi::MDB_APPEND}else{0})})
    }
    fn commit(self)->Result<()>{self.t.commit()}
}
fn payload(k:u64)->[u8;96]{let mut v=[0;96];v[..8].copy_from_slice(&k.to_le_bytes());v}
fn read_id(v:&[u8])->u64{assert_eq!(v.len(),96);u64::from_le_bytes(v[..8].try_into().unwrap())}
fn raw_run(path:&Path,keys:&[u64],n:u64)->(u128,u128){
    let mut env=unsafe{Env::open(path)}.unwrap();
    let r=env.read().unwrap();assert!(r.get(n).unwrap().is_none());
    let t=Instant::now();let mut s=0;
    for &k in keys{s+=read_id(black_box(r.get(black_box(k)).unwrap().unwrap()));}
    let get=t.elapsed().as_nanos();assert_eq!(s,keys.iter().sum());
    let mut c=r.cursor().unwrap();let t=Instant::now();let mut i=0u64;
    while let Some((k,v))=c.next().unwrap(){assert_eq!(k,i.to_be_bytes());assert_eq!(read_id(black_box(v)),i);i+=1;}
    let scan=t.elapsed().as_nanos();assert_eq!(i,n);(get,scan)
}
fn heed_run(path:&Path,keys:&[u64],n:u64,typed:bool)->(u128,u128){
    let env=unsafe{EnvOpenOptions::new().map_size(MAP).max_dbs(4).flags(EnvFlags::NO_SUB_DIR).open(path)}.unwrap();
    let r=env.read_txn().unwrap();
    let (get,scan)=if typed{
        let db=env.open_database::<U64<BigEndian>,Bytes>(&r,Some("records")).unwrap().unwrap();
        assert!(db.get(&r,&n).unwrap().is_none());
        let t=Instant::now();let mut s=0;
        for k in keys{s+=read_id(black_box(db.get(&r,black_box(k)).unwrap().unwrap()));}
        let get=t.elapsed().as_nanos();assert_eq!(s,keys.iter().sum());
        let t=Instant::now();let mut i=0u64;
        for item in db.iter(&r).unwrap(){let(k,v)=item.unwrap();assert_eq!(k,i);assert_eq!(read_id(black_box(v)),i);i+=1;}
        let scan=t.elapsed().as_nanos();assert_eq!(i,n);(get,scan)
    }else{
        let db=env.open_database::<Bytes,Bytes>(&r,Some("records")).unwrap().unwrap();
        assert!(db.get(&r,&n.to_be_bytes()).unwrap().is_none());
        let t=Instant::now();let mut s=0;
        for k in keys{s+=read_id(black_box(db.get(&r,black_box(&k.to_be_bytes())).unwrap().unwrap()));}
        let get=t.elapsed().as_nanos();assert_eq!(s,keys.iter().sum());
        let t=Instant::now();let mut i=0u64;
        for item in db.iter(&r).unwrap(){let(k,v)=item.unwrap();assert_eq!(k,i.to_be_bytes());assert_eq!(read_id(black_box(v)),i);i+=1;}
        let scan=t.elapsed().as_nanos();assert_eq!(i,n);(get,scan)
    };
    drop(r);env.prepare_for_closing().wait();(get,scan)
}
fn main(){
    let args:Vec<_>=std::env::args_os().collect();
    assert_eq!(args.len(),3,"usage: probe NEW-db count");
    let path=Path::new(&args[1]);assert!(!path.exists());
    let n:u64=args[2].to_str().unwrap().parse().unwrap();assert!((1..=1_000_000).contains(&n));
    {
        let mut env=unsafe{Env::open(path)}.unwrap();
        let mut w=env.write().unwrap();for k in 0..n{w.put(k,&payload(k),true).unwrap();}w.commit().unwrap();
        {let mut w=env.write().unwrap();w.put(n,&payload(n),true).unwrap();} // rollback
        assert!(env.read().unwrap().get(n).unwrap().is_none());
    }
    let mut x=0x7c2629fu64;let keys:Vec<_>=(0..100_000).map(|_|{x^=x<<13;x^=x>>7;x^=x<<17;x%n}).collect();
    for pair in 0..9{
        for arm in 0..3{
            let arm=(arm+pair)%3;
            let (label,(get,scan))=match arm{0=>("heed-typed",heed_run(path,&keys,n,true)),1=>("heed-bytes",heed_run(path,&keys,n,false)),_=>("specialized",raw_run(path,&keys,n))};
            println!("{{\"pair\":{},\"arm\":\"{}\",\"records\":{},\"lookups\":{},\"get_ns\":{},\"scan_ns\":{}}}",pair,label,n,keys.len(),get,scan);
        }
    }
}
