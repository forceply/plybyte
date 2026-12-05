//! Bounded research driver, intentionally not part of the production workspace.
//! Scope: checksum-free normal mappings. Exclusive writer environment and
//! separately bounded shared read-only environment. Transactions never migrate.

use raw as ffi;
use std::{
    cell::Cell,
    ffi::{CStr, CString},
    marker::PhantomData,
    mem::ManuallyDrop,
    path::Path,
    ptr::{self, NonNull},
    rc::Rc,
    slice,
    sync::atomic::{AtomicUsize, Ordering},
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
    active: Cell<bool>,
    failed_resize: Option<i32>,
}
impl Env {
    /// # Safety
    /// Caller owns this disposable file; no duplicate environment in this
    /// process (including aliases/hardlinks), no truncation or replacement,
    /// external resize, or incompatible concurrent external modifications.
    /// Only checksum-free normal-mapped official 1.0.3 files.
    pub unsafe fn open(path: &Path) -> Result<Self> {
        unsafe { Self::open_inner(path, false, MAP, false) }
    }
    /// # Safety
    /// Same obligations as open; the caller owns the disposable database
    /// and all processes must obey the native mapping contract.
    pub unsafe fn open_with_map(path: &Path, map_bytes: usize) -> Result<Self> {
        if map_bytes < 1024 * 1024 || map_bytes % 4096 != 0 {
            return Err(22);
        }
        unsafe { Self::open_inner(path, false, map_bytes, false) }
    }
    /// Grow a uniquely owned writable environment with no active native
    /// transaction. Never shrink and never resize a shared read-only owner.
    pub fn grow_map(&mut self, map_bytes: usize) -> Result<()> {
        if let Some(rc) = self.failed_resize {
            return Err(rc);
        }
        if self.active.get() {
            return Err(ffi::MDB_BAD_TXN);
        }
        if map_bytes % 4096 != 0 {
            return Err(22);
        }
        let mut info = std::mem::MaybeUninit::<ffi::MDB_envinfo>::uninit();
        check(unsafe { ffi::mdb_env_info(self.p.as_ptr(), info.as_mut_ptr()) })?;
        let info = unsafe { info.assume_init() };
        if map_bytes < info.me_mapsize as usize {
            return Err(22);
        }
        let mut flags = 0;
        check(unsafe { ffi::mdb_env_get_flags(self.p.as_ptr(), &mut flags) })?;
        if flags & ffi::MDB_RDONLY != 0 {
            return Err(ffi::MDB_IS_READONLY);
        }
        let result = check(unsafe { ffi::mdb_env_set_mapsize(self.p.as_ptr(), map_bytes) });
        // Native 1.0.3 may unmap the old view before a replacement fails.
        // Never perform another transaction or inspect its stale metadata.
        if let Err(rc) = result {
            self.failed_resize = Some(rc);
        }
        result
    }
    /// # Safety
    /// Same exclusivity and checksum-free requirements as open. The native
    /// file must be a qualified normal-mapped official 1.0.3 environment.
    pub unsafe fn open_readonly(path: &Path, map_bytes: usize) -> Result<Self> {
        unsafe { Self::open_inner(path, true, map_bytes, false) }
    }
    unsafe fn open_inner(
        path: &Path,
        readonly: bool,
        map_bytes: usize,
        notls: bool,
    ) -> Result<Self> {
        let name = CString::new(path.to_str().ok_or(22)?).map_err(|_| 22)?;
        let mut p = ptr::null_mut();
        check(unsafe { ffi::mdb_env_create(&mut p) })?;
        let e = Self {
            p: NonNull::new(p).ok_or(22)?,
            _thread: PhantomData,
            active: Cell::new(false),
            failed_resize: None,
        };
        check(unsafe { ffi::mdb_env_set_mapsize(p, map_bytes) })?;
        check(unsafe { ffi::mdb_env_set_maxdbs(p, 16) })?;
        check(unsafe { ffi::mdb_env_set_maxreaders(p, 32) })?;
        check(unsafe {
            ffi::mdb_env_open(
                p,
                name.as_ptr(),
                ffi::MDB_NOSUBDIR
                    | if readonly { ffi::MDB_RDONLY } else { 0 }
                    | if notls { ffi::MDB_NOTLS } else { 0 },
                0o600,
            )
        })?;
        Ok(e)
    }
    fn txn(&mut self, read: bool) -> Result<Txn<'_>> {
        if let Some(rc) = self.failed_resize {
            return Err(rc);
        }
        // A safe caller can mem::forget a transaction. Do not reopen or
        // close its environment until the native transaction has been ended.
        if self.active.replace(true) {
            return Err(ffi::MDB_BAD_TXN);
        }
        let permit = ExclusivePermit(&self.active);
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
            _exclusive: Some(permit),
        })
    }
    pub fn read(&mut self) -> Result<Read<'_>> {
        self.read_named(CStr::from_bytes_with_nul(DB).unwrap())
    }
    pub fn read_named(&mut self, name: &CStr) -> Result<Read<'_>> {
        let t = self.txn(true)?;
        let d = t.db(name, false)?;
        Ok(Read {
            t,
            d,
            _permit: None,
        })
    }
    pub fn write(&mut self) -> Result<Write<'_>> {
        let t = self.txn(false)?;
        let d = t.db(CStr::from_bytes_with_nul(DB).unwrap(), true)?;
        Ok(Write { t, d, failed: None })
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        // For normal POSIX mappings mdb_env_map clears me_map on mmap failure.
        // Windows 1.0.3 can retain the stale view address after failed map;
        // conservatively quarantine/leak it instead of unmapping that address.
        if !self.active.get() && (self.failed_resize.is_none() || cfg!(unix)) {
            unsafe { ffi::mdb_env_close(self.p.as_ptr()) }
        }
        // Forgotten transaction or uncertain Windows remap failure: intentionally leak native environment.
        // Reopening its path in this process remains prohibited by the
        // unsafe constructor's unique-environment obligation.
    }
}
struct ExclusivePermit<'e>(&'e Cell<bool>);
impl Drop for ExclusivePermit<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
struct Txn<'e> {
    p: Option<NonNull<ffi::MDB_txn>>,
    _env: PhantomData<&'e mut Env>,
    _exclusive: Option<ExclusivePermit<'e>>,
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
        // This research driver assumes conventional byte-key/value tables.
        // INTEGERKEY, INTEGERDUP and DUPSORT have different native contracts.
        let mut flags = 0;
        check(unsafe { ffi::mdb_dbi_flags(self.p(), d, &mut flags) })?;
        if flags != 0 {
            return Err(ffi::MDB_INCOMPATIBLE);
        }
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
/// A transaction-bound read snapshot. The borrowed value cannot outlive it.
///
/// ```compile_fail
/// use plybyte_lmdb_driver_experiment::Env;
/// fn escape(env: &mut Env) -> &[u8] {
///     let r = env.read().unwrap();
///     r.get(1).unwrap().unwrap()
/// }
/// ```
///
/// ```compile_fail
/// use plybyte_lmdb_driver_experiment::Env;
/// fn simultaneous(env: &mut Env) {
///     let r = env.read().unwrap();
///     let _writer = env.write().unwrap();
///     let _ = r.get(1);
/// }
/// ```
pub struct Read<'e> {
    t: Txn<'e>,
    d: ffi::MDB_dbi,
    // Dropped after the native transaction, so admission is not released early.
    _permit: Option<Permit<'e>>,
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
/// Cursor slices cannot be retained across a mutable cursor advance.
///
/// ```compile_fail
/// use plybyte_lmdb_driver_experiment::Env;
/// fn invalid(env: &mut Env) {
///     let r = env.read().unwrap();
///     let mut c = r.cursor().unwrap();
///     let (_, v) = c.next().unwrap().unwrap();
///     let _ = c.next();
///     println!("{:?}", v);
/// }
/// ```
pub struct Cursor<'r> {
    p: NonNull<ffi::MDB_cursor>,
    started: bool,
    _txn: PhantomData<&'r ()>,
}
impl Cursor<'_> {
    /// Exact lookup using the existing cursor stack. The value borrows
    /// the cursor, not the caller's key. After a miss, next restarts.
    pub fn seek_exact(&mut self, key: &[u8]) -> Result<Option<&[u8]>> {
        let mut k = val(key);
        let mut v = empty();
        let rc = unsafe { ffi::mdb_cursor_get(self.p.as_ptr(), &mut k, &mut v, ffi::MDB_SET) };
        self.started = rc == 0;
        match rc {
            0 => Ok(Some(unsafe { bytes(v) })),
            ffi::MDB_NOTFOUND => Ok(None),
            rc => Err(rc),
        }
    }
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
    failed: Option<i32>,
}
impl Write<'_> {
    fn ready(&self) -> Result<()> {
        self.failed.map_or(Ok(()), Err)
    }
    fn outcome<T>(&mut self, result: Result<T>) -> Result<T> {
        if let Err(rc) = result {
            self.failed = Some(rc);
            return Err(rc);
        }
        result
    }
    pub fn put(&mut self, key: u64, value: &[u8], append: bool) -> Result<()> {
        self.ready()?;
        let key = key.to_be_bytes();
        let mut k = val(&key);
        let mut v = val(value);
        let result = check(unsafe {
            ffi::mdb_put(
                self.t.p(),
                self.d,
                &mut k,
                &mut v,
                if append { ffi::MDB_APPEND } else { 0 },
            )
        });
        self.outcome(result)
    }
    pub fn put_reserved(&mut self, key: u64, value: &[u8], append: bool) -> Result<()> {
        self.ready()?;
        let key = key.to_be_bytes();
        let mut k = val(&key);
        let mut v = ffi::MDB_val {
            mv_size: value.len(),
            mv_data: ptr::null_mut(),
        };
        let result = check(unsafe {
            ffi::mdb_put(
                self.t.p(),
                self.d,
                &mut k,
                &mut v,
                ffi::MDB_RESERVE | if append { ffi::MDB_APPEND } else { 0 },
            )
        });
        self.outcome(result)?;
        // Do not expose uninitialized native memory or a fallible callback.
        // The entire reserved value is initialized before returning.
        if !value.is_empty() {
            unsafe { ptr::copy_nonoverlapping(value.as_ptr(), v.mv_data.cast(), value.len()) }
        }
        Ok(())
    }
    pub fn delete(&mut self, key: u64) -> Result<bool> {
        self.ready()?;
        let key = key.to_be_bytes();
        let mut k = val(&key);
        let result = match unsafe { ffi::mdb_del(self.t.p(), self.d, &mut k, ptr::null_mut()) } {
            0 => Ok(true),
            ffi::MDB_NOTFOUND => Ok(false),
            rc => Err(rc),
        };
        self.outcome(result)
    }
    pub fn commit(self) -> Result<()> {
        // A native mutation failure poisons the entire batch. Returning
        // here drops Txn and aborts without publishing a partial write.
        self.ready()?;
        self.t.commit()
    }
}

/// Read-only sharing is deliberately separate from the exclusive writable
/// wrapper. One DBI is initialized before the environment is shared, avoiding
/// concurrent mdb_dbi_open calls. Read transactions remain !Send and !Sync.
///
/// ```compile_fail
/// use plybyte_lmdb_driver_experiment::SharedReadEnv;
/// fn send_snapshot(env: &SharedReadEnv) {
///     let r = env.read().unwrap();
///     std::thread::scope(|s| { s.spawn(move || { let _ = r.get(1); }); });
/// }
/// ```
pub struct SharedReadEnv {
    p: NonNull<ffi::MDB_env>,
    d: ffi::MDB_dbi,
    limit: usize,
    active: AtomicUsize,
}
// SAFETY: LMDB permits environment sharing across threads. The only exposed
// operations start independent read-only NOTLS transactions. DBI is fixed
// before sharing; there is no resize, write, DBI close or mutation of config.
// Every transaction borrows this owner, so close cannot race with a read.
// External file/lock invariants remain the unsafe constructor's obligation.
unsafe impl Send for SharedReadEnv {}
unsafe impl Sync for SharedReadEnv {}
struct Permit<'e>(&'e AtomicUsize);
impl Drop for Permit<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}
impl SharedReadEnv {
    /// # Safety
    /// Same file/mapping and process-wide unique environment invariants as
    /// Env::open_readonly. No truncation, replacement, incompatible process,
    /// or external resize while the environment exists. Only a normal-mapped
    /// checksum-free official 1.0.3 file with a conventional byte-key table.
    pub unsafe fn open(path: &Path, name: &CStr, map_bytes: usize, limit: usize) -> Result<Self> {
        if !(1..=16).contains(&limit) {
            return Err(22);
        }
        let mut env = unsafe { Env::open_inner(path, true, map_bytes, true) }?;
        let txn = env.txn(true)?;
        let d = txn.db(name, false)?;
        // A read transaction that opens a DBI must commit to publish the handle.
        txn.commit()?;
        let env = ManuallyDrop::new(env);
        Ok(Self {
            p: env.p,
            d,
            limit,
            active: AtomicUsize::new(0),
        })
    }
    pub fn read(&self) -> Result<Read<'_>> {
        self.active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                if n < self.limit {
                    Some(n + 1)
                } else {
                    None
                }
            })
            .map_err(|_| ffi::MDB_READERS_FULL)?;
        let permit = Permit(&self.active);
        let mut p = ptr::null_mut();
        check(unsafe {
            ffi::mdb_txn_begin(self.p.as_ptr(), ptr::null_mut(), ffi::MDB_RDONLY, &mut p)
        })?;
        let t = Txn {
            p: Some(NonNull::new(p).ok_or(22)?),
            _env: PhantomData,
            _exclusive: None,
        };
        Ok(Read {
            t,
            d: self.d,
            _permit: Some(permit),
        })
    }
    pub fn active_readers(&self) -> usize {
        self.active.load(Ordering::Acquire)
    }
}
impl Drop for SharedReadEnv {
    fn drop(&mut self) {
        if self.active_readers() == 0 {
            unsafe { ffi::mdb_env_close(self.p.as_ptr()) }
        }
        // A forgotten read snapshot can retain its native reader slot;
        // leaking the environment is safer than closing a live transaction.
    }
}
