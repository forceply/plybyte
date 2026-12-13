import importlib.util,pathlib,struct,unittest
ROOT=pathlib.Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location("compare",ROOT/"scripts/compare-smoke-annotation-trees.py")
compare=importlib.util.module_from_spec(spec);spec.loader.exec_module(compare)
raw=compare.raw

class AnnotationSourceTests(unittest.TestCase):
    def frame(self,content):
        return bytes.fromhex("8877665544332211")+struct.pack("<II",len(content),0)+bytes(8)+struct.pack("<H",0x2000)+content+struct.pack("<Q",34+len(content))
    def test_opaque_code_39_is_counted_but_not_projected(self):
        content=struct.pack("<iiH",0,2,39)+b"\x01\x00"+struct.pack("<H",3)+b"\x01\x0d\x02"+struct.pack("<i",0x7fffffff)
        items=raw.modern_items(b"x"+self.frame(content),1)
        self.assertEqual(items,[(0,39,b"\x01\x00"),(0,3,b"\x01\x0d\x02")])
        self.assertEqual(compare.project(items,1),([{"before":[],"after":[],"nags":[2,1,13]}],[]))
    def test_malformed_or_unknown_source_fails(self):
        for body in (struct.pack("<iiH",0,1,39)+b"\x01",struct.pack("<iiH",0,1,255)+struct.pack("<i",0x7fffffff)):
            with self.assertRaises(ValueError):
                raw.modern_items(b"x"+self.frame(body),1)
    def test_pgn_order_is_not_mainline_first_order(self):
        def move(word,alternatives=()):
            return {"word":word,"alternatives":list(alternatives)}
        def line(*moves):
            return {"moves":list(moves),"initial_comments":[]}
        tree=line(move(1,[line(move(3),move(4))]),move(2))
        self.assertEqual([(p,n["word"]) for p,n in compare.nodes(tree)], [((0,),1),((0,0,0),3),((0,0,1),4),((1,),2)])
        expected,_=compare.project([(1,3,b"\x04\x00\x00")],4)
        self.assertEqual(expected[1]["nags"],[4])
        self.assertEqual(expected[3]["nags"],[])
