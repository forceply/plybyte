"""Linux proof of isolated loader handles, not arbitrary global symbol mixing.

Two native generations use their own API/handles on different disposable files.
Link internal ELF references with -Bsymbolic and use RTLD_LOCAL. Do not transfer
environment, transaction, DBI, or cursor handles between libraries.
"""
import argparse,ctypes as c,hashlib,json,os,pathlib,subprocess,tempfile
HERE=pathlib.Path(__file__).resolve().parent
UP=HERE.parents[1]/"benchmarks/lmdb-qualification/upstream"
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
class Val(c.Structure):
 _fields_=[("size",c.c_size_t),("data",c.c_void_p)]
def bind(lib,name,result,*args):
 f=getattr(lib,name);f.restype=result;f.argtypes=list(args);return f
class Engine:
 def __init__(self,lib,path,expected):
  self.lib=c.CDLL(str(lib),mode=os.RTLD_LOCAL|os.RTLD_NOW)
  P=c.c_void_p;U=c.c_uint;I=c.c_int;PP=c.POINTER(P)
  ver=bind(self.lib,"mdb_version",c.c_char_p,*([c.POINTER(I)]*3))
  a,b,d=I(),I(),I();ver(c.byref(a),c.byref(b),c.byref(d));self.version=(a.value,b.value,d.value);assert self.version==expected
  self.create=bind(self.lib,"mdb_env_create",I,PP)
  self.mapsize=bind(self.lib,"mdb_env_set_mapsize",I,P,c.c_size_t)
  self.open=bind(self.lib,"mdb_env_open",I,P,c.c_char_p,U,U)
  self.close=bind(self.lib,"mdb_env_close",None,P)
  self.begin=bind(self.lib,"mdb_txn_begin",I,P,P,U,PP)
  self.commit=bind(self.lib,"mdb_txn_commit",I,P)
  self.abort=bind(self.lib,"mdb_txn_abort",None,P)
  self.dbi=bind(self.lib,"mdb_dbi_open",I,P,c.c_char_p,U,c.POINTER(U))
  self.put=bind(self.lib,"mdb_put",I,P,U,c.POINTER(Val),c.POINTER(Val),U)
  self.get=bind(self.lib,"mdb_get",I,P,U,c.POINTER(Val),c.POINTER(Val))
  self.sync=bind(self.lib,"mdb_env_sync",I,P,I)
  self.env=P();assert self.create(c.byref(self.env))==0;assert self.mapsize(self.env,32*1024*1024)==0
  assert self.open(self.env,os.fsencode(path),0x4000,0o600)==0 # MDB_NOSUBDIR
 def write(self,body):
  t=c.c_void_p();d=c.c_uint();assert self.begin(self.env,None,0,c.byref(t))==0
  assert self.dbi(t,None,0,c.byref(d))==0
  k=c.create_string_buffer(b"k");v=c.create_string_buffer(body);key=Val(1,c.addressof(k));val=Val(len(body),c.addressof(v))
  assert self.put(t,d,key,val,0)==0;assert self.commit(t)==0;assert self.sync(self.env,1)==0
 def read(self):
  t=c.c_void_p();d=c.c_uint();assert self.begin(self.env,None,0x20000,c.byref(t))==0 # MDB_RDONLY
  try:
   assert self.dbi(t,None,0,c.byref(d))==0
   k=c.create_string_buffer(b"k");key=Val(1,c.addressof(k));val=Val();assert self.get(t,d,key,val)==0
   return c.string_at(val.data,val.size)
  finally:self.abort(t)
 def finish(self):self.close(self.env)
def child(args):
 first,second,root=args
 root=pathlib.Path(root);paths=[pathlib.Path(first),pathlib.Path(second)]
 versions=[(0,9,37) if "0.9.37" in p.name else (1,0,3) for p in paths]
 engines=[]
 try:
  for i,p in enumerate(paths):engines.append(Engine(p,root/f"db{i}",versions[i]))
  for repeat in range(32):
   for i,e in enumerate(engines):
    body=f"{e.version}:{repeat}".encode();e.write(body)
   for e in engines:assert e.read()==f"{e.version}:{repeat}".encode()
 finally:
  for e in reversed(engines):e.finish()
 print(json.dumps({"load_order":[list(v) for v in versions],"durable_writes":64,"verified_reads":64,"distinct_handles":True}))
def main():
 p=argparse.ArgumentParser();p.add_argument("--output",type=pathlib.Path);p.add_argument("--child",nargs=3);a=p.parse_args()
 if a.child:return child(a.child)
 rows=[];manifest=json.loads((UP.parent/"upstream.json").read_text())
 with tempfile.TemporaryDirectory(prefix="p6-coexist-") as td:
  root=pathlib.Path(td);libs={}
  for version in ("0.9.37","1.0.3"):
   tree=UP/version
   assert all(sha(tree/f)==v for f,v in manifest[version]["files"].items())
   lib=root/("liblmdb-"+version+".so");sources=[tree/"mdb.c",tree/"midl.c"]
   if version=="1.0.3":sources.append(tree/"module.c")
   subprocess.run([os.environ.get("CC","cc"),"-O2","-fPIC","-shared","-Wl,-Bsymbolic",*map(str,sources),"-lpthread","-ldl","-o",str(lib)],check=True)
   libs[version]=lib
  for order in (("0.9.37","1.0.3"),("1.0.3","0.9.37")):
   case=root/("-".join(order));case.mkdir()
   r=subprocess.check_output([os.sys.executable,__file__,"--child",str(libs[order[0]]),str(libs[order[1]]),str(case)],text=True,timeout=60)
   rows.append(json.loads(r))
  a.output.write_text(json.dumps({"libraries":{v:{"revision":manifest[v]["revision"],"sha256":sha(l)} for v,l in libs.items()},"results":rows},indent=2)+"\n")
 print("Two load orders, 128 durable writes and 128 verified reads across isolated generations")
if __name__=="__main__":main()
