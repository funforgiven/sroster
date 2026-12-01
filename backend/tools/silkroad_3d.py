"""Decode native Silkroad Online 3D terrain, dungeon, mesh, material, skeleton, animation and effect files."""

from __future__ import annotations

import base64
from dataclasses import dataclass
from functools import lru_cache
import json
import math
from pathlib import Path, PurePosixPath
import re
from struct import Struct
from typing import Callable

from nav_binary import Cursor
from route_objects import MAX_ASSET_BYTES, client_path, decode_mesh, read_index, read_reference, read_text, reference_cursor


MAP_M_SIGNATURE = b"JMXVMAPM1000"
MAP_T_SIGNATURE = b"JMXVMAPT1001"
MAP_O2_SIGNATURE = b"JMXVMAPO1001"
TILE2D_SIGNATURE = "JMXV2DTI1001"
BMS_SIGNATURE = b"JMXVBMS 0110"
BSR_SIGNATURE = b"JMXVRES 0109"
BMT_SIGNATURE = b"JMXVBMT 0102"
BSK_SIGNATURE = b"JMXVBSK 0101"
BAN_SIGNATURE = b"JMXVBAN 0102"

MAP_BLOCKS_PER_AXIS = 6
MAP_BLOCK_COUNT = MAP_BLOCKS_PER_AXIS * MAP_BLOCKS_PER_AXIS
MAP_O2_GROUPS_PER_BLOCK = 4
MAP_BLOCK_VERTS_AXIS = 17
MAP_BLOCK_TILES_AXIS = 16
MAP_SECTOR_VERTS_AXIS = MAP_BLOCKS_PER_AXIS * MAP_BLOCK_TILES_AXIS + 1  # 97
MAP_SECTOR_TILES_AXIS = MAP_BLOCKS_PER_AXIS * MAP_BLOCK_TILES_AXIS  # 96
MAP_BLOCK_BYTES = 2575
MAP_SECTOR_SIZE = 1920.0
REGION_BUNDLE_BYTES = 4 * 1024 * 1024  # Axum's Region asset limit
SCENERY_MAX_RESOURCES = 256
SCENERY_SOURCE_BYTES = 3 * 1024 * 1024

U8 = Struct("<B")
U16 = Struct("<H")
U32 = Struct("<I")
F32 = Struct("<f")
MAP_VERTEX = Struct("<fHB")
MAP_WATER = Struct("<bBf")
MAP_T_TEXTURE = Struct("<II")
MAP_T_TEXTURE_2D = 3
MAP_O2_RECORD = Struct("<IfffhfHHBBH")
BMS_HEADER = Struct("<12I")
BMS_VERTEX = Struct("<8f")
BMS_FACE = Struct("<HHH")
BMS_SKIN = Struct("<BBHH")
BSR_SECTION_OFFSETS = Struct("<8I")
BSR_MESH_FLAGS = 44
BSR_MESH_METADATA = 1
CPD_SIGNATURE = b"JMXVCPD 0101"
BMT_COLOR = Struct("<4f")
BSK_TRANSFORM = Struct("<4f3f")
BAN_QUAT = Struct("<4f")
BAN_VEC3 = Struct("<3f")

TILE2D_ROW = re.compile(r'\s*([0-9]+)\s+0[xX][0-9a-fA-F]{1,8}\s+"[^"]*"\s+"([^"]+)".*')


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
        if not match or len(match[1]) > 5:
            continue
        idx = int(match[1])
        try:
            filename = client_path(match[2])
        except ValueError:
            continue
        if idx <= 0x03FF and len(filename.parts) == 1 and filename.suffix == ".ddj":
            tiles.setdefault(idx, (PurePosixPath("tile2d") / filename).as_posix())
    return tiles


def decode_map_m(raw: bytes) -> dict:
    """Decode JMXVMAPM1000 outdoor sector heightmap, tile indices, brightness and water blocks."""
    expected_len = len(MAP_M_SIGNATURE) + MAP_BLOCK_COUNT * MAP_BLOCK_BYTES
    if len(raw) != expected_len or raw[:12] != MAP_M_SIGNATURE:
        raise ValueError("unsupported JMXVMAPM1000 terrain file")

    heights = [0.0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    textures = [0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    texture_scales = [0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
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
                    texture_scales[gi] = tex >> 10
                    brightness[gi] = lum
            water_type, wave_type, water_height = cursor.read(MAP_WATER)
            if water_type >= 0 and math.isfinite(water_height):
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
        "texture_scales": texture_scales,
        "brightness": brightness,
        "water": water_blocks,
    }


def decode_map_t(raw: bytes) -> bytes:
    """Read the embedded DDS following the native per-tile shadow grid."""
    header_at = len(MAP_T_SIGNATURE) + MAP_SECTOR_TILES_AXIS ** 2
    if len(raw) < header_at + MAP_T_TEXTURE.size or raw[:12] != MAP_T_SIGNATURE:
        raise ValueError("unsupported JMXVMAPT1001 terrain texture file")
    length, kind = MAP_T_TEXTURE.unpack_from(raw, header_at)
    start = header_at + MAP_T_TEXTURE.size
    end = header_at + length
    if kind != MAP_T_TEXTURE_2D or not start + 128 <= end <= len(raw) or raw[start:start + 4] != b"DDS ":
        raise ValueError("invalid JMXVMAPT1001 lightmap payload")
    return raw[start:end]


def decode_map_o2(raw: bytes) -> list[dict]:
    """Read the four placement groups of each JMXVMAPO1001 sector block."""
    if len(raw) < 12 or raw[:12] != MAP_O2_SIGNATURE:
        raise ValueError("unsupported JMXVMAPO1001 object placement file")
    cursor = Cursor(raw, 12)
    placements: list[dict] = []
    seen: set[tuple[int, int, int]] = set()
    for _group in range(MAP_BLOCK_COUNT * MAP_O2_GROUPS_PER_BLOCK):
        (count,) = cursor.read(U16)
        if count > 4096 or cursor.offset + count * MAP_O2_RECORD.size > len(raw):
            raise ValueError("invalid JMXVMAPO1001 placement count")
        for _ in range(count):
            obj_id, x, height, y, _kind, yaw, uid, _unk, is_big, is_struct, region = cursor.read(MAP_O2_RECORD)
            if not _finite((x, height, y, yaw)):
                continue
            key = (region, uid, obj_id)
            if key in seen:
                continue
            seen.add(key)
            placements.append({
                "asset_id": obj_id,
                "uid": uid,
                "region": region,
                "x": round(x, 3),
                "y": round(y, 3),
                "z": round(height, 3),
                "yaw": round(yaw, 4),
                "large": bool(is_big),
                "structure": bool(is_struct),
            })
    if cursor.offset != len(raw):
        raise ValueError("unsupported JMXVMAPO1001 placement tail")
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


def _bsr_paths(raw: bytes, section: int, *, prefix: int = 0, suffix: int = 0) -> list[PurePosixPath]:
    if len(raw) < 72 or raw[:12] != BSR_SIGNATURE:
        raise ValueError("unsupported JMXVRES 0109 resource signature")
    offsets = BSR_SECTION_OFFSETS.unpack_from(raw, 12)
    offset = offsets[section]
    if not offset:
        return []
    end = min((other for other in offsets if other > offset), default=len(raw))
    if not 72 <= offset < end <= len(raw):
        raise ValueError("invalid BSR section bounds")
    cur = Cursor(memoryview(raw)[offset:end])
    (count,) = cur.read(U32)
    if count > 256:
        raise ValueError("BSR reference count exceeds bound")
    paths = []
    for _ in range(count):
        cur.take(prefix)
        text = read_text(cur)
        cur.take(suffix)
        if text:
            paths.append(client_path(text))
    return paths


def _bsr_meshes(raw: bytes) -> list[PurePosixPath]:
    if len(raw) < 72:
        raise ValueError("truncated BSR header")
    mesh_flags, = U32.unpack_from(raw, BSR_MESH_FLAGS)
    return _bsr_paths(raw, 1, suffix=4 if mesh_flags & BSR_MESH_METADATA else 0)


def decode_bsr_render(raw: bytes) -> dict:
    """Decode JMXVRES 0109 resource manifest pointing to .bms, .bmt, .bsk and .ban assets."""

    return {
        "format": "sroster-world3d-resource",
        "version": 1,
        "materials": [p.as_posix() for p in _bsr_paths(raw, 0, prefix=4)],
        "meshes": [p.as_posix() for p in _bsr_meshes(raw)],
        "skeletons": [p.as_posix() for p in _bsr_paths(raw, 2)],
        "animations": [p.as_posix() for p in _bsr_paths(raw, 3)],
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
        specular = cur.read(BMT_COLOR)
        ambient = cur.read(BMT_COLOR)
        emissive = cur.read(BMT_COLOR)
        (shininess,) = cur.read(F32)
        (flags,) = cur.read(U32)
        tex_raw = read_text(cur)
        cur.take(6)  # Texture parameter and two one-byte fields.
        is_absolute = bool(cur.take(1)[0])
        if flags & 0x2000:
            read_text(cur)  # Normal-map reference and texture flags.
            cur.take(4)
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
            "texture_absolute": is_absolute,
        })
    return {"format": "sroster-world3d-materials", "version": 1, "materials": materials}


def _static_scenery_mesh(raw: bytes) -> tuple[str, dict]:
    if len(raw) < 72 or raw[:12] not in (BMS_SIGNATURE, b"JMXVBMS 0109"):
        raise ValueError("unsupported scenery BMS signature")
    offsets = BMS_HEADER.unpack_from(raw, 12)
    vertices_at, groups_at, faces_at = offsets[:3]
    if not 72 <= vertices_at < groups_at < faces_at < len(raw):
        raise ValueError("invalid scenery BMS section bounds")
    names = Cursor(memoryview(raw)[:vertices_at], 72)
    read_text(names)
    material = read_text(names)

    groups = Cursor(memoryview(raw)[groups_at:faces_at])
    if groups.read(U32)[0] != 0:
        raise ValueError("skinned scenery mesh")
    flags, = U32.unpack_from(raw, 64)
    # Two vertex flags add data after the primary UV. Keep the primary UV for diffuse art.
    stride = (80 if flags & 0x800 else 44) + (8 if flags & 0x400 else 0)
    vertices = Cursor(memoryview(raw)[vertices_at:groups_at])
    count, = vertices.read(U32)
    if not 0 < count <= 65536:
        raise ValueError("invalid scenery BMS vertex count")
    vertex_data = vertices.take(count * stride)
    packed = bytearray()
    for at in range(0, len(vertex_data), stride):
        fields = vertex_data[at:at + BMS_VERTEX.size]
        if not _finite(BMS_VERTEX.unpack(fields)):
            raise ValueError("non-finite scenery vertex")
        packed.extend(fields)

    faces_end = min((offset for offset in offsets[:10] if offset > faces_at), default=len(raw))
    if faces_end > len(raw):
        raise ValueError("invalid scenery BMS face bounds")
    faces = Cursor(memoryview(raw)[faces_at:faces_end])
    face_count, = faces.read(U32)
    if not 0 < face_count <= 131072:
        raise ValueError("invalid scenery BMS face count")
    indices = faces.take(face_count * BMS_FACE.size)
    if any(max(face) >= count for face in BMS_FACE.iter_unpack(indices)):
        raise ValueError("invalid scenery BMS vertex index")
    return material.casefold(), {
        "vertices": base64.b64encode(packed).decode("ascii"),
        "indices": base64.b64encode(indices).decode("ascii"),
    }


def _scenery_resources(path: PurePosixPath, read_asset: Callable[[PurePosixPath, int], bytes]) -> list[PurePosixPath]:
    if path.suffix == ".bsr":
        return [path]
    if path.suffix != ".cpd":
        return []
    cur = reference_cursor(read_asset(path, SCENERY_SOURCE_BYTES), CPD_SIGNATURE, 16)
    if cur is None:
        return []
    count, = cur.read(U32)
    if count > 32:
        raise ValueError("CPD scenery reference count exceeds bound")
    return [p for p in (client_path(read_text(cur)) for _ in range(count)) if p.suffix == ".bsr"]


def _outdoor_scenery(bundle: dict, read_asset: Callable[[PurePosixPath, int], bytes]) -> dict:
    from client_textures import MAX_DDJ_BYTES

    def encoded_size(value):
        return len(json.dumps(value, separators=(",", ":")))

    models: dict[str, list[dict]] = {}
    textures: dict[str, str] = {}
    scenery = {"models": models, "textures": textures}
    remaining = REGION_BUNDLE_BYTES - encoded_size(bundle) - 128
    refs = dict.fromkeys(
        item["resource"] for item in sorted(bundle["objects"], key=lambda p: (not p["structure"], not p["large"]))
        if "resource" in item
    )
    @lru_cache(maxsize=16)
    def decoded_mesh(path):
        return _static_scenery_mesh(read_asset(path, SCENERY_SOURCE_BYTES))

    @lru_cache(maxsize=16)
    def decoded_materials(path):
        return decode_bmt(read_asset(path, SCENERY_SOURCE_BYTES))["materials"]

    tried_textures: set[str] = set()
    for resource in list(refs)[:SCENERY_MAX_RESOURCES]:
        if remaining <= 0:
            break
        parts = []
        size = encoded_size(resource) + 8
        try:
            for path in _scenery_resources(PurePosixPath(resource), read_asset):
                raw = read_asset(path, SCENERY_SOURCE_BYTES)
                meshes = _bsr_meshes(raw)
                materials = {}
                for mat_path in _bsr_paths(raw, 0, prefix=4):
                    if mat_path.suffix != ".bmt":
                        continue
                    try:
                        entries = decoded_materials(mat_path)
                    except (OSError, ValueError):
                        continue
                    for material in entries:
                        materials.setdefault(material["name"].casefold(), (mat_path, material))
                for mesh_path in dict.fromkeys(meshes):
                    if mesh_path.suffix != ".bms":
                        continue
                    try:
                        material_name, fields = decoded_mesh(mesh_path)
                    except (OSError, ValueError):
                        continue
                    part = dict(fields)
                    if material_name in materials:
                        mat_path, material = materials[material_name]
                        color = material["diffuse"][:3]
                        if _finite(color):
                            part["diffuse"] = [max(0.0, min(1.0, value)) for value in color]
                        if material["texture"]:
                            texture = PurePosixPath(material["texture"])
                            if texture.suffix == ".ddj":
                                part["texture"] = (texture if material["texture_absolute"] else mat_path.parent / texture).as_posix()
                    size += encoded_size(part) + 1
                    if size > remaining:
                        raise ValueError("scenery model exceeds remaining region budget")
                    parts.append(part)
        except (OSError, ValueError):
            continue
        if parts:
            models[resource] = parts
            remaining -= size

    # The same DDJ is shared by all referencing placed models. Geometry takes priority in the byte budget.
    for parts in models.values():
        for part in parts:
            key = part.get("texture")
            if key is None or key in tried_textures or remaining <= 0:
                continue
            tried_textures.add(key)
            try:
                raw_texture = read_asset(PurePosixPath(key), MAX_DDJ_BYTES)
                png = encode_ddj_to_png_base64(raw_texture, max_edge=1024, max_bytes=128 * 1024)
            except (OSError, ValueError):
                continue
            size = encoded_size({key: png})
            if size <= remaining:
                textures[key] = png
                remaining -= size
    return scenery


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
    read_scenery_asset: Callable[[PurePosixPath, int], bytes] | None = None,
    read_map_asset: Callable[[PurePosixPath, int], bytes] | None = None,
    lightmap_dds: bytes | None = None,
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

    bundle = {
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
        "terrain": {},
    }
    if map_m is not None:
        bundle["terrain"]["texture_scales"] = map_m["texture_scales"]
        if read_map_asset is not None and tile_refs:
            from world3d_terrain import bake_surface

            surface = bake_surface(grid_size, textures, tile_refs, read_map_asset, lightmap_dds)
            if surface is not None:
                bundle["terrain"]["surface"] = surface
    if read_scenery_asset is not None and map_o2 is not None:
        bundle["scenery"] = _outdoor_scenery(bundle, read_scenery_asset)
    return bundle


def _cave_walk_meshes(bundle: dict, read_asset: Callable[[PurePosixPath, int], bytes]) -> dict:
    meshes = {}
    position = Struct("<3f")
    remaining = REGION_BUNDLE_BYTES - len(json.dumps(bundle, separators=(",", ":"))) - 128
    references = dict.fromkeys(room["asset"] for room in bundle["rooms"])
    for resource in references:
        if remaining <= 0:
            break
        try:
            raw = read_asset(PurePosixPath(resource), MAX_ASSET_BYTES)
            path = read_reference(raw, BSR_SIGNATURE, 40)
            if path is None or path.suffix != ".bms":
                continue
            mesh = decode_mesh(read_asset(path, MAX_ASSET_BYTES))
        except (OSError, ValueError):
            continue
        if mesh is None:
            continue
        walkable = [triangle.vertices for triangle in mesh.triangles if triangle.flags == 0]
        if not walkable:
            continue
        used = sorted({index for triangle in walkable for index in triangle})
        compact = {index: packed for packed, index in enumerate(used)}
        vertices = b"".join(position.pack(*mesh.vertices[index]) for index in used)
        indices = b"".join(BMS_FACE.pack(*(compact[index] for index in triangle)) for triangle in walkable)
        packed = {"vertices": base64.b64encode(vertices).decode("ascii"), "indices": base64.b64encode(indices).decode("ascii")}
        size = len(json.dumps({resource: packed}, separators=(",", ":")))
        if size <= remaining:
            meshes[resource] = packed
            remaining -= size
    return meshes


def build_cave_region_bundle(dungeon, *, read_asset: Callable[[PurePosixPath, int], bytes] | None = None) -> dict:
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
            "visible": list(block.visible),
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
    bundle = {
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
    if read_asset is not None:
        bundle["walk_meshes"] = _cave_walk_meshes(bundle, read_asset)
    return bundle


def encode_ddj_to_png_base64(raw: bytes, max_edge: int = 1024, max_bytes: int = 1024 * 1024) -> str:
    """Convert raw Silkroad .ddj bytes to a bounded base64 PNG string."""
    from client_textures import png_from_ddj_bytes

    png = png_from_ddj_bytes(raw, max_edge=max_edge, max_bytes=max_bytes, square=False)
    return base64.b64encode(png).decode("ascii")
