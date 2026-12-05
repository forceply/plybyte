//! Bounded research driver, intentionally not part of the production workspace.
//! Scope: one environment, one owner thread, checksum-free normal mappings.
use raw as ffi;
use std::{
    ffi::{CStr, CString},
    marker::PhantomData,
    path::Path,
    ptr::{self, NonNull},
    rc::Rc,
    slice,
};
pub type Result<T> = std::result::Result<T, i32>;
const MAP: usize = 1024 * 1024 * 1024;
const DB: &[u8] = b"records\0";
fn check(rc: i32) -> Result<()> {
    if rc == 0 {
        Ok(())
    } else {
        Err(rc)
    }
}
fn val(bytes: &[u8]) -> ffi::MDB_val {
    ffi::MDB_val {
        mv_data: bytes.as_ptr().cast_mut().cast(),
        mv_size: bytes.len(),
    }
}
fn empty() -> ffi::MDB_val {
    ffi::MDB_val {
        mv_data: ptr::null_mut(),
        mv_size: 0,
    }
}
unsafe fn bytes<'a>(v: ffi::MDB_val) -> &'a [u8] {
    if v.mv_size == 0 {
        &[]
    } else {
        unsafe { slice::from_raw_parts(v.mv_data.cast(), v.mv_size) }
    }
}
pub struct Env {
    p: NonNull<ffi::MDB_env>,
    _thread: PhantomData<Rc<()>>,
}
impl Env {
    /// # Safety
    /// Caller owns this disposable file; no duplicate environment in this
    /// process, no incompatible concurrent external modifications, no checksums.
    pub unsafe fn open(path: &Path) -> Result<Self> {
        unsafe { Self::open_inner(path, false, MAP) }
    }
    /// # Safety
    /// Same exclusivity and checksum-free requirements as open. The native
    /// file must be a qualified normal-mapped official 1.0.3 environment.
    pub unsafe fn open_readonly(path: &Path, map_bytes: usize) -> Result<Self> {
        unsafe { Self::open_inner(path, true, map_bytes) }
    }
    unsafe fn open_inner(path: &Path, readonly: bool, map_bytes: usize) -> Result<Self> {
        let name = CString::new(path.to_str().ok_or(22)?).map_err(|_| 22)?;
        let mut p = ptr::null_mut();
        check(unsafe { ffi::mdb_env_create(&mut p) })?;
        let e = Self {
            p: NonNull::new(p).ok_or(22)?,
            _thread: PhantomData,
        };
        check(unsafe { ffi::mdb_env_set_mapsize(p, map_bytes) })?;
        check(unsafe { ffi::mdb_env_set_maxdbs(p, 16) })?;
        check(unsafe {
            ffi::mdb_env_open(
                p,
                name.as_ptr(),
                ffi::MDB_NOSUBDIR | if readonly { ffi::MDB_RDONLY } else { 0 },
                0o600,
            )
        })?;
        Ok(e)
    }
    fn txn(&mut self, read: bool) -> Result<Txn<'_>> {
        let mut p = ptr::null_mut();
        check(unsafe {
            ffi::mdb_txn_begin(
                self.p.as_ptr(),
                ptr::null_mut(),
                if read { ffi::MDB_RDONLY } else { 0 },
                &mut p,
            )
        })?;
        Ok(Txn {
            p: Some(NonNull::new(p).ok_or(22)?),
            _env: PhantomData,
        })
    }
    pub fn read(&mut self) -> Result<Read<'_>> {
        self.read_named(CStr::from_bytes_with_nul(DB).unwrap())
    }
    pub fn read_named(&mut self, name: &CStr) -> Result<Read<'_>> {
        let t = self.txn(true)?;
        let d = t.db(name, false)?;
        Ok(Read { t, d })
    }
    pub fn write(&mut self) -> Result<Write<'_>> {
        let t = self.txn(false)?;
        let d = t.db(CStr::from_bytes_with_nul(DB).unwrap(), true)?;
        Ok(Write { t, d })
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        unsafe { ffi::mdb_env_close(self.p.as_ptr()) }
    }
}
struct Txn<'e> {
    p: Option<NonNull<ffi::MDB_txn>>,
    _env: PhantomData<&'e mut Env>,
}
impl Txn<'_> {
    fn p(&self) -> *mut ffi::MDB_txn {
        self.p.unwrap().as_ptr()
    }
    fn db(&self, name: &CStr, create: bool) -> Result<ffi::MDB_dbi> {
        let mut d = 0;
        check(unsafe {
            ffi::mdb_dbi_open(
                self.p(),
                name.as_ptr(),
                if create { ffi::MDB_CREATE } else { 0 },
                &mut d,
            )
        })?;
        Ok(d)
    }
    fn commit(mut self) -> Result<()> {
        check(unsafe { ffi::mdb_txn_commit(self.p.take().unwrap().as_ptr()) })
    }
}
impl Drop for Txn<'_> {
    fn drop(&mut self) {
        if let Some(p) = self.p.take() {
            unsafe { ffi::mdb_txn_abort(p.as_ptr()) }
        }
    }
}
pub struct Read<'e> {
    t: Txn<'e>,
    d: ffi::MDB_dbi,
}
impl Read<'_> {
    pub fn get(&self, key: u64) -> Result<Option<&[u8]>> {
        self.get_key(&key.to_be_bytes())
    }
    pub fn get_key(&self, key: &[u8]) -> Result<Option<&[u8]>> {
        let mut k = val(key);
        let mut v = empty();
        match unsafe { ffi::mdb_get(self.t.p(), self.d, &mut k, &mut v) } {
            0 => Ok(Some(unsafe { bytes(v) })),
            ffi::MDB_NOTFOUND => Ok(None),
            rc => Err(rc),
        }
    }
    pub fn cursor(&self) -> Result<Cursor<'_>> {
        let mut p = ptr::null_mut();
        check(unsafe { ffi::mdb_cursor_open(self.t.p(), self.d, &mut p) })?;
        Ok(Cursor {
            p: NonNull::new(p).ok_or(22)?,
            started: false,
            _txn: PhantomData,
        })
    }
}
pub struct Cursor<'r> {
    p: NonNull<ffi::MDB_cursor>,
    started: bool,
    _txn: PhantomData<&'r ()>,
}
impl Cursor<'_> {
    pub fn next(&mut self) -> Result<Option<(&[u8], &[u8])>> {
        let (mut k, mut v) = (empty(), empty());
        let op = if self.started {
            ffi::MDB_NEXT
        } else {
            ffi::MDB_FIRST
        };
        self.started = true;
        match unsafe { ffi::mdb_cursor_get(self.p.as_ptr(), &mut k, &mut v, op) } {
            0 => Ok(Some(unsafe { (bytes(k), bytes(v)) })),
            ffi::MDB_NOTFOUND => Ok(None),
            rc => Err(rc),
        }
    }
}
impl Drop for Cursor<'_> {
    fn drop(&mut self) {
        unsafe { ffi::mdb_cursor_close(self.p.as_ptr()) }
    }
}
pub struct Write<'e> {
    t: Txn<'e>,
    d: ffi::MDB_dbi,
}
impl Write<'_> {
    pub fn put(&mut self, key: u64, value: &[u8], append: bool) -> Result<()> {
        let key = key.to_be_bytes();
        let mut k = val(&key);
        let mut v = val(value);
        check(unsafe {
            ffi::mdb_put(
                self.t.p(),
                self.d,
                &mut k,
                &mut v,
                if append { ffi::MDB_APPEND } else { 0 },
            )
        })
    }
    pub fn put_reserved(&mut self, key: u64, value: &[u8], append: bool) -> Result<()> {
        let key = key.to_be_bytes();
        let mut k = val(&key);
        let mut v = ffi::MDB_val {
            mv_size: value.len(),
            mv_data: ptr::null_mut(),
        };
        check(unsafe {
            ffi::mdb_put(
                self.t.p(),
                self.d,
                &mut k,
                &mut v,
                ffi::MDB_RESERVE | if append { ffi::MDB_APPEND } else { 0 },
            )
        })?;
        // Do not expose uninitialized native memory or a fallible callback.
        // The entire reserved value is initialized before returning.
        if !value.is_empty() {
            unsafe { ptr::copy_nonoverlapping(value.as_ptr(), v.mv_data.cast(), value.len()) }
        }
        Ok(())
    }
    pub fn delete(&mut self, key: u64) -> Result<bool> {
        let key = key.to_be_bytes();
        let mut k = val(&key);
        match unsafe { ffi::mdb_del(self.t.p(), self.d, &mut k, ptr::null_mut()) } {
            0 => Ok(true),
            ffi::MDB_NOTFOUND => Ok(false),
            rc => Err(rc),
        }
    }
    pub fn commit(self) -> Result<()> {
        self.t.commit()
    }
}
