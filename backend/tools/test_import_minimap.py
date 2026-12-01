import io
import json
import tempfile
import unittest
from pathlib import Path

from PIL import Image

from client_textures import DDJ_HEADER
from import_minimap import import_outdoor


class MinimapImportTests(unittest.TestCase):
    def test_import_anchors_the_native_tile_and_preserves_other_map_spaces(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source, destination = root / "minimap", root / "sroster"
            source.mkdir()
            destination.mkdir()
            manifest = destination / "manifest.json"
            bounds = {"left": 6336, "bottom": 960, "right": 6528, "top": 1152}
            prior = [
                {"server": "Legion", "region": 32769, "id": "cave", "bounds": bounds},
                {"server": "Another server", "id": "other-outdoor", "bounds": bounds},
                {"server": "Legion", "id": "old-outdoor", "bounds": bounds},
            ]
            manifest.write_text(json.dumps({"version": 1, "tiles": prior}), encoding="utf-8")
            dds = io.BytesIO()
            original = Image.new("RGBA", (2, 2), (0, 0, 255, 255))
            original.putpixel((0, 0), (255, 0, 0, 255))
            original.save(dds, format="DDS")
            payload = dds.getvalue()
            (source / "168x97.ddj").write_bytes(DDJ_HEADER + len(payload).to_bytes(4, "little") + bytes(4) + payload)
            (source / "168x128.ddj").write_bytes(b"outside the outdoor grid")

            self.assertEqual(import_outdoor("Legion", source, destination), 1)
            saved = json.loads(manifest.read_text(encoding="utf-8"))
            self.assertEqual(saved["tiles"][:2], prior[:2])
            tile = saved["tiles"][2]
            self.assertEqual(tile["server"], "Legion")
            self.assertEqual(tile["bounds"], bounds)
            with Image.open(destination / f"{tile['id']}.png") as converted:
                self.assertEqual(converted.getpixel((0, 0)), (255, 0, 0, 255))
                self.assertEqual(converted.getpixel((0, 1)), (0, 0, 255, 255))

            before = manifest.read_bytes()
            (source / "169x97.ddj").write_bytes(b"unknown format")
            with self.assertRaisesRegex(ValueError, "unsupported client texture"):
                import_outdoor("Legion", source, destination)
            self.assertEqual(manifest.read_bytes(), before)
