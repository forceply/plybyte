import importlib.util,json,pathlib,tempfile,unittest
ROOT=pathlib.Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location("stream_plan",ROOT/"scripts"/"build-streaming-plan.py")
stream=importlib.util.module_from_spec(spec);spec.loader.exec_module(stream)
class StreamingOracleTests(unittest.TestCase):
    def test_sort_and_digests(self):
        rows=[{"header":{"id":i,"date":{"year":None if i%5==0 else 2000+i%3},"white_elo":None},"hits":[]} for i in range(1,132)]
        expected=sorted(rows,key=lambda r:(r["header"]["date"]["year"] is None,-(r["header"]["date"]["year"] or 0),r["header"]["id"]))
        events=[{"event":"begin","id":"test","kind":"query","query":{"sort":"YearDescending"},"page_sizes":[50,200]}]
        events.extend({"event":"row","row":r} for r in reversed(rows))
        opening=[[None,{"count":1}]]
        events.append({"event":"end","exact_total":len(rows),"opening":opening})
        with tempfile.TemporaryDirectory() as d:
            case=stream.consume(map(json.dumps,events),pathlib.Path(d)/"rows.sqlite")[0]
        self.assertEqual(case["expected_result_sha256"],stream.sha({"rows":expected,"opening":opening,"exact_total":len(rows)}))
        self.assertEqual(case["timed_result_sha256"]["first-page"],stream.sha({"rows":expected[:50],"has_next":True}))
        self.assertEqual(case["deep_offset"],50)
        self.assertEqual(case["timed_result_sha256"]["deep-page"],stream.sha({"rows":expected[50:100],"has_next":True}))
        self.assertEqual(case["timed_result_sha256"]["aggregate"],stream.sha(opening))
    def test_incomplete(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(ValueError):
                stream.consume([json.dumps({"event":"begin","id":"broken","query":{"sort":"Id"}})],pathlib.Path(d)/"rows.sqlite")
if __name__=="__main__":unittest.main()
