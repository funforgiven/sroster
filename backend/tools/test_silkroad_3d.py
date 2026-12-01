"""Unit tests for Silkroad Online 3D binary asset decoders and region bundles."""

import struct
import tempfile
import unittest
from pathlib import Path, PurePosixPath

from import_3d_assets import import_outdoor_regions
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


def _pack_text(value: str) -> bytes:
    raw = value.encode("cp949")
    return struct.pack("<I", len(raw)) + raw


def _make_map_m() -> bytes:
    buf = bytearray(MAP_M_SIGNATURE)
    for b in range(MAP_BLOCK_COUNT):
        block = bytearray(b"BLK000")
        for v in range(17 * 17):
            block.extend(MAP_VERTEX.pack(float(b + (v % 17)), (b % 4), 200))
        water_type = 1 if b == 0 else 0
        block.extend(MAP_WATER.pack(water_type, 2 if water_type else 0, 12.5 if water_type else 0.0))
        block.extend(bytes(MAP_BLOCK_BYTES - len(block)))
        assert len(block) == MAP_BLOCK_BYTES
        buf.extend(block)
    return bytes(buf)


def _make_map_o2() -> bytes:
    buf = bytearray(MAP_O2_SIGNATURE)
    for b in range(MAP_BLOCK_COUNT):
        if b == 0:
            buf.extend(struct.pack("<H", 1))
            buf.extend(MAP_O2_RECORD.pack(42, 120.0, 15.0, 240.0, 0, 1.5, 999, 0, 1, 1, 0x4A3A))
        else:
            buf.extend(struct.pack("<H", 0))
    return bytes(buf)


class Silkroad3dDecoderTests(unittest.TestCase):
    def test_decode_map_m_and_o2_and_bundle(self):
        raw_m = _make_map_m()
        decoded_m = decode_map_m(raw_m)
        self.assertEqual(decoded_m["grid_size"], MAP_SECTOR_VERTS_AXIS)
        self.assertEqual(len(decoded_m["heights"]), MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
        self.assertEqual(len(decoded_m["water"]), 1)
        self.assertEqual(decoded_m["water"][0]["height"], 12.5)

        placements = decode_map_o2(_make_map_o2())
        self.assertEqual(len(placements), 1)
        self.assertEqual(placements[0]["asset_id"], 42)
        self.assertTrue(placements[0]["large"])
        self.assertTrue(placements[0]["structure"])

        tiles = decode_tile2d_ifo(b'JMXVTI2D1000\n2\n0 0x0 "grass" "tile2d/grass_01.ddj"\n1 0x0 "rock" "tile2d/rock_01.ddj"\n')
        self.assertEqual(tiles[0], "tile2d/grass_01.ddj")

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

    def test_decode_map_t(self):
        raw_t = MAP_T_SIGNATURE + b"\x00" * 16 + b"JMXVDDJ 1000" + struct.pack("<I", 28) + b"0123456789ab" + b"\x00" * 9216
        decoded = decode_map_t(raw_t)
        self.assertIsNotNone(decoded["lightmap_ddj"])
        self.assertTrue(decoded["lightmap_ddj"].startswith(b"JMXVDDJ 1000"))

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
        mtrl_off = 40
        mtrl_blk = struct.pack("<I", 1) + _pack_text("prim/mtrl/gate.bmt")
        mesh_off = mtrl_off + len(mtrl_blk)
        mesh_blk = struct.pack("<I", 1) + _pack_text("prim/mesh/gate.bms")
        raw_bsr = BSR_SIGNATURE + struct.pack("<7I", mtrl_off, mesh_off, 0, 0, 0, 0, 0) + mtrl_blk + mesh_blk
        bsr = decode_bsr_render(raw_bsr)
        self.assertEqual(bsr["materials"], ["prim/mtrl/gate.bmt"])
        self.assertEqual(bsr["meshes"], ["prim/mesh/gate.bms"])

        raw_bmt = (
            BMT_SIGNATURE
            + struct.pack("<I", 1)
            + _pack_text("GateMat")
            + struct.pack("<16ffI", *([1.0] * 16), 32.0, 0)
            + _pack_text("prim/mtrl/gate.ddj")
        )
        bmt = decode_bmt(raw_bmt)
        self.assertEqual(bmt["materials"][0]["texture"], "prim/mtrl/gate.ddj")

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
            dest = root / "out" / "Legion"
            summary = import_outdoor_regions(map_dir, None, dest, [0x4A3A])
            self.assertEqual(summary["outdoor_regions"], 1)
            self.assertTrue((dest / "region" / "region-0x4a3a.json").is_file())


if __name__ == "__main__":
    unittest.main()
