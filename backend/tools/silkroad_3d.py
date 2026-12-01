"""Decode native Silkroad Online 3D terrain, dungeon, mesh, material, skeleton, animation and effect files."""

from __future__ import annotations

import base64
from dataclasses import dataclass
import math
from pathlib import Path, PurePosixPath
import re
from struct import Struct

from nav_binary import Cursor
from route_objects import client_path, read_index, read_text


MAP_M_SIGNATURE = b"JMXVMAPM1000"
MAP_T_SIGNATURE = b"JMXVMAPT1001"
MAP_O2_SIGNATURE = b"JMXVMAPO1001"
TILE2D_SIGNATURE = "JMXVTI2D1000"
BMS_SIGNATURE = b"JMXVBMS 0110"
BSR_SIGNATURE = b"JMXVRES 0109"
BMT_SIGNATURE = b"JMXVBMT 0102"
BSK_SIGNATURE = b"JMXVBSK 0101"
BAN_SIGNATURE = b"JMXVBAN 0102"
DDJ_SIGNATURE = b"JMXVDDJ 1000"

MAP_BLOCKS_PER_AXIS = 6
MAP_BLOCK_COUNT = MAP_BLOCKS_PER_AXIS * MAP_BLOCKS_PER_AXIS
MAP_BLOCK_VERTS_AXIS = 17
MAP_BLOCK_TILES_AXIS = 16
MAP_SECTOR_VERTS_AXIS = MAP_BLOCKS_PER_AXIS * MAP_BLOCK_TILES_AXIS + 1  # 97
MAP_SECTOR_TILES_AXIS = MAP_BLOCKS_PER_AXIS * MAP_BLOCK_TILES_AXIS  # 96
MAP_BLOCK_BYTES = 2575
MAP_SECTOR_SIZE = 1920.0

U8 = Struct("<B")
U16 = Struct("<H")
U32 = Struct("<I")
F32 = Struct("<f")
MAP_VERTEX = Struct("<fHB")
MAP_WATER = Struct("<BBf")
MAP_O2_RECORD = Struct("<IfffhfHHBBH")
BMS_HEADER = Struct("<12I")
BMS_VERTEX = Struct("<8f")
BMS_FACE = Struct("<HHH")
BMS_SKIN = Struct("<BBHH")
BMT_COLOR = Struct("<4f")
BSK_TRANSFORM = Struct("<4f3f")
BAN_QUAT = Struct("<4f")
BAN_VEC3 = Struct("<3f")

TILE2D_ROW = re.compile(r'\s*([0-9]+)\s+0x[0-9a-fA-F]{1,8}\s+"([^"]+)"\s+"([^"]+)"\s*')


def _finite(values) -> bool:
    return all(math.isfinite(v) for v in values)


def decode_tile2d_ifo(raw: bytes) -> dict[int, str]:
    """Parse Map.pk2/tile2d.ifo mapping tile texture index to normalized .ddj path."""
    lines = raw.decode("cp949", errors="replace").splitlines()
    if len(lines) < 2 or lines[0].strip() != TILE2D_SIGNATURE or not lines[1].strip().isdecimal():
        raise ValueError("unsupported tile2d.ifo signature")
    tiles: dict[int, str] = {}
    for line in lines[2:]:
        if not line.strip():
            continue
        match = TILE2D_ROW.fullmatch(line)
        if not match:
            parts = line.split('"')
            if len(parts) >= 4 and parts[0].strip().split()[0].isdecimal():
                idx = int(parts[0].strip().split()[0])
                tiles[idx] = client_path(parts[3]).as_posix()
            continue
        idx = int(match[1])
        tiles[idx] = client_path(match[3]).as_posix()
    return tiles


def decode_map_m(raw: bytes) -> dict:
    """Decode JMXVMAPM1000 outdoor sector heightmap, tile indices, brightness and water blocks."""
    expected_len = len(MAP_M_SIGNATURE) + MAP_BLOCK_COUNT * MAP_BLOCK_BYTES
    if len(raw) != expected_len or raw[:12] != MAP_M_SIGNATURE:
        raise ValueError("unsupported JMXVMAPM1000 terrain file")

    heights = [0.0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    textures = [0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    brightness = [255] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    water_blocks = []

    offset = len(MAP_M_SIGNATURE)
    for by in range(MAP_BLOCKS_PER_AXIS):
        for bx in range(MAP_BLOCKS_PER_AXIS):
            block_end = offset + MAP_BLOCK_BYTES
            cursor = Cursor(raw, offset)
            cursor.take(6)  # 6-byte native block label
            for vy in range(MAP_BLOCK_VERTS_AXIS):
                for vx in range(MAP_BLOCK_VERTS_AXIS):
                    h, tex, lum = cursor.read(MAP_VERTEX)
                    if not math.isfinite(h):
                        h = 0.0
                    gx = bx * MAP_BLOCK_TILES_AXIS + vx
                    gy = by * MAP_BLOCK_TILES_AXIS + vy
                    gi = gy * MAP_SECTOR_VERTS_AXIS + gx
                    heights[gi] = round(h, 3)
                    textures[gi] = tex & 0x03FF
                    brightness[gi] = lum
            water_type, wave_type, water_height = cursor.read(MAP_WATER)
            if water_type != 0 and math.isfinite(water_height):
                water_blocks.append({
                    "bx": bx,
                    "by": by,
                    "water_type": water_type,
                    "wave_type": wave_type,
                    "height": round(water_height, 3),
                })
            offset = block_end

    return {
        "signature": "JMXVMAPM1000",
        "grid_size": MAP_SECTOR_VERTS_AXIS,
        "sector_size": MAP_SECTOR_SIZE,
        "heights": heights,
        "textures": textures,
        "brightness": brightness,
        "water": water_blocks,
    }


def decode_map_t(raw: bytes) -> dict:
    """Decode JMXVMAPT1001 sector lightmap texture payload and per-tile lighting bytes."""
    if len(raw) < 28 or raw[:12] != MAP_T_SIGNATURE:
        raise ValueError("unsupported JMXVMAPT1001 terrain texture file")
    # Locate embedded JMXVDDJ header if present
    ddj_pos = raw.find(DDJ_SIGNATURE, 12)
    lightmap_ddj = None
    if ddj_pos != -1 and ddj_pos + 20 < len(raw):
        size_val = U32.unpack_from(raw, ddj_pos + 12)[0]
        if 20 <= size_val <= len(raw) - ddj_pos:
            lightmap_ddj = raw[ddj_pos : ddj_pos + size_val]
        else:
            # Remaining payload until the 9216-byte trailing tile light grid
            tail_start = max(ddj_pos + 20, len(raw) - 9216)
            lightmap_ddj = raw[ddj_pos:tail_start]
    return {
        "signature": "JMXVMAPT1001",
        "byte_length": len(raw),
        "lightmap_ddj": lightmap_ddj,
    }


def decode_map_o2(raw: bytes) -> list[dict]:
    """Decode JMXVMAPO1001 placed outdoor objects across the 6x6 sector blocks."""
    if len(raw) < 12 or raw[:12] != MAP_O2_SIGNATURE:
        raise ValueError("unsupported JMXVMAPO1001 object placement file")
    cursor = Cursor(raw, 12)
    placements: list[dict] = []
    seen_uids: set[int] = set()
    for _block in range(MAP_BLOCK_COUNT):
        if cursor.offset + 2 > len(raw):
            break
        (count,) = cursor.read(U16)
        if count > 4096 or cursor.offset + count * MAP_O2_RECORD.size > len(raw):
            raise ValueError("invalid JMXVMAPO1001 placement count")
        for _ in range(count):
            obj_id, x, height, y, _kind, yaw, uid, _unk, is_big, is_struct, _region = cursor.read(MAP_O2_RECORD)
            if not _finite((x, height, y, yaw)):
                continue
            if uid != 0 and uid in seen_uids:
                continue
            if uid != 0:
                seen_uids.add(uid)
            placements.append({
                "asset_id": obj_id,
                "uid": uid,
                "x": round(x, 3),
                "y": round(y, 3),
                "z": round(height, 3),
                "yaw": round(yaw, 4),
                "large": bool(is_big),
                "structure": bool(is_struct),
            })
    return placements


def decode_bms_render(raw: bytes) -> dict:
    """Decode JMXVBMS 0110 render mesh (positions, normals, UVs, indices, optional skin weights)."""
    if len(raw) < 12 + BMS_HEADER.size or raw[:12] != BMS_SIGNATURE:
        raise ValueError("unsupported JMXVBMS 0110 mesh signature")
    offsets = BMS_HEADER.unpack_from(raw, 12)
    vert_off, bone_off, face_off = offsets[0], offsets[1], offsets[2]
    cursor = Cursor(raw, 12 + BMS_HEADER.size)
    # 12 bytes of mesh flags/padding follow the 12 offset pointers before the mesh/material names
    if cursor.offset + 12 <= len(raw):
        sub_flags = U32.unpack_from(raw, cursor.offset)[0]
    else:
        sub_flags = 0
    mesh_name = ""
    material_name = ""
    if 60 <= vert_off <= len(raw):
        try:
            name_cur = Cursor(raw, 72)
            mesh_name = read_text(name_cur)
            material_name = read_text(name_cur)
        except ValueError:
            mesh_name = ""
            material_name = ""

    positions: list[float] = []
    normals: list[float] = []
    uvs: list[float] = []
    skin_indices: list[int] = []
    skin_weights: list[float] = []
    bones: list[str] = []
    indices: list[int] = []

    if bone_off and 60 <= bone_off < len(raw):
        bcur = Cursor(raw, bone_off)
        (bcount,) = bcur.read(U32)
        if bcount <= 256:
            bones = [read_text(bcur) for _ in range(bcount)]

    if vert_off and 60 <= vert_off < len(raw):
        vcur = Cursor(raw, vert_off)
        (vcount,) = vcur.read(U32)
        if vcount > 65535:
            raise ValueError("BMS vertex count exceeds bound")
        skinned = bool(bones)
        for _ in range(vcount):
            px, py, pz, nx, ny, nz, u, v = vcur.read(BMS_VERTEX)
            if not _finite((px, py, pz, nx, ny, nz, u, v)):
                px = py = pz = nx = ny = nz = u = v = 0.0
            positions.extend((round(px, 4), round(py, 4), round(pz, 4)))
            normals.extend((round(nx, 4), round(ny, 4), round(nz, 4)))
            uvs.extend((round(u, 4), round(v, 4)))
            if skinned:
                b0, b1, w0, w1 = vcur.read(BMS_SKIN)
                skin_indices.extend((b0, b1, 0, 0))
                total = max(1, w0 + w1)
                skin_weights.extend((round(w0 / total, 4), round(w1 / total, 4), 0.0, 0.0))
            else:
                # Static BMS vertices carry 12 extra bytes (morph/lightmap/reserved) in standard Silkroad files
                if vcur.offset + 12 <= len(raw) and (face_off == 0 or vcur.offset + 12 <= face_off):
                    vcur.take(12)

    if face_off and 60 <= face_off < len(raw):
        fcur = Cursor(raw, face_off)
        (fcount,) = fcur.read(U32)
        if fcount > 131072:
            raise ValueError("BMS face count exceeds bound")
        vtotal = len(positions) // 3
        for _ in range(fcount):
            a, b, c = fcur.read(BMS_FACE)
            if a < vtotal and b < vtotal and c < vtotal:
                indices.extend((a, b, c))

    out = {
        "format": "sroster-world3d-mesh",
        "version": 1,
        "name": mesh_name,
        "material": material_name,
        "flags": sub_flags,
        "positions": positions,
        "normals": normals,
        "uvs": uvs,
        "indices": indices,
    }
    if bones:
        out["bones"] = bones
        out["skin_indices"] = skin_indices
        out["skin_weights"] = skin_weights
    return out


def decode_bsr_render(raw: bytes) -> dict:
    """Decode JMXVRES 0109 resource manifest pointing to .bms, .bmt, .bsk and .ban assets."""
    if len(raw) < 52 or raw[:12] != BSR_SIGNATURE:
        raise ValueError("unsupported JMXVRES 0109 resource signature")
    offsets = Struct("<7I").unpack_from(raw, 12)
    mtrl_off, mesh_off, skel_off, anim_off = offsets[0], offsets[1], offsets[2], offsets[3]

    def read_path_list(offset: int) -> list[str]:
        if not offset or offset >= len(raw):
            return []
        cur = Cursor(raw, offset)
        (count,) = cur.read(U32)
        if count > 256:
            return []
        items = []
        for _ in range(count):
            text = read_text(cur)
            if text:
                items.append(client_path(text).as_posix())
        return items

    return {
        "format": "sroster-world3d-resource",
        "version": 1,
        "materials": read_path_list(mtrl_off),
        "meshes": read_path_list(mesh_off),
        "skeletons": read_path_list(skel_off),
        "animations": read_path_list(anim_off),
    }


def decode_bmt(raw: bytes) -> dict:
    """Decode JMXVBMT 0102 material set with RGBA properties and diffuse texture paths."""
    if len(raw) < 16 or raw[:12] != BMT_SIGNATURE:
        raise ValueError("unsupported JMXVBMT 0102 material signature")
    cur = Cursor(raw, 12)
    (count,) = cur.read(U32)
    if count > 256:
        raise ValueError("BMT material count exceeds bound")
    materials = []
    for _ in range(count):
        name = read_text(cur)
        diffuse = cur.read(BMT_COLOR)
        ambient = cur.read(BMT_COLOR)
        specular = cur.read(BMT_COLOR)
        emissive = cur.read(BMT_COLOR)
        (shininess,) = cur.read(F32)
        (flags,) = cur.read(U32)
        tex_raw = read_text(cur)
        tex_path = client_path(tex_raw).as_posix() if tex_raw else None
        materials.append({
            "name": name,
            "diffuse": [round(v, 4) for v in diffuse],
            "ambient": [round(v, 4) for v in ambient],
            "specular": [round(v, 4) for v in specular],
            "emissive": [round(v, 4) for v in emissive],
            "shininess": round(shininess, 3) if math.isfinite(shininess) else 0.0,
            "flags": flags,
            "texture": tex_path,
        })
    return {"format": "sroster-world3d-materials", "version": 1, "materials": materials}


def decode_bsk(raw: bytes) -> dict:
    """Decode JMXVBSK 0101 skeletal hierarchy and bind transforms."""
    if len(raw) < 16 or raw[:12] != BSK_SIGNATURE:
        raise ValueError("unsupported JMXVBSK 0101 skeleton signature")
    cur = Cursor(raw, 12)
    (count,) = cur.read(U32)
    if count > 256:
        raise ValueError("BSK bone count exceeds bound")
    bones = []
    for _ in range(count):
        (bone_type,) = cur.read(U8)
        name = read_text(cur)
        parent = read_text(cur)
        rqx, rqy, rqz, rqw, tx, ty, tz = cur.read(BSK_TRANSFORM)
        bones.append({
            "type": bone_type,
            "name": name,
            "parent": parent or None,
            "rotation": [round(v, 5) for v in (rqx, rqy, rqz, rqw)],
            "position": [round(v, 4) for v in (tx, ty, tz)],
        })
    return {"format": "sroster-world3d-skeleton", "version": 1, "bones": bones}


def decode_ban(raw: bytes) -> dict:
    """Decode JMXVBAN 0102 bone keyframe animation tracks."""
    if len(raw) < 24 or raw[:12] != BAN_SIGNATURE:
        raise ValueError("unsupported JMXVBAN 0102 animation signature")
    cur = Cursor(raw, 12)
    name = read_text(cur)
    (duration_ms,) = cur.read(U32)
    (fps,) = cur.read(U32)
    (bone_count,) = cur.read(U32)
    if bone_count > 256:
        raise ValueError("BAN bone track count exceeds bound")
    tracks = []
    for _ in range(bone_count):
        bone = read_text(cur)
        (key_count,) = cur.read(U32)
        if key_count > 2048:
            raise ValueError("BAN keyframe count exceeds bound")
        keys = []
        for _ in range(key_count):
            (frame_ms,) = cur.read(U32)
            rot = cur.read(BAN_QUAT)
            pos = cur.read(BAN_VEC3)
            keys.append({
                "t": frame_ms,
                "r": [round(v, 5) for v in rot],
                "p": [round(v, 4) for v in pos],
            })
        tracks.append({"bone": bone, "keys": keys})
    return {
        "format": "sroster-world3d-animation",
        "version": 1,
        "name": name,
        "duration_ms": duration_ms,
        "fps": fps or 30,
        "tracks": tracks,
    }


def decode_efp(raw: bytes) -> dict:
    """Extract normalized particle/mesh effect program metadata from Silkroad .efp files."""
    text = raw.decode("latin1", errors="ignore")
    textures = sorted({
        client_path(m.group(0)).as_posix()
        for m in re.finditer(r"[A-Za-z0-9_./\\-]+\.(?:ddj|dds|png|tga)", text, re.IGNORECASE)
    })[:32]
    meshes = sorted({
        client_path(m.group(0)).as_posix()
        for m in re.finditer(r"[A-Za-z0-9_./\\-]+\.bms", text, re.IGNORECASE)
    })[:16]
    return {
        "format": "sroster-world3d-effect",
        "version": 1,
        "byte_length": len(raw),
        "textures": textures,
        "meshes": meshes,
    }


def build_outdoor_region_bundle(
    region: int,
    *,
    map_m: dict | None = None,
    map_o2: list[dict] | None = None,
    tile_catalog: dict[int, str] | None = None,
    object_index: dict[int, PurePosixPath] | None = None,
    lightmap_key: str | None = None,
    navmesh_heights: list[float] | None = None,
) -> dict:
    """Assemble a compact outdoor 3D region bundle ready for Three.js consumption."""
    sx = region & 0xFF
    sy = (region >> 8) & 0xFF
    if map_m is not None:
        grid_size = map_m["grid_size"]
        heights = map_m["heights"]
        textures = map_m["textures"]
        brightness = map_m["brightness"]
        water = map_m["water"]
    elif navmesh_heights is not None:
        grid_size = MAP_SECTOR_VERTS_AXIS
        heights = [round(v, 3) for v in navmesh_heights]
        textures = []
        brightness = []
        water = []
    else:
        raise ValueError("outdoor region requires either .m terrain or .nvm heights")

    used_tiles = sorted({t for t in textures}) if textures else []
    tile_refs = {
        str(tid): tile_catalog[tid]
        for tid in used_tiles
        if tile_catalog and tid in tile_catalog
    }
    objects = []
    for item in map_o2 or ():
        entry = dict(item)
        if object_index and item["asset_id"] in object_index:
            entry["resource"] = object_index[item["asset_id"]].as_posix()
        objects.append(entry)

    return {
        "format": "sroster-world3d-region",
        "version": 1,
        "area": "outdoor",
        "region": region,
        "sector_x": sx,
        "sector_y": sy,
        "sector_size": MAP_SECTOR_SIZE,
        "grid_size": grid_size,
        "heights": heights,
        "textures": textures,
        "brightness": brightness,
        "tile_refs": tile_refs,
        "lightmap": lightmap_key,
        "water": water,
        "objects": objects,
    }


def build_cave_region_bundle(dungeon) -> dict:
    """Assemble a 3D dungeon/cave region bundle from a decoded route_dungeon.Dungeon."""
    lo, hi = dungeon.bounds
    rooms = []
    for idx, block in enumerate(dungeon.blocks):
        rooms.append({
            "index": idx,
            "asset": block.asset.as_posix(),
            "x": round(block.position[0], 3),
            "y": round(block.position[1], 3),
            "z": round(block.position[2], 3),
            "yaw": round(block.yaw, 4),
            "room": block.room,
            "floor": block.floor,
            "connected": list(block.connected),
            "objects": [
                {
                    "asset": obj.asset.as_posix(),
                    "x": round(obj.position[0], 3),
                    "y": round(obj.position[1], 3),
                    "z": round(obj.position[2], 3),
                    "rotation": [round(v, 4) for v in obj.rotation],
                    "scale": [round(v, 4) for v in obj.scale],
                }
                for obj in block.objects
            ],
        })
    return {
        "format": "sroster-world3d-region",
        "version": 1,
        "area": "cave",
        "region": dungeon.region,
        "bounds": {
            "min": [round(v, 3) for v in lo],
            "max": [round(v, 3) for v in hi],
        },
        "rooms": rooms,
    }


def encode_ddj_to_png_base64(raw: bytes, max_edge: int = 1024, max_bytes: int = 1024 * 1024) -> str:
    """Convert raw Silkroad .ddj bytes to a bounded base64 PNG string."""
    from client_textures import png_from_ddj_bytes

    png = png_from_ddj_bytes(raw, max_edge=max_edge, max_bytes=max_bytes, square=False)
    return base64.b64encode(png).decode("ascii")
