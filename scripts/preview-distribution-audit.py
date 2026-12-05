#!/usr/bin/env python3
"""Inspect actual wheel/npm notices and dynamic exports; Unix collision test."""
import argparse,hashlib,json,os,pathlib,struct,subprocess,sys,tarfile,tempfile,zipfile
p=argparse.ArgumentParser()
for k in ("wheel","npm","old-source","output"):p.add_argument("--"+k,type=pathlib.Path,required=True)
a=p.parse_args()
def pe_exports(b):
    pe=struct.unpack_from("<I",b,0x3c)[0]
    assert b[pe:pe+4]==b"PE\0\0"
    sections=struct.unpack_from("<H",b,pe+6)[0]
    size=struct.unpack_from("<H",b,pe+20)[0];opt=pe+24
    magic=struct.unpack_from("<H",b,opt)[0];assert magic in (0x10b,0x20b)
    directory=opt+(96 if magic==0x10b else 112)
    rva,sz=struct.unpack_from("<II",b,directory)
    if not rva:return []
    def offset(r):
        for i in range(sections):
            vsize,va,rawsize,rawptr=struct.unpack_from("<IIII",b,opt+size+40*i+8)
            if va<=r<va+max(vsize,rawsize):
                o=rawptr+r-va;assert o<len(b);return o
        raise ValueError("unmapped export RVA")
    e=offset(rva);n=struct.unpack_from("<I",b,e+24)[0];names=struct.unpack_from("<I",b,e+32)[0]
    assert n<10000
    return [b[x:b.index(b"\0",x)].decode("ascii") for i in range(n) for x in [offset(struct.unpack_from("<I",b,offset(names)+4*i)[0])]]
def exports(path):
    if os.name=="nt":return pe_exports(path.read_bytes())
    cmd=["nm","-gU",str(path)] if sys.platform=="darwin" else ["nm","-D","--defined-only",str(path)]
    return [l.split()[-1] for l in subprocess.check_output(cmd,text=True).splitlines() if l.split() and not l.endswith(":")]
required={"LICENSE","LICENSE-LMDB","NOTICE-LMDB","LICENSE-HEED","LICENSE-SYS","THIRD-PARTY-LICENSES.txt"}
report={"platform":sys.platform,"wheel_sha256":hashlib.sha256(a.wheel.read_bytes()).hexdigest(),"npm_sha256":hashlib.sha256(a.npm.read_bytes()).hexdigest()}
with tempfile.TemporaryDirectory(prefix="preview-audit-") as tmp:
    root=pathlib.Path(tmp)
    with zipfile.ZipFile(a.wheel) as z:
        assert required<={pathlib.PurePosixPath(n).name for n in z.namelist()}
        name=next(n for n in z.namelist() if n.endswith((".pyd",".so")))
        pybin=root/pathlib.PurePosixPath(name).name;pybin.write_bytes(z.read(name))
    with tarfile.open(a.npm) as t:
        assert required<={pathlib.PurePosixPath(n).name for n in t.getnames()}
        nodebin=root/"index.node";nodebin.write_bytes(t.extractfile("package/index.node").read())
    report["exports"]={k:exports(b) for k,b in [("python",pybin),("node",nodebin)]}
    for syms in report["exports"].values():assert not any(x.lstrip("_").startswith("mdb_") for x in syms),syms
    report["notices"]=sorted(required)
    if os.name!="nt":
        # Use the actual built packages, not the source workspace.
        lib=root/("liblmdb0937.dylib" if sys.platform=="darwin" else "liblmdb0937.so")
        flag="-dynamiclib" if sys.platform=="darwin" else "-shared"
        subprocess.run(["cc","-O2","-fPIC",flag,"-pthread",str(a.old_source/"mdb.c"),str(a.old_source/"midl.c"),"-o",str(lib)],check=True)
        subprocess.run([sys.executable,"-m","pip","install","--no-deps","--target",str(root/"python"),str(a.wheel)],check=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        code='''import ctypes,sys,json
sys.path.insert(0,sys.argv[1]);a,b,c=ctypes.c_int(),ctypes.c_int(),ctypes.c_int()
old=ctypes.CDLL(sys.argv[2],mode=ctypes.RTLD_GLOBAL);old.mdb_version(ctypes.byref(a),ctypes.byref(b),ctypes.byref(c))
assert (a.value,b.value,c.value)==(0,9,37)
import plybyte_chess_probe as p
assert p.native_version()=="1.0.3"
def op(**r):return json.loads(p.preview_execute(sys.argv[3],json.dumps(r)))
op(op="create",preset="compact")
assert op(op="import_pgn",pgn='[White "Alpha"]\\n[Black "Beta"]\\n[Result "*"]\\n\\n1. e4 e5 *\\n')["committed"]==1
assert op(op="verify")["count"]==1
print(json.dumps({"old":[a.value,b.value,c.value],"new":p.native_version(),"records":1}))'''
        report["python_coexistence"]=json.loads(subprocess.check_output([sys.executable,"-c",code,str(root/"python"),str(lib),str(root/"py.pb")],text=True))
        js='''const p=require(process.argv[1]);if(p.nativeVersion()!=="1.0.3")throw Error("native version");
const op=r=>JSON.parse(p.previewExecute(process.argv[2],JSON.stringify(r)));
op({op:"create",preset:"compact"});
if(op({op:"import_pgn",pgn:'[White "Alpha"]\\n[Black "Beta"]\\n[Result "*"]\\n\\n1. e4 e5 *\\n'}).committed!==1||op({op:"verify"}).count!==1)throw Error("record mismatch");
console.log(JSON.stringify({native:p.nativeVersion(),records:1}));'''
        # macOS hardened executables can strip DYLD_INSERT_LIBRARIES; report
        # only export checks there, not an unproven injected-runtime claim.
        if sys.platform!="darwin":
            report["node_coexistence"]=json.loads(subprocess.check_output(["node","-e",js,str(nodebin),str(root/"node.pb")],env={**os.environ,"LD_PRELOAD":str(lib)},text=True))
        else:report["node_coexistence"]="not asserted on macOS; hardened loader may ignore injection"
    else:report["coexistence"]="PE export isolation checked; simultaneous old DLL runtime not yet tested"
a.output.write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
print("distribution audit passed",a.output)
