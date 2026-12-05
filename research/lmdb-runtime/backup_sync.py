"""Check path-copy deferred write error reporting and caller-owned fd contract."""
import argparse,errno,json,os,pathlib,shutil,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
SOURCE=HERE.parents[1]/"benchmarks/lmdb-qualification/upstream/1.0.3"
PATCHES=sorted((HERE/"patches").glob("*.patch"))
def main():
    p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path,required=True);a=p.parse_args()
    rows=[]
    with tempfile.TemporaryDirectory(prefix="p6-sync-") as td:
        root=pathlib.Path(td)
        for arm,patches in (("before-sync",PATCHES[:4]),("patched",PATCHES)):
            tree=root/arm/"libraries/liblmdb";shutil.copytree(SOURCE,tree)
            for patch in patches:
                subprocess.run(["git","-c","core.autocrlf=false","apply","-"],input=patch.read_bytes().replace(b"\r\n",b"\n"),cwd=tree.parents[1],check=True)
            exe=root/arm/"probe"
            cmd=[os.environ.get("CC","cc"),"-O2","-I"+str(tree),HERE/"backup_sync.c",tree/"mdb.c",tree/"midl.c",tree/"module.c","-lpthread","-ldl","-Wl,--wrap=fsync","-Wl,--wrap=fdatasync","-o",exe]
            subprocess.run([str(x) for x in cmd],check=True)
            for checksum in (0,1):
              for compact in (0,1):
               for inject in (0,1):
                for fdapi in (0,1):
                    with tempfile.TemporaryDirectory(dir=root) as case:
                        path=pathlib.Path(case)
                        r=subprocess.run([str(x) for x in [exe,path/"source",path/"backup",checksum,compact,inject,fdapi]],text=True,capture_output=True,timeout=30,check=True)
                        row=dict(arm=arm,checksum=checksum,compact=compact,inject=inject,fdapi=fdapi,**json.loads(r.stdout))
                        expected_sync=arm=="patched" and not fdapi
                        row["passed"]=row["sync_calls"]==int(expected_sync) and row["rc"]==(errno.EIO if expected_sync and inject else 0)
                        rows.append(row);a.output.write_text(json.dumps(rows,indent=2)+"\n")
                        if not row["passed"]:raise RuntimeError(row)
    print(f"{len(rows)} path/fd backup sync checks passed")
if __name__=="__main__":main()
