from copy import deepcopy
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from phbot_profile_evidence import compare_profiles, read_profile


class ProfileEvidenceTests(unittest.TestCase):
    def compare(self, before, after, field, samples=()):
        return compare_profiles(before, after, field, "35.1.3.0", 22, samples)

    def test_extracts_only_the_selected_weekday_field_and_detects_other_changes(self):
        before = {"Town": {"Return": {"ReturnStyriaDaysUTC": 0, "ReturnStyriaTimeUTC": "20:00"}},
                  "PrivateNote": "private profile text"}
        after = deepcopy(before)
        after["Town"]["Return"]["ReturnStyriaDaysUTC"] = 32
        result = self.compare(before, after, "styria-weekdays")
        self.assertEqual(result, {
            "phbot_version": "35.1.3.0", "game_locale": 22,
            "field": ["Town", "Return", "ReturnStyriaDaysUTC"],
            "changed": True, "other_fields_changed": False, "before": 0, "after": 32,
        })
        after["PrivateNote"] = "new private text"
        result = self.compare(before, after, "styria-weekdays")
        self.assertTrue(result["other_fields_changed"])
        self.assertNotIn("private", json.dumps(result))
        self.assertNotIn("20:00", json.dumps(result))
        self.assertEqual(before["Town"]["Return"]["ReturnStyriaDaysUTC"], 0)

    def test_preserves_array_order_and_identifies_only_explicit_synthetic_strings(self):
        # This unqualified list is synthetic. Its fields illustrate redaction only.
        first = {"Type": 9, "Name": "example area", "Value": "04:17", "Hidden": r"C:\private\profile.txt"}
        second = {"Type": 7, "Name": "other string", "Chat Key": "private chat key"}
        before = {"Loop": {"Conditions": [first, second], "Script": "excluded local script"}}
        after = {"Loop": {**before["Loop"], "Conditions": [second, first]}}
        result = self.compare(before, after, "training-conditions", ("example area", "04:17"))
        self.assertTrue(result["changed"])
        self.assertFalse(result["other_fields_changed"])
        self.assertEqual(result["after"]["items"][0]["fields"], [
            {"key": "Type", "value": 7},
            {"key": "Name", "value": {"kind": "text", "length": 12}},
            {"key": None},
        ])
        self.assertEqual(result["after"]["items"][1]["fields"][1:3], [
            {"key": "Name", "value": {"example": 1}}, {"key": "Value", "value": {"example": 2}},
        ])
        serialized = json.dumps(result)
        for value in ("example area", "04:17", "private", "other string", "excluded local script"):
            self.assertNotIn(value, serialized)

    def test_distinguishes_missing_empty_null_and_wrong_numeric_types(self):
        absent, empty = {}, {"Monster Preferences": []}
        result = self.compare(absent, empty, "monster-preferences")
        self.assertEqual(result["before"], {"kind": "missing"})
        self.assertEqual(result["after"], {"kind": "array", "count": 0, "items": []})
        result = self.compare(empty, {"Monster Preferences": None}, "monster-preferences")
        self.assertIsNone(result["after"])
        result = self.compare({"Union Party": {"UnionPartyType": False}}, {"Union Party": {"UnionPartyType": 0}},
                              "union-distribution")
        self.assertTrue(result["changed"])
        self.assertIs(result["before"], False)

    def test_reads_bom_and_rejects_ambiguous_or_invalid_profiles(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "fixture.json"
            path.write_bytes(b"\xef\xbb\xbf{\"Conditions\":[]}")
            self.assertEqual(read_profile(path), {"Conditions": []})
            for text in ('{"Conditions":[],"Conditions":null}', '{"Conditions":NaN}', "[]"):
                path.write_text(text, encoding="utf-8")
                with self.subTest(text=text), self.assertRaises(ValueError):
                    read_profile(path)


if __name__ == "__main__":
    unittest.main()
