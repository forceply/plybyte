import importlib.util
import json
import pathlib
import unittest

spec=importlib.util.spec_from_file_location("lab",pathlib.Path(__file__).resolve().parents[1]/"check-native-oracle-lab.py")
lab=importlib.util.module_from_spec(spec)
spec.loader.exec_module(lab)

class NativeOracleLabTests(unittest.TestCase):
    def test_missing_or_wrong_metric_fails(self):
        plan={"record_count":1,"cases":[{"id":"q","timed_result_sha256":{"first-page":lab.digest([1]),"full-query":lab.digest([2])}}]}
        setup={"id":"","metric":"setup","result":{"records":1,"runtime":[1,0,3]}}
        first={"id":"q","metric":"first-page","result":[1]}
        full={"id":"q","metric":"full-query","result":[2]}
        for events,expected in (([setup,first,full],True),([setup,first],False),([setup,first,dict(full,result=[3])],False)):
            report={"cells":[]}
            self.assertEqual(lab.verify_events(map(json.dumps,events),plan,report),expected)
        with self.assertRaises(ValueError):
            lab.verify_events(map(json.dumps,[setup,first,first]),plan,{"cells":[]})
