fn main() {
    unsafe {
        let (mut a, mut b, mut c) = (0, 0, 0);
        plybyte_lmdb_sys::mdb_version(&mut a, &mut b, &mut c);
        println!("PlyByte expected 1.0.3 actual {a}.{b}.{c}");
        lmdb_master_sys::mdb_version(&mut a, &mut b, &mut c);
        println!("Other expected 0.9.70 actual {a}.{b}.{c}");
    }
}
