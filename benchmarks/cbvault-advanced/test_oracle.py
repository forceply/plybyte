import io, unittest
import chess.pgn
from compare import CASES,compile_case,matches,id_sha
from pair import validate_candidate
from three_arm import verify_mapping

def game(text):
    g=chess.pgn.read_game(io.StringIO(text))
    assert g and not g.errors, g.errors
    return g
def hit(g, **q):
    return matches(g,q,compile_case(q))

class IndependentOracle(unittest.TestCase):
    def test_window_initial_final(self):
        g=game("1. e4 e5 2. Nf3 *")
        self.assertTrue(hit(g,look="Pe2",last=1))
        self.assertTrue(hit(g,look="Pe4 pe5",last=1))
        self.assertFalse(hit(g,look="Pe4 pe5 Nf3",last=1))
        self.assertTrue(hit(g,look="Pe4 pe5 Nf3",first=2,last=2))
        self.assertFalse(hit(g,look="Pe2",first=2,last=2))
        self.assertTrue(hit(game("*"),look="Pe2",last=1))
    def test_custom_black_null_and_numbering(self):
        g=game('[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/4P3/4K3 b - - 0 10"]\n\n10... -- 11. e4 -- *')
        self.assertTrue(hit(g,look="Pe2",first=10,last=10,length=2))
        self.assertFalse(hit(g,look="Pe4",first=10,last=10))
        self.assertTrue(hit(g,look="Pe4",first=11,last=11))
        self.assertTrue(hit(g,look="Pe4",first=2,last=2,numbering="relative"))
        self.assertFalse(hit(g,look="Pe4",first=1,last=1,numbering="relative"))
        w=game("1. -- e5 2. e4 *")
        self.assertTrue(hit(w,look="pe5",first=1,last=1))
        self.assertFalse(hit(w,look="Pe4",first=1,last=1))
    def test_mirrors_jokers_exclusions(self):
        g=game('[SetUp "1"]\n[FEN "4k3/B7/8/8/8/8/8/4K3 w - - 0 1"]\n\n*')
        self.assertFalse(hit(g,look="Bh7"))
        self.assertTrue(hit(g,look="Bh7",mirror="v"))
        self.assertFalse(hit(g,look="Bh7",mirror="h"))
        self.assertTrue(hit(g,look="bh2",mirror="hv"))
        self.assertTrue(hit(g,look="Xa7",exclude="Na7",**{"or":"Ke1 kd8"}))
        self.assertFalse(hit(g,look="xa7"))
        self.assertTrue(hit(g,exclude="Xd5 xd5"))
    def test_mirror_orientation_changes_inside_run(self):
        g=game('[SetUp "1"]\n[FEN "4k3/8/8/8/8/8/8/4K3 w - - 0 1"]\n\n1. Kd1 *')
        self.assertTrue(hit(g,look="Ke1",mirror="v",length=2,last=1))
        self.assertFalse(hit(g,look="Ke1",length=2,last=1))
    def test_variations_inherit_prefix_not_sibling(self):
        g=game("1. e4 (1. d4 d5) e5 2. Nf3 (2. Bc4 Nc6) Nc6 *")
        self.assertFalse(hit(g,look="Bc4",last=3))
        self.assertTrue(hit(g,look="Bc4",last=3,variations=True,length=2))
        # Both independent alternatives are one matching position. The shared
        # root doesn't satisfy the OR: they must not be joined.
        sibling=game("1. Nf3 (1. Nc3) *")
        self.assertTrue(hit(sibling,variations=True,last=1,**{"or":"Nf3 Nc3"}))
        self.assertFalse(hit(sibling,variations=True,last=1,length=2,**{"or":"Nf3 Nc3"}))
        self.assertTrue(hit(sibling,look="Pe2",variations=True,last=1,length=2))
    def test_special_moves(self):
        ep=game("1. e4 a6 2. e5 d5 3. exd6 *")
        self.assertTrue(hit(ep,look="Pd6",exclude="Xd5 xd5",first=3,last=3))
        pr=game('[SetUp "1"]\n[FEN "4k3/P7/8/8/8/8/7p/4K3 w - - 0 1"]\n\n1. a8=N h1=N *')
        self.assertTrue(hit(pr,look="Na8 nh1",last=1))
        ca=game('[SetUp "1"]\n[FEN "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1"]\n\n1. O-O O-O-O *')
        self.assertTrue(hit(ca,look="Kg1 Rf1 kc8 rd8",last=1))
    def test_metadata(self):
        g=game('[WhiteElo "2400"]\n[BlackElo "2100"]\n[Result "1/2-1/2"]\n\n1. e4 1/2-1/2')
        self.assertTrue(hit(g,look="Pe4",elo_min=2100,result="1/2"))
        self.assertFalse(hit(g,look="Pe4",elo_min=2200))
        self.assertFalse(hit(g,look="Pe4",records="analysis"))
    def test_invalid_and_membership_digest(self):
        for q in ({},{"look":"Ke1 Xe1"},{"look":"Ke1","length":0},{"look":"Ke1","first":2,"last":1},{"look":"Ke1","mirror":"x"}):
            with self.assertRaises(ValueError):compile_case(q)
        for q in CASES:compile_case(q)
        self.assertNotEqual(id_sha([1,3]),id_sha([1,4]))
    def test_dense_mapping_validator(self):
        self.assertEqual(verify_mapping(io.StringIO("1,1\n2,2\n"),2),2)
        for source,n in (("",1),("1,1\n",2),("1,1\n2,3\n",2),("1,1\n1,1\n",2),("1,1\n2,2\n",1)):
            with self.assertRaises(ValueError):verify_mapping(io.StringIO(source),n)
    def test_candidate_gate_rejects_equal_count_wrong_ids_and_stale_generation(self):
        ident={"source_archive_sha256":"a"*64,"mapping_sha256":"b"*64,"source_revision":"c"*40,"native_version":"1.0.3","snapshot":{"generation":1}}
        req={"query":{"id":"strict-last-1"},"workers":1}
        r=dict(ident,query_id="strict-last-1",workers=1,complete=True,failed=0,matches=2,ids=[1,3],query_ns=500)
        self.assertEqual(validate_candidate(r,ident,req,[1,3],2),500)
        for change in ({"ids":[1,4]},{"snapshot":{"generation":0}},{"complete":False},{"workers":4},{"matches":3},{"failed":1}):
            with self.assertRaises(ValueError):validate_candidate(dict(r,**change),ident,req,[1,3],2)
if __name__=="__main__":unittest.main()
