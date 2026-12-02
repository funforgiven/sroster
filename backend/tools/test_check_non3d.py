import unittest

from check_non3d import check_coverage, required_features


REVISION = "1" * 40
CATALOG = """# Sroster features

| ID | Acceptance |
| --- | --- |
| SHARE-PIN | Exercise a locked session. |
| LEGACY-ROSTER-STALE | Verify 90-second freshness. |
| CFG-PROTECTION-POTIONS-AUTO-USE-HP | Verify the native write and reload. |
| BUILDER-CONDITION-TIME | Verify a saved clock predicate. |
| UI-CHARACTER-MONITOR | Check all applicable monitor actions. |
| UI-3D-SETTINGS | Compare the 3D settings. |
| 3D-SCENE | Compare a matched game scene. |
| BROWSER-3D | Verify 3D behavior in a browser. |
| RELEASE-RESTORE-REPLAY | Verify safe restore. |
| RELEASE-NON3D | Pass before starting 3D. |
| RELEASE-3D | Pass 3D and verify non-3D again. |
| RELEASE-PUBLIC-HTTPS | Complete external verification. |
| RELEASE-TRANSITION | Retire the old monitor. |
"""
REQUIRED = [
    "SHARE-PIN", "LEGACY-ROSTER-STALE", "CFG-PROTECTION-POTIONS-AUTO-USE-HP",
    "BUILDER-CONDITION-TIME", "UI-CHARACTER-MONITOR", "RELEASE-RESTORE-REPLAY",
]


def record(*checks):
    return {"revision": REVISION, "checks": list(checks)}


def check(ids, result="passed", evidence="verification#scoped-results"):
    return {"ids": ids, "result": result, "detail": "Recorded outcome and scope.", "evidence": evidence}


class Non3dCoverageTest(unittest.TestCase):
    def test_scope_includes_native_controls_builder_legacy_and_mixed_ui(self):
        self.assertEqual(list(required_features(CATALOG)), REQUIRED)
        self.assertEqual(required_features(CATALOG)["LEGACY-ROSTER-STALE"], 6)

    def test_complete_coverage_and_explicit_exclusion(self):
        report = check_coverage(CATALOG, REVISION, record(
            check(REQUIRED[:-1]), check(REQUIRED[-1:], "excluded", "decision#approved-scope"),
        ))
        self.assertTrue(report["coverage_complete"])
        self.assertEqual(report["passed"], 5)
        self.assertEqual(report["excluded"], REQUIRED[-1:])

    def test_failed_pending_and_missing_each_leave_coverage_open(self):
        for result in ("failed", "pending"):
            with self.subTest(result=result):
                report = check_coverage(CATALOG, REVISION, record(
                    check(REQUIRED[1:]), check(REQUIRED[:1], result),
                ))
                self.assertFalse(report["coverage_complete"])
                self.assertEqual(report[result], REQUIRED[:1])
                self.assertEqual(report["missing"], [])
        report = check_coverage(CATALOG, REVISION, record(check(REQUIRED[1:])))
        self.assertFalse(report["coverage_complete"])
        self.assertEqual(report["missing"], REQUIRED[:1])

    def test_rejects_wrong_revision_duplicates_out_of_scope_and_missing_proof(self):
        with self.assertRaisesRegex(ValueError, "exact release candidate"):
            check_coverage(CATALOG, "2" * 40, record(check(REQUIRED)))
        with self.assertRaisesRegex(ValueError, "Duplicate catalog ID"):
            required_features(CATALOG + "| SHARE-PIN | Another row. |\n")
        with self.assertRaisesRegex(ValueError, "more than one outcome"):
            check_coverage(CATALOG, REVISION, record(check(REQUIRED), check(REQUIRED[:1])))
        with self.assertRaisesRegex(ValueError, "outside"):
            check_coverage(CATALOG, REVISION, record(check(["3D-SCENE"])))
        for result in ("passed", "excluded"):
            with self.subTest(result=result):
                with self.assertRaisesRegex(ValueError, "evidence or approval reference"):
                    check_coverage(CATALOG, REVISION, record(check(REQUIRED[:1], result, "")))


if __name__ == "__main__":
    unittest.main()
