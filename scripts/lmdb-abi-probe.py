"""Construct a C/Rust ABI probe from the checked-in pg_mdb declarations."""
import re
from pathlib import Path


def generate(consumer: Path, syscrate: Path):
    text = (syscrate / "src/bindings.rs").read_text()
    header = syscrate / "lmdb/libraries/liblmdb"
    ns_include = syscrate
    c = [
        '#include "pg_mdb_namespace.h"',
        '#include "lmdb.h"',
        '#include <stddef.h>',
        '#include <stdint.h>',
        '#ifdef _MSC_VER',
        '#define P6_ALIGN(T) __alignof(T)',
        '#else',
        '#define P6_ALIGN(T) _Alignof(T)',
        '#endif',
    ]
    pairs = []

    def add(cval, rustval):
        pairs.append((cval, rustval))

    for ty in ["mdb_size_t", "mdb_mode_t", "mdb_filehandle_t", "MDB_dbi", "MDB_cursor_op"]:
        add(f"sizeof({ty})", f"size_of::<{ty}>()")
        add(f"P6_ALIGN({ty})", f"align_of::<{ty}>()")
    for name, body in re.findall(r"pub struct (MDB_\w+) \{(.*?)\n\}", text, re.S):
        fields = re.findall(r"pub (\w+):", body)
        if not fields:
            continue
        add(f"sizeof({name})", f"size_of::<{name}>()")
        add(f"P6_ALIGN({name})", f"align_of::<{name}>()")
        for field in fields:
            add(f"offsetof({name}, {field})", f"offset_of!({name}, {field})")
    for name in sorted(set(re.findall(r"pub const (MDB_\w+):", text))):
        if name in {"MDB_FMT_Z", "MDB_VERSION_DATE"}:
            for i in range(2 if name == "MDB_FMT_Z" else 13):
                add(f"{name}[{i}]", f"{name}[{i}]")
        else:
            add(name, name)
    for name in re.findall(r"pub type (MDB_\w+_func|MDB_crypto_hooks)\s*=", text):
        add(f"sizeof({name} *)", f"size_of::<{name}>()")
        add(f"P6_ALIGN({name} *)", f"align_of::<{name}>()")
    add("((MDB_cursor_op)-1 < (MDB_cursor_op)0)", "(MDB_cursor_op::MIN != 0) as u64")
    add("((mdb_mode_t)-1 < (mdb_mode_t)0)", "(mdb_mode_t::MIN != 0) as u64")
    c.append("uint64_t p6_abi_value(size_t i) { switch(i) {")
    for i, (cv, _) in enumerate(pairs):
        c.append(f"case {i}: return (uint64_t)({cv});")
    c += ["default: return UINT64_MAX;", "} }"]
    callbacks = set(re.findall(r"pub type (MDB_\w+_func|MDB_crypto_hooks)\s*=", text))

    def ctype(t):
        t = t.strip()
        if t.startswith("*mut "):
            return ctype(t[5:]) + " *"
        if t.startswith("*const "):
            return "const " + ctype(t[7:]) + " *"
        mapping = {
            "usize": "size_t",
            "::libc::c_int": "int",
            "::libc::c_uint": "unsigned int",
            "::libc::c_char": "char",
            "::libc::c_void": "void",
        }
        return mapping.get(t, t + " *" if t in callbacks else t)

    funcs = []
    c.append("void p6_signatures(void) {")
    for name, params, result in re.findall(
        r"pub fn (pg_mdb_\w+)\((.*?)\)\s*(?:->\s*([^;]+))?;", text, re.S
    ):
        args = [ctype(x.split(": ", 1)[1]) for x in params.split(",") if x.strip()]
        c.append(f"  {ctype(result or 'void')} (*check_{name})({', '.join(args) or 'void'}) = &{name};")
        c.append(f"  (void)check_{name};")
        funcs.append(name)
    c.append("}")
    assert len(funcs) == 69, f"expected 69 pg_mdb_* declarations, got {len(funcs)}"
    (consumer / "abi.c").write_text("\n".join(c) + "\n")
    (consumer / "build.rs").write_text(
        'fn main(){cc::Build::new().file("abi.c")'
        + f'.include({repr(ns_include.as_posix()).replace(chr(39), chr(34))})'
        + f'.include({repr(header.as_posix()).replace(chr(39), chr(34))})'
        + '.flag_if_supported("-Werror=incompatible-pointer-types")'
        + '.flag_if_supported("/we4133")'
        + '.flag_if_supported("/we4113")'
        + '.compile("plybyte_abi_probe");}\n'
    )
    rust = [
        "use plybyte_lmdb_sys::*;",
        "use std::mem::{size_of, align_of, offset_of};",
        'unsafe extern "C" { fn p6_abi_value(i: usize) -> u64; fn p6_signatures(); }',
        "#[test] fn check_native_abi() { unsafe { p6_signatures(); }",
    ]
    for i, (cv, rv) in enumerate(pairs):
        rust.append(f'assert_eq!(unsafe {{ p6_abi_value({i}) }}, ({rv}) as u64, "{cv}");')
    for name in funcs:
        rust.append(f"std::hint::black_box({name} as *const ());")
    rust += [
        "let (mut a,mut b,mut c)=(0,0,0); unsafe { pg_mdb_version(&mut a,&mut b,&mut c); }",
        "assert_eq!((a,b,c),(1,0,3));",
        f'println!("ABI: {len(pairs)} constants/layout values, {len(funcs)} pg_mdb_* C declarations");',
        "}",
    ]
    (consumer / "tests/abi.rs").write_text("\n".join(rust) + "\n")
    return {"layout_and_constants": len(pairs), "function_declarations": len(funcs)}
