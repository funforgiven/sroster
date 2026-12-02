from copy import deepcopy
import unittest

from compare_party import compare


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


if __name__ == "__main__":
    unittest.main()
