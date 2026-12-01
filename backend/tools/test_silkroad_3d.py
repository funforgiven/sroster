"""Unit tests for Silkroad Online 3D binary asset decoders and region bundles."""

import base64
import io
import json
import struct
import tempfile
import unittest
from pathlib import Path, PurePosixPath

from PIL import Image

from client_textures import DDJ_HEADER
from import_3d_assets import import_cave_regions, import_outdoor_regions
from silkroad_3d import (
    BAN_SIGNATURE,
    BMS_SIGNATURE,
    BMT_SIGNATURE,
    BSK_SIGNATURE,
    BSR_SIGNATURE,
    MAP_BLOCK_BYTES,
    MAP_BLOCK_COUNT,
    MAP_M_SIGNATURE,
    MAP_O2_RECORD,
    MAP_O2_SIGNATURE,
    MAP_SECTOR_VERTS_AXIS,
    MAP_T_SIGNATURE,
    MAP_VERTEX,
    MAP_WATER,
    build_outdoor_region_bundle,
    decode_ban,
    decode_bms_render,
    decode_bmt,
    decode_bsk,
    decode_bsr_render,
    decode_efp,
    decode_map_m,
    decode_map_o2,
    decode_map_t,
    decode_tile2d_ifo,
)
from world3d_terrain import bake_surface
from test_route_dungeon import definition
from test_route_objects import mesh_bytes, reference


def _pack_text(value: str) -> bytes:
    raw = value.encode("cp949")
    return struct.pack("<I", len(raw)) + raw


def _dds(color):
    texture = io.BytesIO()
    Image.new("RGBA", (8, 8), color).save(texture, format="DDS")
    return texture.getvalue()


def _ddj(color):
    dds = _dds(color)
    return DDJ_HEADER + struct.pack("<II", len(dds), 0) + dds


def _make_map_m() -> bytes:
    buf = bytearray(MAP_M_SIGNATURE)
    for b in range(MAP_BLOCK_COUNT):
        block = bytearray(b"BLK000")
        for v in range(17 * 17):
            packed_tile = (b % 4) | (16 << 10 if b == 0 and v == 1 else 0)
            block.extend(MAP_VERTEX.pack(float(b + (v % 17)), packed_tile, 200))
        water_type = b if b < 2 else -1
        block.extend(MAP_WATER.pack(water_type, 2, 12.5 if water_type >= 0 else 0.0))
        block.extend(bytes(MAP_BLOCK_BYTES - len(block)))
        assert len(block) == MAP_BLOCK_BYTES
        buf.extend(block)
    return bytes(buf)


def _make_map_o2() -> bytes:
    buf = bytearray(MAP_O2_SIGNATURE)
    gate = MAP_O2_RECORD.pack(42, 120.0, 15.0, 240.0, -1, 1.5, 999, 0, 1, 1, 0x4A3A)
    neighbor = MAP_O2_RECORD.pack(42, 40.0, 32.0, 20.0, -1, 0.25, 999, 0, 1, 1, 0x4A3B)
    for group in range(144):
        entries = {1: (gate,), 45: (gate,), 143: (neighbor,)}.get(group, ())
        buf.extend(struct.pack("<H", len(entries)))
        buf.extend(b"".join(entries))
    return bytes(buf)


def _make_bsr(*meshes) -> bytes:
    mtrl_off = 96
    mtrl_blk = struct.pack("<II", 1, 0) + _pack_text("prim/mtrl/gate.bmt")
    mesh_off = mtrl_off + len(mtrl_blk)
    mesh_blk = struct.pack("<I", len(meshes)) + b"".join(_pack_text(mesh) + bytes(4) for mesh in meshes)
    header = BSR_SIGNATURE + struct.pack("<8II", mtrl_off, mesh_off, *([0] * 6), 1)
    return header.ljust(mtrl_off, b"\x00") + mtrl_blk + mesh_blk


def _make_bmt(texture="gate.ddj", absolute=False) -> bytes:
    return (
        BMT_SIGNATURE + struct.pack("<I", 1) + _pack_text("GateMat")
        + struct.pack("<16ffI", 0.25, 0.5, 0.75, 0, *([1.0] * 12), 32.0, 0)
        + _pack_text(texture) + struct.pack("<fBBB", 1, 0, 0, int(absolute))
    )


def _make_static_mesh() -> bytes:
    header_end = 12 + 48
    names = _pack_text("GateMesh") + _pack_text("GateMat") + bytes(4)
    vert_off = 72 + len(names)
    vertices = struct.pack("<I", 3)
    for point in ((0, 0, 0), (20, 0, 0), (0, 10, 5)):
        vertices += struct.pack("<8f", *point, 0, 0, 1, 0.25, 0.75) + bytes(12)
    groups_off = vert_off + len(vertices)
    faces_off = groups_off + 4
    offsets = [vert_off, groups_off, faces_off, *([0] * 9)]
    return (
        BMS_SIGNATURE + struct.pack("<12I", *offsets) + bytes(72 - header_end)
        + names + vertices + bytes(4) + struct.pack("<IHHH", 1, 0, 1, 2)
    )


class Silkroad3dDecoderTests(unittest.TestCase):
    def test_decode_map_m_and_o2_and_bundle(self):
        raw_m = _make_map_m()
        decoded_m = decode_map_m(raw_m)
        self.assertEqual(decoded_m["grid_size"], MAP_SECTOR_VERTS_AXIS)
        self.assertEqual(len(decoded_m["heights"]), MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
        self.assertEqual([plane["water_type"] for plane in decoded_m["water"]], [0, 1])
        self.assertEqual(decoded_m["water"][0]["height"], 12.5)
        self.assertEqual(decoded_m["textures"][1], 0)
        self.assertEqual(decoded_m["texture_scales"][1], 16)

        placements = decode_map_o2(_make_map_o2())
        self.assertEqual(len(placements), 2)
        self.assertEqual(placements[0]["asset_id"], 42)
        self.assertTrue(placements[0]["large"])
        self.assertTrue(placements[0]["structure"])
        self.assertEqual((placements[1]["region"], placements[1]["y"], placements[1]["z"]), (0x4A3B, 20.0, 32.0))
        with self.assertRaises(ValueError):
            decode_map_o2(_make_map_o2()[:-1])

        tiles = decode_tile2d_ifo(
            b'JMXV2DTI1001\n3\n0 0x0 "grass" "Grass_01.DDJ" {230, 4}\n'
            b'1 0x0 "rock" "rock_01.ddj"\n2 0x0 "escape" "../outside.ddj"\n'
        )
        self.assertEqual(tiles[0], "tile2d/grass_01.ddj")
        self.assertNotIn(2, tiles)

        bundle = build_outdoor_region_bundle(
            0x4A3A,
            map_m=decoded_m,
            map_o2=placements,
            tile_catalog=tiles,
            object_index={42: PurePosixPath("res/bldg/gate.bsr")},
        )
        self.assertEqual(bundle["region"], 0x4A3A)
        self.assertEqual(bundle["sector_x"], 0x3A)
        self.assertEqual(bundle["sector_y"], 0x4A)
        self.assertEqual(bundle["objects"][0]["resource"], "res/bldg/gate.bsr")
        self.assertNotIn("surface", bundle["terrain"])

    def test_decode_map_t(self):
        dds = _dds((100, 100, 100, 255))
        raw_t = MAP_T_SIGNATURE + bytes(96 * 96) + struct.pack("<II", len(dds) + 8, 3) + dds
        self.assertEqual(decode_map_t(raw_t), dds)
        with self.assertRaises(ValueError):
            decode_map_t(raw_t[:-1])

    def test_terrain_bake_blends_native_corners_and_applies_lightmap(self):
        files = {
            "tile2d/red.ddj": _ddj((240, 10, 14, 255)),
            "tile2d/blue.ddj": _ddj((6, 9, 243, 255)),
        }
        refs = {"0": "tile2d/red.ddj", "1": "tile2d/blue.ddj"}

        def read_file(path, _limit):
            return files[path.as_posix()]

        source = (2, [0, 1, 0, 1], refs, read_file)
        unlit = bake_surface(*source)
        lit = bake_surface(*source, lightmap_dds=_dds((32, 32, 32, 255)))
        self.assertEqual((lit["edge"], lit["tile_count"], lit["missing_tile_count"]), (16, 2, 0))
        self.assertTrue(lit["baked_light"])
        with Image.open(io.BytesIO(base64.b64decode(unlit["jpeg"]))) as image:
            left, center, right = (image.getpixel((x, 8)) for x in (0, 8, 15))
            self.assertGreater(left[0], right[0] + 140)
            self.assertGreater(right[2], left[2] + 140)
            self.assertGreater(center[0], 75)
            self.assertGreater(center[2], 75)
        with Image.open(io.BytesIO(base64.b64decode(lit["jpeg"]))) as image:
            self.assertLess(image.getpixel((0, 8))[0], left[0] - 60)

    def test_decode_bms_render_mesh(self):
        header_end = 12 + 48
        names = _pack_text("GateMesh") + _pack_text("GateMat")
        vert_off = 72 + len(names)
        verts = struct.pack("<I", 3)
        for p in ((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)):
            verts += struct.pack("<8f", p[0], p[1], p[2], 0.0, 0.0, 1.0, 0.0, 0.0) + b"\x00" * 12
        face_off = vert_off + len(verts)
        faces = struct.pack("<IHHH", 1, 0, 1, 2)
        offsets = [vert_off, 0, face_off, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        raw = BMS_SIGNATURE + struct.pack("<12I", *offsets) + b"\x00" * (72 - header_end) + names + verts + faces
        mesh = decode_bms_render(raw)
        self.assertEqual(mesh["name"], "GateMesh")
        self.assertEqual(mesh["material"], "GateMat")
        self.assertEqual(len(mesh["positions"]), 9)
        self.assertEqual(mesh["indices"], [0, 1, 2])

    def test_decode_bsr_bmt_bsk_ban_efp(self):
        bsr = decode_bsr_render(_make_bsr("prim/mesh/gate.bms", "prim/mesh/arch.bms"))
        self.assertEqual(bsr["materials"], ["prim/mtrl/gate.bmt"])
        self.assertEqual(bsr["meshes"], ["prim/mesh/gate.bms", "prim/mesh/arch.bms"])

        bmt = decode_bmt(_make_bmt("prim/mtrl/gate.ddj", absolute=True))
        self.assertEqual(bmt["materials"][0]["texture"], "prim/mtrl/gate.ddj")
        self.assertTrue(bmt["materials"][0]["texture_absolute"])

        raw_bsk = BSK_SIGNATURE + struct.pack("<IB", 1, 0) + _pack_text("Bip01") + _pack_text("") + struct.pack("<7f", 0, 0, 0, 1, 0, 10, 0)
        bsk = decode_bsk(raw_bsk)
        self.assertEqual(bsk["bones"][0]["name"], "Bip01")

        raw_ban = (
            BAN_SIGNATURE
            + _pack_text("stand")
            + struct.pack("<III", 1000, 30, 1)
            + _pack_text("Bip01")
            + struct.pack("<II7f", 1, 0, 0, 0, 0, 1, 0, 10, 0)
        )
        ban = decode_ban(raw_ban)
        self.assertEqual(ban["duration_ms"], 1000)
        self.assertEqual(len(ban["tracks"][0]["keys"]), 1)

        efp = decode_efp(b"JMXVEFP\x00textures/fireball.ddj\x00meshes/cone.bms\x00")
        self.assertEqual(efp["textures"], ["textures/fireball.ddj"])
        self.assertEqual(efp["meshes"], ["meshes/cone.bms"])

    def test_import_outdoor_regions_cli_helper(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            map_dir = root / "map"
            (map_dir / "74").mkdir(parents=True)
            (map_dir / "74" / "58.m").write_bytes(_make_map_m())
            (map_dir / "74" / "58.o2").write_bytes(_make_map_o2())
            lightmap = _dds((90, 90, 90, 255))
            (map_dir / "74/58.t").write_bytes(MAP_T_SIGNATURE + bytes(96 * 96) + struct.pack("<II", len(lightmap) + 8, 3) + lightmap)
            (map_dir / "tile2d.ifo").write_bytes(b'JMXV2DTI1001\n1\n0 0x0 "grass" "GRASS.ddj"\n')
            (map_dir / "Tile2D").mkdir()
            (map_dir / "Tile2D" / "Grass.ddj").write_bytes(_ddj((23, 128, 42, 255)))
            dest = root / "out" / "Legion"
            summary = import_outdoor_regions(map_dir, None, dest, [0x4A3A])
            self.assertEqual(summary["outdoor_regions"], 1)
            self.assertEqual(summary["lightmaps"], 1)
            bundle = json.loads((dest / "region/region-0x4a3a.json").read_text())
            surface = bundle["terrain"]["surface"]
            self.assertEqual((surface["edge"], surface["tile_count"], surface["missing_tile_count"]), (1536, 1, 3))
            self.assertTrue(surface["baked_light"])
            self.assertTrue((dest / "texture/lightmap-74-58.png").is_file())

    def test_import_native_scenery_from_only_the_placed_resources(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            map_dir = root / "map"
            data = root / "data"
            dest = root / "out" / "Legion"
            fixture = {
                map_dir / "74/58.m": _make_map_m(),
                map_dir / "74/58.o2": _make_map_o2(),
                map_dir / "object.ifo": b'JMXVOBJI1000\n2\n42 0x0 "res/gate.cpd"\n43 0x0 "res/unused.bsr"\n',
                data / "res/gate.cpd": b"JMXVCPD 0101" + struct.pack("<III", 0, 20, 1) + _pack_text("res/gate.bsr"),
                data / "res/Gate.BSR": _make_bsr("prim/mesh/gate.bms", "prim/mesh/invalid.bms"),
                data / "prim/mtrl/gate.bmt": _make_bmt(),
                data / "prim/mtrl/gate.ddj": _ddj((24, 166, 42, 128)),
                data / "prim/mesh/gate.bms": _make_static_mesh(),
                data / "prim/mesh/invalid.bms": _make_static_mesh()[:-2] + b"\xff\xff",
            }
            for path, content in fixture.items():
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
            import_outdoor_regions(map_dir, data, dest, [0x4A3A])
            bundle = json.loads((dest / "region/region-0x4a3a.json").read_text())
            self.assertEqual([item["resource"] for item in bundle["objects"]], ["res/gate.cpd"] * 2)
            self.assertEqual(list(bundle["scenery"]["models"]), ["res/gate.cpd"])
            mesh, = bundle["scenery"]["models"]["res/gate.cpd"]
            self.assertEqual(struct.unpack("<3H", base64.b64decode(mesh["indices"])), (0, 1, 2))
            self.assertEqual(len(base64.b64decode(mesh["vertices"])), 3 * 32)
            self.assertEqual(mesh["diffuse"], [0.25, 0.5, 0.75])
            png, = bundle["scenery"]["textures"].values()
            with Image.open(io.BytesIO(base64.b64decode(png))) as image:
                self.assertEqual(image.getpixel((0, 0)), (24, 166, 42, 128))

    def test_cave_region_exports_only_native_walkable_triangles(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = Path(tmp) / "data"
            dest = Path(tmp) / "private"
            nav = bytearray(mesh_bytes(flags=8))
            first_triangle_kind = 64 + 4 + 4 * 13 + 4 + 6
            struct.pack_into("<H", nav, first_triangle_kind, 7)
            files = {
                "Dungeon/DungeonInfo.txt": b'1\t1\t"Dungeon\\Main.dof"\n',
                "Dungeon/Main.DOF": definition(0x8001),
                "RES/Dungeon/Hall.bsr": reference(BSR_SIGNATURE, 40, "Prim\\Walk.bms"),
                "Prim/Walk.BMS": bytes(nav),
            }
            for path, content in files.items():
                file = data / path
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(content)

            self.assertEqual(import_cave_regions(data, dest, [0x8001]), 1)
            bundle = json.loads((dest / "region/region-0x8001.json").read_text())
            self.assertEqual(len(bundle["rooms"]), 2)
            self.assertEqual(list(bundle["walk_meshes"]), ["res/dungeon/hall.bsr"])
            walk = bundle["walk_meshes"]["res/dungeon/hall.bsr"]
            self.assertEqual(list(struct.iter_unpack("<3f", base64.b64decode(walk["vertices"]))), [
                (20, 30, 20), (10, 40, 25), (20, 40, 25),
            ])
            self.assertEqual(struct.unpack("<3H", base64.b64decode(walk["indices"])), (0, 2, 1))


if __name__ == "__main__":
    unittest.main()
