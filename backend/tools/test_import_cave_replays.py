import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from import_cave_replays import attach_recording, import_replays


def point(region, x, y, z=0):
    return {"region": region, "x": x, "y": y, "z": z}


def catalog(event, arrival):
    return {
        "version": 1, "locale": "vSRO", "server": "Legion", "kind": "cave_teleports",
        "stations": [
            {"id": 1, "code": "GATE_IN", "name": "Entrance", "crossings": [event]},
            {"id": 2, "code": "GATE_OUT", "name": "Arrival", "arrival": arrival},
        ],
        "links": [{"source": 1, "destination": 2, "gold": 0, "without_job_transport": True}],
    }


class CaveReplayTests(unittest.TestCase):
    def test_recording_matches_real_rim_away_from_sample_midpoint(self):
        event = {
            "approach": point(25000, 6469.8, 1095),
            "trigger": point(25000, 6470.2, 1095),
            "rim": [point(25000, 6470, 1080), point(25000, 6470, 1102)],
        }
        arrival = point(32769, -24378, 2)
        data = catalog(event, arrival)
        recording = b"walk,168,97,1240,1390,0\r\nwalk,6473,1099,0\r\nwait,1200\r\nwait,3800\r\nwalk,-32767,-24378,2,0\r\n"
        for _ in range(2):
            attach_recording(data, "GATE_IN", "GATE_OUT", recording)
        replays = data["links"][0]["replays"]
        self.assertEqual(replays, [{
            "crossing": event, "start": point(25000, 6460, 1099), "enter": point(25000, 6473, 1099),
            "waits": [1200, 3800], "arrival": arrival,
        }])

    def test_same_floor_entry_cannot_be_inferred_from_wait_alone(self):
        event = {
            "approach": point(32769, -24370.2, 2),
            "trigger": point(32769, -24369.8, 2),
            "rim": [point(32769, -24370, 0), point(32769, -24370, 4)],
        }
        arrival = point(32769, -24350, 2)
        recording = b"walk,32769,-24373,2,0\nwalk,32769,-24368,2,0\nwait,5000\nwalk,32769,-24350,2,0\n"
        for invalid in [
            recording.replace(b"-24368,2,0", b"-24371,2,0"),
            recording.replace(b",2,0", b",2,12", 2),
            recording.replace(b"wait,5000", b"wait,0"),
            recording.replace(b"wait,5000", b"wait,5000\nreturn"),
            recording.replace(b"32769,-24350", b"32770,-24350"),
            recording.replace(b"-24350,2,0", b"-24340,2,0"),
            recording + recording.replace(b"-24373,2,0", b"-24374,2,0"),
        ]:
            with self.assertRaisesRegex(ValueError, "one recorded entry"):
                attach_recording(catalog(event, arrival), "GATE_IN", "GATE_OUT", invalid)
        reverse = b"walk,32769,-24368,2,0\nwalk,32769,-24373,2,0\nwait,5000\nwalk,32769,-24350,2,0\n"
        with self.assertRaisesRegex(ValueError, "one recorded entry"):
            attach_recording(catalog(event, arrival), "GATE_IN", "GATE_OUT", reverse)
        data = catalog(event, arrival)
        attach_recording(data, "GATE_IN", "GATE_OUT", recording)
        self.assertEqual(data["links"][0]["replays"][0]["arrival"], arrival)
        unqualified = {key: value for key, value in event.items() if key != "rim"}
        with self.assertRaisesRegex(ValueError, "one recorded entry"):
            attach_recording(catalog(unqualified, arrival), "GATE_IN", "GATE_OUT", recording)

    def test_invalid_later_clip_preserves_the_existing_catalog(self):
        event = {
            "approach": point(25000, 6469.8, 1095),
            "trigger": point(25000, 6470.2, 1095),
            "rim": [point(25000, 6470, 1080), point(25000, 6470, 1102)],
        }
        with TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "catalog.json"
            path.write_text(json.dumps(catalog(event, point(32769, -24378, 2))), encoding="utf-8")
            before = path.read_bytes()
            usable = root / "crossing.txt"
            usable.write_bytes(b"walk,6468,1095,0\nwalk,6472,1095,0\nwait,1000\nwalk,32769,-24378,2,0\n")
            invalid = root / "rejected.txt"
            invalid.write_bytes(b"invalid")
            with self.assertRaisesRegex(ValueError, "one recorded entry"):
                import_replays("Legion", path, [("GATE_IN", "GATE_OUT", usable), ("GATE_IN", "GATE_OUT", invalid)], path)
            self.assertEqual(path.read_bytes(), before)
