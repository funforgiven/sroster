import unittest

from check_non3d import PENDING_DETAIL, check_coverage, prepare_register, required_features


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
| SITE-NEWS | Excluded from Sroster. | Scope decision. |
| PRODUCT-EXCLUSIONS | Verify paid plans stay out of navigation and the API. |
| ALERT-ALERTS-LOGIN-QUEUE | Blocked · awaiting native evidence. |
"""
EXCLUDED = "SITE-NEWS"
REQUIRED = [
    "SHARE-PIN", "LEGACY-ROSTER-STALE", "CFG-PROTECTION-POTIONS-AUTO-USE-HP",
    "BUILDER-CONDITION-TIME", "UI-CHARACTER-MONITOR", "RELEASE-RESTORE-REPLAY",
    EXCLUDED, "PRODUCT-EXCLUSIONS", "ALERT-ALERTS-LOGIN-QUEUE",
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
            check([feature for feature in REQUIRED if feature != EXCLUDED]),
            check([EXCLUDED], "excluded", "decision#approved-scope"),
        ))
        self.assertTrue(report["coverage_complete"])
        self.assertEqual(report["passed"], len(REQUIRED) - 1)
        self.assertEqual(report["excluded"], [EXCLUDED])

    def test_required_rows_cannot_be_excluded_by_the_register(self):
        for feature in ("LEGACY-ROSTER-STALE", "RELEASE-RESTORE-REPLAY", "PRODUCT-EXCLUSIONS", "ALERT-ALERTS-LOGIN-QUEUE"):
            with self.subTest(feature=feature), self.assertRaisesRegex(ValueError, f"{feature} must be verified"):
                check_coverage(CATALOG, REVISION, record(check([EXCLUDED, feature], "excluded")))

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

    def test_preparing_a_register_lists_all_applicable_ids_as_pending(self):
        generated = prepare_register(CATALOG, REVISION, record())
        self.assertEqual(generated["revision"], REVISION)
        self.assertEqual([item["ids"] for item in generated["checks"]], [[feature] for feature in REQUIRED])
        legacy = generated["checks"][1]
        self.assertEqual(legacy["catalog"], {"path": "FEATURES.md", "line": 6, "section": "Sroster features"})
        self.assertEqual([item["ids"] for item in generated["checks"] if item["catalog"].get("exclusion_allowed")], [[EXCLUDED]])
        report = check_coverage(CATALOG, REVISION, generated)
        self.assertEqual(report["pending"], REQUIRED)
        self.assertEqual(report["missing"], [])
        self.assertFalse(report["coverage_complete"])

    def test_preparing_again_preserves_grouped_results_and_edited_pending_entries(self):
        original = record(
            check(REQUIRED[:2]),
            {"ids": [REQUIRED[2]], "result": "pending", "detail": "Waiting for the native field capture."},
        )
        expanded = prepare_register(CATALOG, REVISION, original)
        self.assertEqual(expanded["checks"][:2], original["checks"])
        self.assertEqual(len(original["checks"]), 2)
        self.assertEqual([item["ids"] for item in expanded["checks"][2:]], [[feature] for feature in REQUIRED[3:]])
        self.assertEqual(prepare_register(CATALOG, REVISION, expanded), expanded)
        with self.assertRaisesRegex(ValueError, "exact release candidate"):
            prepare_register(CATALOG, "2" * 40, original)
        with self.assertRaisesRegex(ValueError, "exact release candidate"):
            prepare_register(CATALOG, REVISION, None)

    def test_a_generated_placeholder_needs_an_outcome_before_it_can_pass(self):
        candidate = check(REQUIRED[:1])
        candidate["detail"] = PENDING_DETAIL
        with self.assertRaisesRegex(ValueError, "what was checked or decided"):
            check_coverage(CATALOG, REVISION, record(candidate))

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
                    check_coverage(CATALOG, REVISION, record(check([EXCLUDED], result, "")))


if __name__ == "__main__":
    unittest.main()
