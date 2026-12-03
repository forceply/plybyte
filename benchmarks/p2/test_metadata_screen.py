import unittest
import random
import sqlite3
import pyarrow as pa
from metadata_screen import bounded_page,arrow_page,sql_pred
class RankTest(unittest.TestCase):
    def test_bounded_matches_full(self):
        rng=random.Random(42)
        rows=[{"id":i+1,"year":rng.choice([None,0,2020,2021,2022])} for i in range(12345)]
        rng.shuffle(rows)
        schema=pa.schema([("id",pa.uint64()),("year",pa.uint16())])
        batches=[pa.RecordBatch.from_pylist(rows[i:i+257],schema=schema) for i in range(0,len(rows),257)]
        for offset in (0,50,4950,12340,13000):
            expected=[r["id"] for r in sorted(rows,key=lambda r:(r["year"] is None,-(r["year"] or 0),r["id"]))[offset:offset+50]]
            self.assertEqual(arrow_page(batches,"year",offset),(len(rows),expected))
            self.assertEqual(bounded_page(iter(batches),"year",offset,chunk_rows=1111),(len(rows),expected))
        self.assertEqual(bounded_page(iter([]),"year",0),(0,[]))
    def test_prefix_ranges(self):
        db=sqlite3.connect(":memory:")
        db.execute("create table t(white text)")
        names=[None,"","a","ab","aß","b","a\uFFFF","\uD7FF","\uE000","\U0010ffff","\U0010ffffx","ž","𐐨"]
        db.executemany("insert into t values (?)",[(n,) for n in names])
        for prefix in ("","a","aß","\uD7FF","\U0010ffff","ž","𐐨"):
            where,args=sql_pred([("white","prefix",prefix)])
            actual=[x[0] for x in db.execute("select white from t where "+where,args)]
            self.assertEqual(actual,[n for n in names if n is not None and n.startswith(prefix)])
if __name__=="__main__":unittest.main()
