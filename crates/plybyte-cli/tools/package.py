"""Package one already tested platform CLI; smoke the exact extracted binary."""
import hashlib,json,os,pathlib,subprocess,sys,tempfile,zipfile
root=pathlib.Path(__file__).resolve().parents[1]
binary=pathlib.Path(sys.argv[1]).resolve()
platform=sys.argv[2]
out=pathlib.Path(sys.argv[3]).resolve()
out.mkdir(exist_ok=False)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
a=out/f"plybyte-cli-0.4.0-{platform}.zip"
with zipfile.ZipFile(a,"w",zipfile.ZIP_DEFLATED) as z:
 for p in [binary,root/"README.md",root/"LICENSE"]:
  z.write(p,p.name)
 z.writestr("SHA256SUMS",sha(binary)+"  "+binary.name+"\n")
with tempfile.TemporaryDirectory(prefix="plybyte-cli-archive-") as d:
 d=pathlib.Path(d)
 with zipfile.ZipFile(a) as z:z.extractall(d)
 exe=d/binary.name
 if os.name!="nt":exe.chmod(0o755)
 assert sha(exe)==sha(binary)
 def run(*args):
  return subprocess.check_output([str(exe),*map(str,args)],text=True)
 assert run("--version").strip()=="plybyte 0.4.0"
 contract=run("contract").strip()
 assert "format revision 1" in contract and "native LMDB 1.0.3" in contract
 pgn=d/"fixture.pgn";pgn.write_text('[Event "Smoke"]\n[White "Alpha"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 e5 *\n')
 db=d/"fixture.pbyte"
 run("create",db,"balanced")
 assert json.loads(run("import",db,pgn))["committed"]==1
 assert json.loads(run("verify",db))["verified"]==1
 report={"platform":platform,"version":"0.4.0","source_revision":subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip(),"scope":"standalone-cli-only","archive":a.name,"archive_sha256":sha(a),"binary_sha256":sha(binary),"contract":contract,"actual_extracted_cli_smoke":True}
 (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
 print(report)
