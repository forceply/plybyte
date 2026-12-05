"""Deterministic valid operation seeds, including longer multi-batch input."""
import pathlib,random,sys
root=pathlib.Path(sys.argv[1]);root.mkdir(parents=True,exist_ok=True)
(root/"ordinary").write_bytes(bytes([1,1,3,4,5,0,2,2,6,8,9,0,0,1,0,0,0,0,1,3,1,1,1,0]))
(root/"append").write_bytes(bytes([3,2,6,4,5,2,4,3,5,8,9,0,3,2,3,0,0,0,0,1,0,1,1,0]))
(root/"rollback").write_bytes(bytes([2,3,6,4,5,1,1,2,2,8,9,0,3,4,3,0,0,0,4,5,6,1,1,0]))
rng=random.Random(735)
(root/"multi-batch").write_bytes(bytes(rng.randrange(256) for _ in range(384)))
