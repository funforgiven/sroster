"""Unit tests for Silkroad Online 3D binary asset decoders, catalogs, model kits and region bundles."""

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
    build_model_kit,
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
from world3d_catalog import MediaCatalog, resolve_catalog_key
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
        block = bytearray(struct.pack("<IH", 0, 7))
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


def _make_bsr(*meshes, skeleton=None, attach_bone=None, anims=()) -> bytes:
    mtrl_off = 96
    mtrl_blk = struct.pack("<II", 1, 0) + _pack_text("prim/mtrl/gate.bmt")
    mesh_off = mtrl_off + len(mtrl_blk)
    mesh_blk = struct.pack("<I", len(meshes)) + b"".join(_pack_text(mesh) + bytes(4) for mesh in meshes)
    cursor = mesh_off + len(mesh_blk)
    skel_off = 0
    skel_blk = b""
    if skeleton:
        skel_off = cursor
        skel_blk = struct.pack("<I", 1) + _pack_text(skeleton)
        if attach_bone:
            skel_blk += _pack_text(attach_bone)
        cursor += len(skel_blk)
    anim_off = 0
    anim_blk = b""
    if anims:
        anim_off = cursor
        anim_blk = struct.pack("<III", 0x1000, 0, len(anims)) + b"".join(_pack_text(a) for a in anims)
        cursor += len(anim_blk)
    header = BSR_SIGNATURE + struct.pack("<8II", mtrl_off, mesh_off, skel_off, anim_off, 0, 0, 0, 0, 1)
    return header.ljust(mtrl_off, b"\x00") + mtrl_blk + mesh_blk + skel_blk + anim_blk


def _make_bmt(texture="gate.ddj", absolute=False, flags=0x341) -> bytes:
    return (
        BMT_SIGNATURE + struct.pack("<I", 1) + _pack_text("GateMat")
        + struct.pack("<16ffI", 0.25, 0.5, 0.75, 1.0, *([1.0] * 8), 0.0, 0.0, 0.0, 1.0, 32.0, flags)
        + _pack_text(texture) + struct.pack("<fBBB", 1.0, 0x20, 0x08, int(absolute))
    )


def _make_static_mesh(*, lightmap: str | None = None, skinned: bool = False) -> bytes:
    names = _pack_text("GateMesh") + _pack_text("GateMat") + bytes(4)
    vert_off = 72 + len(names)
    vert_flags = 0x400 if lightmap else 0
    vertices = bytearray(struct.pack("<I", 3))
    for i, point in enumerate(((0, 0, 0), (20, 0, 0), (0, 10, 5))):
        vertices.extend(struct.pack("<8f", *point, 0, 0, 1, 0.25, 0.75))
        if lightmap:
            vertices.extend(struct.pack("<2f", i * 0.25, 0.5))
        vertices.extend(bytes(12))
    if lightmap:
        vertices.extend(_pack_text(lightmap))
    groups_off = vert_off + len(vertices)
    if skinned:
        skin_blk = struct.pack("<I", 2) + _pack_text("Bip01") + _pack_text("Bip01 Spine")
        skin_blk += b"".join(struct.pack("<BHBH", 0, 50000, 1, 15535) for _ in range(3))
    else:
        skin_blk = bytes(4)
    faces_off = groups_off + len(skin_blk)
    offsets = [vert_off, groups_off, faces_off, *([0] * 9)]
    hdr_tail = struct.pack("<3I", 1, vert_flags, 0)
    return (
        BMS_SIGNATURE + struct.pack("<12I", *offsets) + hdr_tail
        + names + bytes(vertices) + skin_blk + struct.pack("<IHHH", 1, 0, 1, 2)
    )


def _make_bsk() -> bytes:
    ident = struct.pack("<4f3f", 0, 0, 0, 1, 0, 10, 0)
    b0 = struct.pack("<B", 0) + _pack_text("Bip01") + _pack_text("") + ident * 3 + struct.pack("<I", 1) + _pack_text("ai_end")
    tip = struct.pack("<4f3f", 0, 0, 0, 1, 0, 22, 0)
    b1 = struct.pack("<B", 0) + _pack_text("ai_end") + _pack_text("Bip01") + tip * 3 + struct.pack("<I", 0)
    return BSK_SIGNATURE + struct.pack("<I", 2) + b0 + b1 + bytes(8)


def _make_ban() -> bytes:
    k0 = struct.pack("<4f3f", 0, 0, 0, 1, 0, 10, 0)
    k1 = struct.pack("<4f3f", 0, 0.3827, 0, 0.9239, 0, 10.5, 0)
    return (
        BAN_SIGNATURE
        + struct.pack("<II", 0, 0)
        + _pack_text("stand")
        + struct.pack("<IIII", 1000, 30, 1, 2)
        + struct.pack("<II", 0, 1000)
        + struct.pack("<I", 1)
        + _pack_text("Bip01")
        + struct.pack("<I", 2)
        + k0 + k1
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
        self.assertEqual(decoded_m["env_id"], 7)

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

    def test_decode_bms_skinned_and_lightmapped_meshes(self):
        skinned = decode_bms_render(_make_static_mesh(skinned=True))
        self.assertEqual(skinned["name"], "GateMesh")
        self.assertEqual(skinned["material"], "GateMat")
        self.assertEqual(skinned["vertex_count"], 3)
        self.assertEqual(skinned["bones"], ["Bip01", "Bip01 Spine"])
        skin_recs = list(struct.iter_unpack("<BHBH", base64.b64decode(skinned["skin"])))
        self.assertEqual(skin_recs[0], (0, 50000, 1, 15535))

        lit = decode_bms_render(_make_static_mesh(lightmap="prim\\lightmap\\room_lm.ddj"))
        self.assertEqual(lit["lightmap"], "prim/lightmap/room_lm.ddj")
        self.assertEqual(len(base64.b64decode(lit["uv2"])), 3 * 8)

    def test_decode_bsr_bmt_bsk_ban_efp_and_model_kit(self):
        bsr_raw = _make_bsr(
            "prim/mesh/gate.bms",
            skeleton="prim/skel/gate.bsk",
            attach_bone="Bip01 R HandMid",
            anims=("prim/ani/stand.ban",),
        )
        bsr = decode_bsr_render(bsr_raw)
        self.assertEqual(bsr["materials"], ["prim/mtrl/gate.bmt"])
        self.assertEqual(bsr["meshes"], ["prim/mesh/gate.bms"])
        self.assertEqual(bsr["attach_bone"], "Bip01 R HandMid")
        self.assertEqual(bsr["animations"], ["prim/ani/stand.ban"])

        bmt = decode_bmt(_make_bmt("prim/mtrl/gate.ddj", absolute=True, flags=0x341))
        self.assertEqual(bmt["materials"][0]["texture"], "prim/mtrl/gate.ddj")
        self.assertTrue(bmt["materials"][0]["texture_absolute"])
        self.assertTrue(bmt["materials"][0]["double_sided"])
        self.assertTrue(bmt["materials"][0]["alpha_blend"])

        bsk = decode_bsk(_make_bsk())
        self.assertEqual([b["name"] for b in bsk["bones"]], ["Bip01", "ai_end"])
        self.assertEqual(bsk["bones"][1]["parent"], "Bip01")

        ban = decode_ban(_make_ban())
        self.assertEqual(ban["duration_ms"], 1000)
        self.assertEqual(ban["times"], [0, 1000])
        self.assertEqual(ban["tracks"][0]["count"], 2)
        self.assertEqual(len(base64.b64decode(ban["tracks"][0]["keys"])), 2 * 28)

        efp = decode_efp(b"JMXVEFF 0011\x00NormalTimeLife\x00StaticEmit\x00\x00\x00\x00\x08\x00\x00\x00\x01\x00\x00\x00RenderPlate\x00ViewBillboard\x00textures/fireball.ddj\x00meshes/cone.bms")
        self.assertEqual(efp["textures"], ["textures/fireball.ddj"])
        self.assertEqual(efp["meshes"], ["meshes/cone.bms"])
        self.assertEqual(efp["emitters"][0]["render"], "plate")
        self.assertEqual(efp["emitters"][0]["view"], "billboard")

        assets = {
            "res/gate.bsr": bsr_raw,
            "prim/mtrl/gate.bmt": _make_bmt(),
            "prim/mesh/gate.bms": _make_static_mesh(skinned=True),
            "prim/skel/gate.bsk": _make_bsk(),
        }
        kit = build_model_kit(PurePosixPath("res/gate.bsr"), lambda p, _l: assets[p.as_posix()])
        self.assertEqual(kit["attach_bone"], "Bip01 R HandMid")
        self.assertEqual(kit["parts"][0]["texture"], "prim/mtrl/gate.ddj")
        self.assertEqual(kit["animations"]["default"]["idle"], "prim/ani/stand.ban")

    def test_media_catalog_resolves_characters_clones_items_and_skills(self):
        char_row = ["0"] * 60
        char_row[0], char_row[1], char_row[2], char_row[4] = "1", "2111", "MOB_KK_ISHADE", "xxx"
        char_row[9], char_row[10], char_row[11], char_row[52] = "1", "2", "1", "mob\\karakoram\\ishade.bsr"
        clone_row = list(char_row)
        clone_row[1], clone_row[2], clone_row[4], clone_row[52] = "2112", "MOB_KK_ISHADE_CLON", "MOB_KK_ISHADE", "xxx"

        item_row = ["0"] * 56
        item_row[0], item_row[1], item_row[2] = "1", "4085", "ITEM_CH_BLADE_12_C_RARE"
        item_row[9], item_row[10], item_row[11], item_row[12] = "3", "1", "6", "3"
        item_row[52], item_row[53], item_row[54] = "item\\china\\weapon\\blade_12.bsr", "item\\etc\\drop_ch_equip_rare.bsr", "item\\china\\weapon\\blade_12.ddj"

        skill_row = ["0"] * 66
        skill_row[0], skill_row[1], skill_row[3], skill_row[5], skill_row[61] = "1", "6", "SKILL_CH_SWORD_CHAIN_A_01", "SKILL_CH_SWORD_CHAIN_A", "skill\\china\\sword_chain_a.ddj"

        files = {
            "server_dep/silkroad/textdata/characterdata.txt": b"characterdata_5000.txt\n",
            "server_dep/silkroad/textdata/characterdata_5000.txt": ("\t".join(char_row) + "\n" + "\t".join(clone_row)).encode("cp949"),
            "server_dep/silkroad/textdata/itemdata.txt": b"itemdata_5000.txt\n",
            "server_dep/silkroad/textdata/itemdata_5000.txt": "\t".join(item_row).encode("cp949"),
            "server_dep/silkroad/textdata/itemrare.txt": b"ITEM_CH_BLADE_12_C_RARE\tsystem\\system_raretype_a_step3.efp\t130\tai_end\tnone\n",
            "server_dep/silkroad/textdata/skilldata_5000.txt": "\t".join(skill_row).encode("cp949"),
            "server_dep/silkroad/textdata/skilleffect.txt": b"#section\tskilleffectset\n-\tSKILL_CH_SWORD_CHAIN_A\tSHOT\t1\tFALSE\tNOR\tnone\t0\t0\t0\t0\t1\t0,0\tAT_ONE\tMOV_NONE\t0,0,0\tfalse\thiteffect\\\thit_1_cut_chain.efp\n",
        }
        cat = MediaCatalog(lambda p, _l: files[p.as_posix()])
        self.assertEqual(resolve_catalog_key(cat, "char-2112")["bsr"], "res/mob/karakoram/ishade.bsr")
        self.assertEqual(resolve_catalog_key(cat, "char-2112")["variant"], 1)
        blade = resolve_catalog_key(cat, "item-4085")
        self.assertEqual(blade["bsr"], "res/item/china/weapon/blade_12.bsr")
        self.assertEqual(blade["rare_efp"], "system/system_raretype_a_step3.efp")
        skill = resolve_catalog_key(cat, "skill-6")
        self.assertEqual(skill["icon"], "icon/skill/china/sword_chain_a.ddj")
        self.assertEqual(skill["efp_cast"], "hiteffect/hit_1_cut_chain.efp")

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
