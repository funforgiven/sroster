from copy import deepcopy
import unittest

from compare_party import compare, compare_cadence


class PartyComparisonTest(unittest.TestCase):
    def setUp(self):
        self.expected = {("Legion", "Blade"), ("Other Realm", "Blade")}
        blade = {
            "server": "Legion", "name": "Blade", "at": 999, "received_at": 1000, "online": True,
            "level": 140, "hp": 850, "hp_max": 900, "mp": 870, "mp_max": 1050,
            "xp": 1000, "max_xp": 3500, "xp_rate": 120, "dead": False, "sp": 345,
            "camp": "Camp", "zone": "Cave", "x": -400, "y": 200, "radius": 40, "party_size": 1,
            "weapon": "Blade +9", "profile": "", "durability": 22, "free_slots": 31,
            "masteries": {"Force": 103, "Blade": 140}, "buffs": ["Speed", "Shield"],
            "gold": 100_000, "bank_gold": 0, "potions": {"hp": 4, "mp": 0}, "mobs": ["Shade", "Bat"],
        }
        other = dict(blade, server="Other Realm", zone=None, camp="Ridge", mobs=["Wolf", "Owl"])
        self.legacy = {"now": 1002, "members": [blade, other]}
        self.sroster = {"now": 1003, "members": [
            dict(deepcopy(row), reported_at=row["at"], access="owner", publisher_fresh=True, botting=True)
            for row in (other, blade)
        ], "online": 2, "mean_rate": 120,
            "training": {"areas": ["Cave", "Ridge"], "nearby_monsters": ["Shade", "Bat", "Wolf"]}}
        for row in self.sroster["members"]:
            del row["at"]

    def compare(self):
        return compare(self.legacy, self.sroster, self.expected, max_capture_skew=5, max_report_skew=20)

    def test_matches_exact_identities_and_normalizes_only_shared_measurements(self):
        blade = self.sroster["members"][1]
        blade["buffs"].reverse()
        blade["potions"]["vigor"] = 100
        blade["private_field"] = "must not appear"
        state = self.compare()
        self.assertTrue(state["comparable_readings_agree"])
        self.assertEqual([row["server"] for row in state["characters"]], ["Legion", "Other Realm"])
        self.assertEqual(state["characters"][0]["sroster"]["age_seconds"], 3)
        self.assertEqual(state["characters"][0]["unobserved"], ["shield", "role"])
        self.assertNotIn("must not appear", str(state))

    def test_missing_expected_rows_or_a_friend_projection_prevent_agreement(self):
        self.sroster["members"][1]["access"] = "play"
        state = self.compare()
        self.assertFalse(state["comparable_readings_agree"])
        self.assertFalse(state["characters"][0]["owner"])
        for roster in (self.legacy, self.sroster):
            roster["members"] = [row for row in roster["members"] if row["server"] == "Legion"]
        state = self.compare()
        self.assertFalse(state["comparable_readings_agree"])
        self.assertEqual(state["membership"]["partystats"]["missing"], [("Other Realm", "Blade")])

    def test_difference_classification_distinguishes_drift_missing_and_zero(self):
        other, blade = self.sroster["members"]
        other.update(reported_at=990, hp=810, xp_rate=100, bank_gold=None)
        blade["mp"] = 820
        del blade["potions"]["mp"]
        state = self.compare()
        self.assertFalse(state["comparable_readings_agree"])
        self.assertEqual(state["characters"][0]["differences"], {"mp": "different_reading", "potions.mp": "missing_reading"})
        self.assertEqual(state["characters"][1]["differences"], {
            "hp": "review_observation_window", "xp_rate": "review_observation_window", "bank_gold": "missing_reading",
        })
        other["reported_at"] = 978
        self.sroster["now"] = 1008
        state = self.compare()
        self.assertFalse(state["within_capture_window"])
        self.assertFalse(state["characters"][1]["within_report_window"])

    def test_staleness_boundary_and_native_disconnect_have_distinct_evidence(self):
        self.legacy["now"] = self.sroster["now"] = 1090
        self.assertTrue(self.compare()["comparable_readings_agree"])
        blade = self.sroster["members"][1]
        blade.update(game_disconnected_at=1080, online=False)
        status = self.compare()["characters"][0]["sroster"]
        self.assertEqual(status["age_seconds"], 90)
        self.assertTrue(status["consistent"] and status["game_disconnected"])
        blade.update(game_disconnected_at=None, publisher_fresh=False, online=False)
        self.sroster["now"] = 1091
        state = self.compare()
        self.assertFalse(state["comparable_readings_agree"])
        self.assertTrue(state["characters"][0]["sroster"]["consistent"])
        self.assertFalse(state["characters"][0]["sroster"]["game_disconnected"])
        self.assertFalse(state["characters"][1]["sroster"]["consistent"])

    def test_duplicate_identities_and_bad_required_measurements_are_invalid(self):
        self.legacy["members"].append(deepcopy(self.legacy["members"][0]))
        with self.assertRaisesRegex(ValueError, "Duplicate server and character"):
            self.compare()
        self.legacy["members"].pop()
        self.legacy["members"][0]["hp"] = True
        with self.assertRaisesRegex(ValueError, "numeric reading for hp"):
            self.compare()

    def captures(self, baseline, report_field, interval, *, start_at=1000):
        captures = []
        for now in range(start_at, start_at + 121, 1 if report_field == "reported_at" else 5):
            capture = deepcopy(baseline)
            capture["now"] = now
            for row in capture["members"]:
                start = 997 if row["server"] == "Legion" else 999
                at = now - (now - start) % interval
                row.update({report_field: at, "received_at": at})
            captures.append(capture)
        return captures

    def test_cadence_ignores_repeated_captures_and_checks_each_reporter(self):
        first = self.captures(self.legacy, "at", 20)
        second = self.captures(self.sroster, "reported_at", 30)
        result = compare_cadence(first, second, self.expected)
        self.assertTrue(result["cadence_agrees"])
        self.assertEqual(result["common_capture_window"], {"from": 1000, "to": 1120})
        self.assertEqual(result["partystats"]["interval_range_seconds"], [18, 22])
        self.assertEqual(result["sroster"]["interval_range_seconds"], [28, 35])
        blade, other = result["partystats"]["characters"]
        self.assertEqual(blade["report_times"], [997, 1017, 1037, 1057, 1077, 1097, 1117])
        self.assertEqual(other["report_times"], [999, 1019, 1039, 1059, 1079, 1099, 1119])
        self.assertEqual(blade["intervals_seconds"], [20] * 6)
        self.assertEqual(set(result["sroster"]["characters"][0]["intervals_seconds"]), {30})
        fast = self.captures(self.sroster, "reported_at", 10)
        for snapshot, fast_snapshot in zip(second, fast):
            snapshot["members"][1] = fast_snapshot["members"][1]
        result = compare_cadence(first, second, self.expected)
        self.assertFalse(result["cadence_agrees"])
        self.assertEqual(set(result["sroster"]["characters"][0]["intervals_seconds"]), {10})
        self.assertTrue(result["sroster"]["characters"][1]["within_report_cadence"])
        late = self.captures(self.sroster, "reported_at", 40)
        self.assertFalse(compare_cadence(first, late, self.expected)["cadence_agrees"])
        normal = self.captures(self.sroster, "reported_at", 30)
        self.assertTrue(compare_cadence(first, normal[::5], self.expected)["cadence_agrees"])

    def test_cadence_requires_enough_observations_with_no_capture_gaps(self):
        first = self.captures(self.legacy, "at", 20)
        second = self.captures(self.sroster, "reported_at", 30)
        result = compare_cadence(first, second[:4], self.expected)
        self.assertFalse(result["cadence_agrees"])
        self.assertFalse(result["partystats"]["matches"])
        self.assertEqual(result["partystats"]["captures_in_common_window"], 1)
        result = compare_cadence(first[::2], second, self.expected)
        self.assertFalse(result["cadence_agrees"])
        self.assertEqual(result["partystats"]["capture_gaps"][0], {"from": 1000, "to": 1010})
        with self.assertRaisesRegex(ValueError, "strictly increasing"):
            compare_cadence([first[0], first[0]], second, self.expected)

    def test_cadence_rejects_individually_sufficient_but_disjoint_captures(self):
        first = self.captures(self.legacy, "at", 20)
        second = self.captures(self.sroster, "reported_at", 30, start_at=1140)
        result = compare_cadence(first, second, self.expected)
        self.assertFalse(result["cadence_agrees"])
        self.assertIsNone(result["common_capture_window"])
        self.assertEqual(result["partystats"]["capture_window"], {"from": 1000, "to": 1120})
        self.assertEqual(result["sroster"]["capture_window"], {"from": 1140, "to": 1260})
        self.assertEqual(result["sroster"]["captures_in_common_window"], 0)

    def test_cadence_requires_enough_observations_inside_the_overlap(self):
        first = self.captures(self.legacy, "at", 20)
        second = self.captures(self.sroster, "reported_at", 30, start_at=1113)
        result = compare_cadence(first, second, self.expected)
        self.assertFalse(result["cadence_agrees"])
        self.assertEqual(result["common_capture_window"], {"from": 1113, "to": 1120})
        self.assertEqual(result["partystats"]["captures_in_common_window"], 2)
        self.assertFalse(result["sroster"]["matches"])

    def test_cadence_checks_shared_boundaries_and_ignores_earlier_observations(self):
        first = self.captures(self.legacy, "at", 20)
        second = self.captures(self.sroster, "reported_at", 30)
        del first[0]["members"][0]
        result = compare_cadence(first, second[3:], self.expected)
        self.assertTrue(result["cadence_agrees"])
        self.assertEqual(result["common_capture_window"], {"from": 1003, "to": 1120})
        self.assertEqual(result["partystats"]["captures_in_common_window"], 24)
        result = compare_cadence(first[:1] + first[3:], second[3:], self.expected)
        self.assertFalse(result["cadence_agrees"])
        self.assertIn({"from": 1003, "to": 1015}, result["partystats"]["capture_gaps"])

    def test_cadence_detects_membership_access_and_disconnect_changes(self):
        first = self.captures(self.legacy, "at", 20)
        second = self.captures(self.sroster, "reported_at", 30)
        del first[1]["members"][0]
        first[2]["members"].append(dict(first[2]["members"][0], name="Unexpected"))
        second[3]["members"][0]["access"] = "read"
        second[4]["members"][1].update(game_disconnected_at=1003, online=False)
        result = compare_cadence(first, second, self.expected)
        self.assertFalse(result["cadence_agrees"])
        self.assertEqual(result["partystats"]["unexpected"], [("Legion", "Unexpected")])
        self.assertEqual(result["partystats"]["characters"][0]["unavailable_at"], [1005])
        self.assertEqual(result["sroster"]["characters"][0]["unavailable_at"], [1004])
        self.assertEqual(result["sroster"]["characters"][1]["unavailable_at"], [1003])


if __name__ == "__main__":
    unittest.main()
