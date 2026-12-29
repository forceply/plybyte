"""Prove source SI4 site-name cardinality exceeds format admission limit.

This is a census of the pinned Lichess source's simple unescaped ASCII URL
Site tags, not a second PGN parser or a normalizing projection.
"""
import pathlib,json,sys,re
p=pathlib.Path(sys.argv[1]);out=pathlib.Path(sys.argv[2])
names=set();n=0;seen=0
with p.open("rb") as f:
 for line in f:
  if line.startswith(b"[Event "):n+=1
  if line.startswith(b"[Site "):
   m=re.fullmatch(rb'\[Site "(https://lichess\.org/[A-Za-z0-9]+)"\]\r?\n',line)
   if m is None:continue
   seen+=1;names.add(m.group(1))
   if len(names)==524287:break
assert len(names)==524287
out.write_text(json.dumps({"source_record_at_threshold":n,"recognized_simple_unique_site_urls":len(names),"recognized_site_tags":seen,"si4_site_maximum_distinct_entries":524286,"capacity_exceeded":True,"note":"SI4 writer NameBuilder rejects new table ID+1 >= 2^19; no metadata removed."},indent=2)+"\n")
