extern crate cc;

use std::env;
use std::path::PathBuf;

#[cfg(all(
    feature = "mdb_idl_logn_8",
    not(any(
        feature = "mdb_idl_logn_9",
        feature = "mdb_idl_logn_10",
        feature = "mdb_idl_logn_11",
        feature = "mdb_idl_logn_12",
        feature = "mdb_idl_logn_13",
        feature = "mdb_idl_logn_14",
        feature = "mdb_idl_logn_15",
        feature = "mdb_idl_logn_16"
    ))
))]
const MDB_IDL_LOGN: u8 = 8;
#[cfg(all(
    feature = "mdb_idl_logn_9",
    not(any(
        feature = "mdb_idl_logn_10",
        feature = "mdb_idl_logn_11",
        feature = "mdb_idl_logn_12",
        feature = "mdb_idl_logn_13",
        feature = "mdb_idl_logn_14",
        feature = "mdb_idl_logn_15",
        feature = "mdb_idl_logn_16"
    ))
))]
const MDB_IDL_LOGN: u8 = 9;
#[cfg(all(
    feature = "mdb_idl_logn_10",
    not(any(
        feature = "mdb_idl_logn_11",
        feature = "mdb_idl_logn_12",
        feature = "mdb_idl_logn_13",
        feature = "mdb_idl_logn_14",
        feature = "mdb_idl_logn_15",
        feature = "mdb_idl_logn_16"
    ))
))]
const MDB_IDL_LOGN: u8 = 10;
#[cfg(all(
    feature = "mdb_idl_logn_11",
    not(any(
        feature = "mdb_idl_logn_12",
        feature = "mdb_idl_logn_13",
        feature = "mdb_idl_logn_14",
        feature = "mdb_idl_logn_15",
        feature = "mdb_idl_logn_16"
    ))
))]
const MDB_IDL_LOGN: u8 = 11;
#[cfg(all(
    feature = "mdb_idl_logn_12",
    not(any(
        feature = "mdb_idl_logn_13",
        feature = "mdb_idl_logn_14",
        feature = "mdb_idl_logn_15",
        feature = "mdb_idl_logn_16"
    ))
))]
const MDB_IDL_LOGN: u8 = 12;
#[cfg(all(
    feature = "mdb_idl_logn_13",
    not(any(
        feature = "mdb_idl_logn_14",
        feature = "mdb_idl_logn_15",
        feature = "mdb_idl_logn_16"
    ))
))]
const MDB_IDL_LOGN: u8 = 13;
#[cfg(all(
    feature = "mdb_idl_logn_14",
    not(any(feature = "mdb_idl_logn_15", feature = "mdb_idl_logn_16"))
))]
const MDB_IDL_LOGN: u8 = 14;
#[cfg(all(feature = "mdb_idl_logn_15", not(any(feature = "mdb_idl_logn_16"))))]
const MDB_IDL_LOGN: u8 = 15;
#[cfg(any(
    feature = "mdb_idl_logn_16",
    not(any(
        feature = "mdb_idl_logn_8",
        feature = "mdb_idl_logn_9",
        feature = "mdb_idl_logn_10",
        feature = "mdb_idl_logn_11",
        feature = "mdb_idl_logn_12",
        feature = "mdb_idl_logn_13",
        feature = "mdb_idl_logn_14",
        feature = "mdb_idl_logn_15",
        feature = "mdb_idl_logn_16",
    ))
))]
const MDB_IDL_LOGN: u8 = 16;

macro_rules! warn {
    ($message:expr) => {
        println!("cargo:warning={}", $message);
    };
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=pg_mdb_namespace.h");
    println!("cargo::rerun-if-changed=lmdb");
    println!("cargo:symbol_prefix=pg_");

    let manifest_dir = PathBuf::from(&env::var("CARGO_MANIFEST_DIR").unwrap());
    let lmdb = manifest_dir.join("lmdb").join("libraries").join("liblmdb");
    let ns_header = manifest_dir.join("pg_mdb_namespace.h");
    let out_dir = PathBuf::from(&env::var("OUT_DIR").unwrap());

    // Keep vendored upstream LMDB 1.0.3 sources byte-identical and generate
    // deterministically namespaced translation units into OUT_DIR.
    let out_ns = out_dir.join("pg_mdb_namespace.h");
    std::fs::copy(&ns_header, &out_ns).expect("copy pg_mdb_namespace.h to OUT_DIR");

    let mdb_src = std::fs::read_to_string(lmdb.join("mdb.c")).expect("read upstream mdb.c");
    let p64_old = "#pragma comment(linker, \"/INCLUDE:mdb_tls_cbp\")";
    let p64_new = "#pragma comment(linker, \"/INCLUDE:pg_mdb_tls_cbp\")";
    let p32_old = "#pragma comment(linker, \"/INCLUDE:_mdb_tls_cbp\")";
    let p32_new = "#pragma comment(linker, \"/INCLUDE:_pg_mdb_tls_cbp\")";
    assert_eq!(
        mdb_src.matches(p64_old).count(),
        1,
        "unexpected MSVC x64 TLS pragma count in upstream mdb.c"
    );
    assert_eq!(
        mdb_src.matches(p32_old).count(),
        1,
        "unexpected MSVC x86 TLS pragma count in upstream mdb.c"
    );
    let mdb_namespaced = format!(
        "#include \"pg_mdb_namespace.h\"\n#line 1 \"mdb.c\"\n{}",
        mdb_src.replace(p64_old, p64_new).replace(p32_old, p32_new)
    );
    let pg_mdb_c = out_dir.join("pg_mdb.c");
    std::fs::write(&pg_mdb_c, mdb_namespaced).expect("write OUT_DIR/pg_mdb.c");

    let pg_midl_c = out_dir.join("pg_midl.c");
    std::fs::write(
        &pg_midl_c,
        "#include \"pg_mdb_namespace.h\"\n#include \"midl.c\"\n",
    )
    .expect("write OUT_DIR/pg_midl.c");

    let pg_module_c = out_dir.join("pg_module.c");
    std::fs::write(
        &pg_module_c,
        "#include \"pg_mdb_namespace.h\"\n#include \"module.c\"\n",
    )
    .expect("write OUT_DIR/pg_module.c");

    if cfg!(feature = "fuzzer") && cfg!(feature = "fuzzer-no-link") {
        warn!("Features `fuzzer` and `fuzzer-no-link` are mutually exclusive.");
        warn!("Building with `-fsanitize=fuzzer`.");
    }

    let mut builder = cc::Build::new();

    builder
        .include(&out_dir)
        .include(&lmdb)
        .define("MDB_IDL_LOGN", Some(MDB_IDL_LOGN.to_string().as_str()))
        .file(&pg_mdb_c)
        .file(&pg_midl_c)
        .file(&pg_module_c)
        // https://github.com/mozilla/lmdb/blob/b7df2cac50fb41e8bd16aab4cc5fd167be9e032a/libraries/liblmdb/Makefile#L23
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wbad-function-cast")
        .flag_if_supported("-Wuninitialized");

    // On Windows, link explicitly advapi32 for security functions
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rustc-link-lib=advapi32");
    }

    if cfg!(feature = "posix-sem") {
        builder.define("MDB_USE_POSIX_SEM", None);
    }

    if cfg!(feature = "use-valgrind") {
        builder.define("USE_VALGRIND", None);
    }

    if cfg!(feature = "asan") {
        builder.flag("-fsanitize=address");
    }

    if cfg!(feature = "fuzzer") {
        builder.flag("-fsanitize=fuzzer");
    } else if cfg!(feature = "fuzzer-no-link") {
        builder.flag("-fsanitize=fuzzer-no-link");
    }

    if cfg!(feature = "longer-keys") {
        builder.define("MDB_MAXKEYSIZE", "0");
    }

    if !cfg!(debug_assertions) {
        builder.define("NDEBUG", None);
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-lib=dl");
    }
    builder.compile("pg_mdb")
}
