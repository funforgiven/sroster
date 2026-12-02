"""Decode native Silkroad Online 3D terrain, dungeon, mesh, material, skeleton, animation, environment and effect files."""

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
BMS_SIGNATURE_0109 = b"JMXVBMS 0109"
BSR_SIGNATURE = b"JMXVRES 0109"
BMT_SIGNATURE = b"JMXVBMT 0102"
BSK_SIGNATURE = b"JMXVBSK 0101"
BAN_SIGNATURE = b"JMXVBAN 0102"
CPD_SIGNATURE = b"JMXVCPD 0101"
DOF_SIGNATURE = b"JMXVDOF 0101"
ENV_SIGNATURE = b"JMXVENVI1003"
EFP_PREFIX = b"JMXVEFF "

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
MODEL_KIT_MAX_BYTES = 2 * 1024 * 1024  # Axum's Mesh asset limit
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
BMS_UV2 = Struct("<2f")
BMS_FACE = Struct("<HHH")
BMS_SKIN = Struct("<BHBH")
BMS_BBOX = Struct("<6f")
BSR_SECTION_OFFSETS = Struct("<8I")
BSR_MESH_FLAGS = 44
BSR_MESH_METADATA = 1
BSR_TYPE_HDR = Struct("<HH")
BSR_ANIM_HDR = Struct("<3I")
BSR_ANIM_CFG = Struct("<3I")
BSR_ANIM_SPEED = Struct("<IfIIff")
BMT_COLOR = Struct("<4f")
BMT_TEX_TAIL = Struct("<fBBB")
BSK_TRANSFORM = Struct("<4f3f")
BAN_HEADER = Struct("<4I")
BAN_KEY = Struct("<4f3f")
DOF_OFFSETS = Struct("<8I")
DOF_PLACEMENT = Struct("<I4fI6f")
DOF_FOG = Struct("<IIfff")
DOF_DECO = Struct("<9fI")
DOF_LIGHT = Struct("<15f")

TILE2D_ROW = re.compile(r'\s*([0-9]+)\s+0[xX][0-9a-fA-F]{1,8}\s+"[^"]*"\s+"([^"]+)".*')

# BMT render-state flags observed in real Joymax/Legion archives:
# 0x0001 = alpha cutout (D3DRS_ALPHATESTENABLE — used on hair, greaves, blades, shields, foliage)
# 0x0002 = alpha blend (D3DRS_ALPHABLENDENABLE — translucent overlays)
# 0x0200 = double-sided (D3DCULL_NONE)
BMT_FLAG_ALPHA_TEST = 0x0001
BMT_FLAG_ALPHA_BLEND = 0x0002
BMT_FLAG_DOUBLE_SIDED = 0x0200
BMT_FLAG_NORMAL_MAP = 0x2000

# BSR Section 5 anim_type_id mapping observed on real character & monster BSRs
ANIM_TYPE_NAMES = {
    0: "idle",
    1: "walk",
    2: "attack",
    3: "damage",
    5: "attack2",
    6: "combat_idle",
    7: "run",
    9: "damage2",
    26: "skill1",
    27: "skill2",
    28: "cast",
    62: "die",
}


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
    """Decode JMXVMAPM1000 outdoor sector heightmap, tile indices, brightness, env IDs and water blocks."""
    expected_len = len(MAP_M_SIGNATURE) + MAP_BLOCK_COUNT * MAP_BLOCK_BYTES
    if len(raw) < expected_len or raw[:12] != MAP_M_SIGNATURE:
        raise ValueError("unsupported JMXVMAPM1000 terrain file")

    heights = [0.0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    textures = [0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    texture_scales = [0] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    brightness = [255] * (MAP_SECTOR_VERTS_AXIS * MAP_SECTOR_VERTS_AXIS)
    water_blocks = []
    env_ids: list[int] = []

    offset = len(MAP_M_SIGNATURE)
    for by in range(MAP_BLOCKS_PER_AXIS):
        for bx in range(MAP_BLOCKS_PER_AXIS):
            block_end = offset + MAP_BLOCK_BYTES
            cursor = Cursor(raw, offset)
            _block_flag = cursor.read(U32)[0]
            env_id = cursor.read(U16)[0]
            env_ids.append(env_id)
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
                    texture_scales[gi] = (tex >> 10) & 0x3F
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

    # Most common non-zero environment profile ID in this sector (from JMXVMAPM block header)
    dominant_env = max(set(env_ids), key=env_ids.count) if env_ids else 0
    return {
        "signature": "JMXVMAPM1000",
        "grid_size": MAP_SECTOR_VERTS_AXIS,
        "sector_size": MAP_SECTOR_SIZE,
        "heights": heights,
        "textures": textures,
        "texture_scales": texture_scales,
        "brightness": brightness,
        "water": water_blocks,
        "env_id": dominant_env,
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
    """Decode JMXVBMS 0110/0109 render mesh (static, skinned with <BHBH> weights, and 0x400 lightmapped)."""
    if len(raw) < 72 or raw[:12] not in (BMS_SIGNATURE, BMS_SIGNATURE_0109):
        raise ValueError("unsupported JMXVBMS mesh signature")
    offsets = BMS_HEADER.unpack_from(raw, 12)
    vert_off, bone_off, face_off = offsets[0], offsets[1], offsets[2]
    bbox_off = offsets[5]
    sub_flags = U32.unpack_from(raw, 60)[0]
    vert_flags = U32.unpack_from(raw, 64)[0]
    has_lightmap = bool(vert_flags & 0x400)
    stride = (80 if (vert_flags & 0x800) else 44) + (8 if has_lightmap else 0)

    mesh_name = ""
    material_name = ""
    if 72 <= vert_off <= len(raw):
        try:
            name_cur = Cursor(memoryview(raw)[:vert_off], 72)
            mesh_name = read_text(name_cur)
            material_name = read_text(name_cur)
        except ValueError:
            mesh_name = ""
            material_name = ""

    packed_verts = bytearray()
    packed_uv2 = bytearray()
    lightmap_path: str | None = None
    vcount = 0

    if vert_off and 72 <= vert_off < len(raw):
        vert_end = min((o for o in offsets[:10] if o > vert_off), default=len(raw))
        vcur = Cursor(memoryview(raw)[:vert_end], vert_off)
        (vcount,) = vcur.read(U32)
        if vcount > 65535:
            raise ValueError("BMS vertex count exceeds bound")
        vertex_bytes = bytes(vcur.take(vcount * stride))
        for at in range(0, len(vertex_bytes), stride):
            fields = vertex_bytes[at:at + BMS_VERTEX.size]
            if not _finite(BMS_VERTEX.unpack(fields)):
                fields = BMS_VERTEX.pack(0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0)
            packed_verts.extend(fields)
            if has_lightmap:
                uv2 = vertex_bytes[at + BMS_VERTEX.size:at + BMS_VERTEX.size + BMS_UV2.size]
                if not _finite(BMS_UV2.unpack(uv2)):
                    uv2 = BMS_UV2.pack(0.0, 0.0)
                packed_uv2.extend(uv2)
        if has_lightmap and vcur.offset + 4 <= vert_end:
            try:
                lm_raw = read_text(vcur)
                if lm_raw:
                    lightmap_path = client_path(lm_raw).as_posix()
            except ValueError:
                lightmap_path = None

    bones: list[str] = []
    packed_skin: bytes | None = None
    if bone_off and 72 <= bone_off < len(raw):
        bone_end = min((o for o in offsets[:10] if o > bone_off), default=len(raw))
        bcur = Cursor(memoryview(raw)[:bone_end], bone_off)
        (bcount,) = bcur.read(U32)
        if bcount > 256:
            raise ValueError("BMS bone count exceeds bound")
        if bcount > 0:
            bones = [read_text(bcur) for _ in range(bcount)]
            skin_bytes_needed = vcount * BMS_SKIN.size
            if bcur.offset + skin_bytes_needed <= bone_end:
                skin_raw = bytes(bcur.take(skin_bytes_needed))
                # Validate bone indices (255 = unused slot)
                valid_skin = bytearray()
                for b0, w0, b1, w1 in BMS_SKIN.iter_unpack(skin_raw):
                    sb0 = b0 if b0 < bcount else 0
                    sb1 = b1 if b1 < bcount else 255
                    sw1 = w1 if sb1 != 255 else 0
                    valid_skin.extend(BMS_SKIN.pack(sb0, w0, sb1, sw1))
                packed_skin = bytes(valid_skin)

    packed_indices = b""
    fcount = 0
    if face_off and 72 <= face_off < len(raw):
        face_end = min((o for o in offsets[:10] if o > face_off), default=len(raw))
        fcur = Cursor(memoryview(raw)[:face_end], face_off)
        (fcount,) = fcur.read(U32)
        if fcount > 131072:
            raise ValueError("BMS face count exceeds bound")
        raw_indices = bytes(fcur.take(fcount * BMS_FACE.size))
        if vcount > 0 and any(max(face) >= vcount for face in BMS_FACE.iter_unpack(raw_indices)):
            raise ValueError("BMS face vertex index out of bounds")
        packed_indices = raw_indices

    bbox = None
    if bbox_off and 72 <= bbox_off and bbox_off + BMS_BBOX.size <= len(raw):
        vals = BMS_BBOX.unpack_from(raw, bbox_off)
        if _finite(vals):
            bbox = [round(v, 4) for v in vals]

    out: dict = {
        "format": "sroster-world3d-mesh",
        "version": 2,
        "name": mesh_name,
        "material": material_name,
        "flags": sub_flags,
        "vertex_flags": vert_flags,
        "vertex_count": vcount,
        "face_count": fcount,
        "vertices": base64.b64encode(packed_verts).decode("ascii"),
        "indices": base64.b64encode(packed_indices).decode("ascii"),
    }
    if bbox is not None:
        out["bbox"] = bbox
    if has_lightmap and packed_uv2:
        out["uv2"] = base64.b64encode(packed_uv2).decode("ascii")
        if lightmap_path:
            out["lightmap"] = lightmap_path
    if bones and packed_skin is not None:
        out["bones"] = bones
        out["skin"] = base64.b64encode(packed_skin).decode("ascii")
    return out


def _bsr_section_bounds(raw: bytes, offsets: tuple[int, ...], section: int) -> tuple[int, int] | None:
    offset = offsets[section]
    if not offset:
        return None
    end = min((other for other in offsets if other > offset), default=len(raw))
    if not 72 <= offset < end <= len(raw):
        raise ValueError("invalid BSR section bounds")
    return offset, end


def _bsr_paths(raw: bytes, section: int, *, prefix: int = 0, suffix: int = 0, header_skip: int = 0) -> list[PurePosixPath]:
    if len(raw) < 72 or raw[:12] != BSR_SIGNATURE:
        raise ValueError("unsupported JMXVRES 0109 resource signature")
    offsets = BSR_SECTION_OFFSETS.unpack_from(raw, 12)
    bounds = _bsr_section_bounds(raw, offsets, section)
    if bounds is None:
        return []
    offset, end = bounds
    cur = Cursor(memoryview(raw)[offset:end])
    if header_skip:
        if cur.offset + header_skip > len(cur.raw):
            return []
        cur.take(header_skip)
    (count,) = cur.read(U32)
    if count > 1024:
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
    """Decode JMXVRES 0109 resource manifest including materials, meshes, skeleton+attach_bone, animations and anim_groups."""
    if len(raw) < 72 or raw[:12] != BSR_SIGNATURE:
        raise ValueError("unsupported JMXVRES 0109 resource signature")
    offsets = BSR_SECTION_OFFSETS.unpack_from(raw, 12)
    type1, type2 = BSR_TYPE_HDR.unpack_from(raw, 64)

    # Section 0: material variants (variant_id, path)
    material_variants: list[dict] = []
    materials: list[str] = []
    b0 = _bsr_section_bounds(raw, offsets, 0)
    if b0 is not None:
        c0 = Cursor(memoryview(raw)[b0[0]:b0[1]])
        (mcnt,) = c0.read(U32)
        if mcnt <= 256:
            for _ in range(mcnt):
                (variant,) = c0.read(U32)
                text = read_text(c0)
                if text:
                    p = client_path(text).as_posix()
                    materials.append(p)
                    material_variants.append({"variant": variant, "path": p})

    meshes = [p.as_posix() for p in _bsr_meshes(raw)]

    # Section 2: skeleton paths + optional attach_bone name
    skeletons: list[str] = []
    attach_bone: str | None = None
    b2 = _bsr_section_bounds(raw, offsets, 2)
    if b2 is not None:
        c2 = Cursor(memoryview(raw)[b2[0]:b2[1]])
        (scnt,) = c2.read(U32)
        if scnt <= 16:
            for _ in range(scnt):
                text = read_text(c2)
                if text:
                    skeletons.append(client_path(text).as_posix())
            if c2.offset + 4 <= len(c2.raw):
                try:
                    bone_txt = read_text(c2)
                    if bone_txt:
                        attach_bone = bone_txt
                except ValueError:
                    attach_bone = None

    # Section 3: animations (8-byte header: u32 version=0x1000, u32 unk=0, then u32 count)
    animations: list[str] = []
    b3 = _bsr_section_bounds(raw, offsets, 3)
    if b3 is not None and b3[1] - b3[0] >= 12:
        c3 = Cursor(memoryview(raw)[b3[0]:b3[1]])
        _ver, _unk, acnt = c3.read(BSR_ANIM_HDR)
        if acnt <= 1024:
            for _ in range(acnt):
                text = read_text(c3)
                if text:
                    try:
                        animations.append(client_path(text).as_posix())
                    except ValueError:
                        animations.append("")
                else:
                    animations.append("")

    # Section 5: animation config groups (maps part name + anim_type_id -> animation index)
    anim_groups: dict[str, dict[str, str]] = {}
    b5 = _bsr_section_bounds(raw, offsets, 5)
    if b5 is not None and animations:
        try:
            c5 = Cursor(memoryview(raw)[b5[0]:b5[1]])
            (pcnt,) = c5.read(U32)
            if pcnt <= 64:
                for _ in range(pcnt):
                    part_name = read_text(c5).strip().lower() or "default"
                    (ccnt,) = c5.read(U32)
                    if ccnt > 512:
                        break
                    mapping: dict[str, str] = {}
                    for _ in range(ccnt):
                        atype, aidx, ecnt = c5.read(BSR_ANIM_CFG)
                        if ecnt > 64:
                            raise ValueError("BSR anim event count exceeds bound")
                        c5.take(ecnt * 16)
                        c5.take(BSR_ANIM_SPEED.size)
                        if aidx < len(animations) and animations[aidx]:
                            state = ANIM_TYPE_NAMES.get(atype)
                            if state and state not in mapping:
                                mapping[state] = animations[aidx]
                    if mapping:
                        anim_groups[part_name] = mapping
        except ValueError:
            pass

    # Section 7: collision mesh & bounding box
    bbox = None
    b7 = _bsr_section_bounds(raw, offsets, 7)
    if b7 is not None:
        try:
            c7 = Cursor(memoryview(raw)[b7[0]:b7[1]])
            read_text(c7)
            if c7.offset + BMS_BBOX.size <= len(c7.raw):
                vals = c7.read(BMS_BBOX)
                if _finite(vals):
                    bbox = [round(v, 4) for v in vals]
        except ValueError:
            bbox = None

    out = {
        "format": "sroster-world3d-resource",
        "version": 2,
        "type1": type1,
        "type2": type2,
        "materials": materials,
        "material_variants": material_variants,
        "meshes": meshes,
        "skeletons": skeletons,
        "animations": [a for a in animations if a],
        "anim_groups": anim_groups,
    }
    if attach_bone:
        out["attach_bone"] = attach_bone
    if bbox is not None:
        out["bbox"] = bbox
    return out


def decode_bmt(raw: bytes) -> dict:
    """Decode JMXVBMT 0102 material set with RGBA properties, render flags and diffuse/normal texture paths."""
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
        absorb, flag1, flag2, is_abs_byte = cur.read(BMT_TEX_TAIL)
        is_absolute = bool(is_abs_byte)
        normal_path = None
        if flags & BMT_FLAG_NORMAL_MAP:
            norm_raw = read_text(cur)
            cur.take(4)
            if norm_raw:
                try:
                    normal_path = client_path(norm_raw).as_posix()
                except ValueError:
                    normal_path = None
        tex_path = None
        if tex_raw:
            try:
                tex_path = client_path(tex_raw).as_posix()
            except ValueError:
                tex_path = None
        materials.append({
            "name": name,
            "diffuse": [round(v, 4) for v in diffuse],
            "ambient": [round(v, 4) for v in ambient],
            "specular": [round(v, 4) for v in specular],
            "emissive": [round(v, 4) for v in emissive],
            "shininess": round(shininess, 3) if math.isfinite(shininess) else 0.0,
            "flags": flags,
            "double_sided": bool(flags & BMT_FLAG_DOUBLE_SIDED),
            "alpha_blend": bool(flags & BMT_FLAG_ALPHA_BLEND),
            "alpha_test": bool(flags & BMT_FLAG_ALPHA_TEST),
            "absorb": round(absorb, 3) if math.isfinite(absorb) else 1.0,
            "blend_hint": (flag1 << 8) | flag2,
            "texture": tex_path,
            "texture_absolute": is_absolute,
            "normal_map": normal_path,
        })
    return {"format": "sroster-world3d-materials", "version": 2, "materials": materials}


def _static_scenery_mesh(raw: bytes) -> tuple[str, dict]:
    if len(raw) < 72 or raw[:12] not in (BMS_SIGNATURE, BMS_SIGNATURE_0109):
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
    has_lightmap = bool(flags & 0x400)
    stride = (80 if flags & 0x800 else 44) + (8 if has_lightmap else 0)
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


def _resolve_bmt_texture(mat_path: PurePosixPath, material: dict) -> str | None:
    tex = material.get("texture")
    if not tex:
        return None
    tp = PurePosixPath(tex)
    if tp.suffix != ".ddj":
        return None
    return (tp if material.get("texture_absolute") else mat_path.parent / tp).as_posix()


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
                        tex_key = _resolve_bmt_texture(mat_path, material)
                        if tex_key:
                            part["texture"] = tex_key
                        if material.get("alpha_blend"):
                            part["alpha_blend"] = True
                        if material.get("double_sided"):
                            part["double_sided"] = True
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
    """Decode JMXVBSK 0101 skeletal hierarchy with local (to_parent), model (to_origin) and inverse-bind (to_local) transforms."""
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
        to_parent = cur.read(BSK_TRANSFORM)
        to_origin = cur.read(BSK_TRANSFORM)
        to_local = cur.read(BSK_TRANSFORM)
        (child_count,) = cur.read(U32)
        if child_count > 128:
            raise ValueError("BSK child bone count exceeds bound")
        children = [read_text(cur) for _ in range(child_count)]
        bones.append({
            "type": bone_type,
            "name": name,
            "parent": parent or None,
            "rotation": [round(v, 5) for v in to_parent[:4]],
            "position": [round(v, 4) for v in to_parent[4:]],
            "origin_rotation": [round(v, 5) for v in to_origin[:4]],
            "origin_position": [round(v, 4) for v in to_origin[4:]],
            "inv_rotation": [round(v, 5) for v in to_local[:4]],
            "inv_position": [round(v, 4) for v in to_local[4:]],
            "children": children,
        })
    return {"format": "sroster-world3d-skeleton", "version": 2, "bones": bones}


def decode_ban(raw: bytes) -> dict:
    """Decode JMXVBAN 0102 bone keyframe animation tracks (exact verified Joymax binary layout)."""
    if len(raw) < 32 or raw[:12] != BAN_SIGNATURE:
        raise ValueError("unsupported JMXVBAN 0102 animation signature")
    cur = Cursor(raw, 12)
    cur.take(8)  # Two reserved u32 header fields
    name = read_text(cur)
    duration_ms, fps, _unk, kf_count = cur.read(BAN_HEADER)
    if kf_count > 4096:
        raise ValueError("BAN keyframe timestamp count exceeds bound")
    times = [t for (t,) in cur.array(U32, kf_count)]
    (bone_count,) = cur.read(U32)
    if bone_count > 256:
        raise ValueError("BAN bone track count exceeds bound")
    tracks = []
    for _ in range(bone_count):
        bone = read_text(cur)
        (key_count,) = cur.read(U32)
        if key_count > 4096:
            raise ValueError("BAN bone keyframe count exceeds bound")
        key_bytes = bytes(cur.take(key_count * BAN_KEY.size))
        tracks.append({
            "bone": bone,
            "count": key_count,
            "keys": base64.b64encode(key_bytes).decode("ascii"),
        })
    return {
        "format": "sroster-world3d-animation",
        "version": 2,
        "name": name,
        "duration_ms": duration_ms,
        "fps": fps or 30,
        "times": times,
        "tracks": tracks,
    }


def _curate_animations(bsr_info: dict) -> dict[str, dict[str, str]]:
    """Return a compact map of {stance -> {state -> .ban path}} from Section 5 plus filename heuristics."""
    curated: dict[str, dict[str, str]] = {}
    for stance, mapping in (bsr_info.get("anim_groups") or {}).items():
        if mapping:
            curated[stance] = dict(mapping)
    # Fill any missing basic states on "default" from animation filenames
    all_anims = bsr_info.get("animations") or []
    if all_anims and not curated:
        default_map: dict[str, str] = {}
        for path in all_anims:
            low = PurePosixPath(path).stem.lower()
            if "stand" in low and "idle" not in default_map:
                default_map["idle"] = path
            elif "walk" in low and "walk" not in default_map:
                default_map["walk"] = path
            elif "run" in low and "run" not in default_map:
                default_map["run"] = path
            elif ("attack" in low or "base" in low) and "attack" not in default_map:
                default_map["attack"] = path
            elif ("skill" in low or "cast" in low) and "cast" not in default_map:
                default_map["cast"] = path
            elif ("die" in low or "down" in low) and "die" not in default_map:
                default_map["die"] = path
        if not default_map and all_anims:
            default_map["idle"] = all_anims[0]
        if default_map:
            curated["default"] = default_map
    return curated


def build_model_kit(
    path: PurePosixPath,
    read_asset: Callable[[PurePosixPath, int], bytes],
    *,
    variant: int = 0,
) -> dict:
    """Resolve a .bsr or .cpd into a single self-contained sroster-world3d-model JSON for Three.js."""
    bsr_paths = _scenery_resources(path, read_asset)
    if not bsr_paths:
        raise ValueError(f"no BSR resources found for {path.as_posix()}")

    parts: list[dict] = []
    skeleton_key: str | None = None
    skeleton: dict | None = None
    attach_bone: str | None = None
    weapon_trail: list[list[float]] | None = None
    animations: dict[str, dict[str, str]] = {}
    type1 = 0
    bbox = None

    for bsr_path in bsr_paths:
        raw_bsr = read_asset(bsr_path, SCENERY_SOURCE_BYTES)
        bsr = decode_bsr_render(raw_bsr)
        type1 = bsr.get("type1", type1)
        if bbox is None and bsr.get("bbox"):
            bbox = bsr["bbox"]
        if not attach_bone and bsr.get("attach_bone"):
            attach_bone = bsr["attach_bone"]
        if not animations:
            animations = _curate_animations(bsr)
        if skeleton is None and bsr.get("skeletons"):
            sk_path = PurePosixPath(bsr["skeletons"][0])
            skeleton_key = sk_path.as_posix()
            try:
                sk_raw = read_asset(sk_path, 2 * 1024 * 1024)
                skeleton = decode_bsk(sk_raw)
                # Extract weapon blade glow endpoints (ai_start -> ai_end) if present
                by_name = {b["name"].lower(): b for b in skeleton["bones"]}
                if "ai_start" in by_name and "ai_end" in by_name:
                    weapon_trail = [
                        by_name["ai_start"]["origin_position"],
                        by_name["ai_end"]["origin_position"],
                    ]
            except (OSError, ValueError):
                skeleton = None

        # Choose material BMT matching requested variant (e.g. 0=normal, 1=clone, 2=champion), fallback to 0
        variants = bsr.get("material_variants") or []
        ordered_mats = sorted(variants, key=lambda item: (item["variant"] != variant, item["variant"]))
        materials: dict[str, tuple[PurePosixPath, dict]] = {}
        for item in ordered_mats:
            mat_path = PurePosixPath(item["path"])
            if mat_path.suffix != ".bmt":
                continue
            try:
                decoded_mats = decode_bmt(read_asset(mat_path, SCENERY_SOURCE_BYTES))["materials"]
            except (OSError, ValueError):
                continue
            for mat in decoded_mats:
                materials.setdefault(mat["name"].casefold(), (mat_path, mat))

        for mesh_str in dict.fromkeys(bsr.get("meshes") or []):
            mesh_path = PurePosixPath(mesh_str)
            if mesh_path.suffix != ".bms":
                continue
            try:
                mesh = decode_bms_render(read_asset(mesh_path, SCENERY_SOURCE_BYTES))
            except (OSError, ValueError):
                continue
            if mesh["vertex_count"] == 0 or mesh["face_count"] == 0:
                continue
            mat_key = mesh["material"].casefold()
            part: dict = {
                "name": mesh["name"],
                "material": mesh["material"],
                "vertices": mesh["vertices"],
                "indices": mesh["indices"],
                "vertex_count": mesh["vertex_count"],
                "face_count": mesh["face_count"],
            }
            if "uv2" in mesh:
                part["uv2"] = mesh["uv2"]
            if "lightmap" in mesh:
                part["lightmap"] = mesh["lightmap"]
            if "bones" in mesh and "skin" in mesh:
                part["bones"] = mesh["bones"]
                part["skin"] = mesh["skin"]
            if mat_key in materials:
                mat_path, mat = materials[mat_key]
                color = mat["diffuse"][:3]
                if _finite(color):
                    part["diffuse"] = [max(0.0, min(1.0, v)) for v in color]
                emis = mat["emissive"][:3]
                if _finite(emis) and any(v > 0.01 for v in emis):
                    part["emissive"] = [max(0.0, min(1.0, v)) for v in emis]
                part["shininess"] = mat.get("shininess", 0.0)
                part["mat_flags"] = mat.get("flags", 0)
                if mat.get("double_sided"):
                    part["double_sided"] = True
                if mat.get("alpha_blend"):
                    part["alpha_blend"] = True
                if mat.get("alpha_test"):
                    part["alpha_test"] = True
                tex_key = _resolve_bmt_texture(mat_path, mat)
                if tex_key:
                    part["texture"] = tex_key
            parts.append(part)

    kit: dict = {
        "format": "sroster-world3d-model",
        "version": 1,
        "resource": path.as_posix(),
        "type1": type1,
        "parts": parts,
    }
    if bbox is not None:
        kit["bbox"] = bbox
    if attach_bone:
        kit["attach_bone"] = attach_bone
    if skeleton_key:
        kit["skeleton_key"] = skeleton_key
    if skeleton is not None:
        kit["skeleton"] = skeleton
    if weapon_trail is not None:
        kit["weapon_trail"] = weapon_trail
    if animations:
        kit["animations"] = animations
    return kit


def _extract_efp_colors(chunk: bytes) -> list[list[float]]:
    """Extract RGBA color stops from a DiffuseGraph sub-block when present."""
    colors: list[list[float]] = []
    idx = chunk.find(b"DiffuseGraph")
    if idx < 0:
        return colors
    # After 'DiffuseGraph' + 8 bytes (t_min, t_max) + u32 count, look for ARGB/BGRA quads
    base = idx + len(b"DiffuseGraph") + 8
    if base + 4 > len(chunk):
        return colors
    cnt = U32.unpack_from(chunk, base)[0]
    if not 1 <= cnt <= 16:
        return colors
    pos = base + 4
    # In JMXVEFF DiffuseGraph, stops are interleaved (float t, u8 b, u8 g, u8 r, u8 a) or (float t, u8 alpha)
    for _ in range(min(cnt, 8)):
        if pos + 8 > len(chunk):
            break
        b, g, r, a = chunk[pos + 4:pos + 8]
        # Only include non-zero chromatic samples
        if r or g or b:
            colors.append([round(r / 255.0, 3), round(g / 255.0, 3), round(b / 255.0, 3), round(max(a, 180) / 255.0, 3)])
        pos += 8
    return colors


def _extract_efp_scale(chunk: bytes) -> list[float]:
    idx = chunk.find(b"ScaleGraph")
    if idx < 0:
        return [1.0, 1.0]
    base = idx + len(b"ScaleGraph") + 8
    if base + 4 > len(chunk):
        return [1.0, 1.0]
    cnt = U32.unpack_from(chunk, base)[0]
    if not 1 <= cnt <= 16:
        return [1.0, 1.0]
    scales: list[float] = []
    pos = base + 4
    for _ in range(min(cnt, 6)):
        if pos + 8 > len(chunk):
            break
        _t, s = Struct("<ff").unpack_from(chunk, pos)
        if math.isfinite(s) and 0.01 <= s <= 50.0:
            scales.append(round(s, 3))
        pos += 8
    return [scales[0], scales[-1]] if scales else [1.0, 1.0]


def decode_efp(raw: bytes) -> dict:
    """Decode Silkroad JMXVEFF (.efp) emitter programs: render mode, view mode, textures, meshes, colors and scales."""
    text = raw.decode("latin1", errors="ignore")
    all_textures = sorted({
        client_path(m.group(0)).as_posix()
        for m in re.finditer(r"[A-Za-z0-9_./\\-]+\.(?:ddj|dds|png|tga)", text, re.IGNORECASE)
        if "/" in m.group(0) or "\\" in m.group(0)
    })[:32]
    all_meshes = sorted({
        client_path(m.group(0)).as_posix()
        for m in re.finditer(r"[A-Za-z0-9_./\\-]+\.bms", text, re.IGNORECASE)
        if "/" in m.group(0) or "\\" in m.group(0)
    })[:16]

    emitters: list[dict] = []
    markers = [m.start() for m in re.finditer(rb"NormalTimeLife", raw)]
    for i, start in enumerate(markers[:16]):
        end = markers[i + 1] if i + 1 < len(markers) else len(raw)
        chunk = raw[start:end]
        if b"RenderNone" in chunk and b"RenderPlate" not in chunk and b"RenderMesh" not in chunk:
            continue
        ctext = chunk.decode("latin1", errors="ignore")
        texs = sorted({
            client_path(m.group(0)).as_posix()
            for m in re.finditer(r"[A-Za-z0-9_./\\-]+\.(?:ddj|dds|png|tga)", ctext, re.IGNORECASE)
            if "/" in m.group(0) or "\\" in m.group(0)
        })[:4]
        mshs = sorted({
            client_path(m.group(0)).as_posix()
            for m in re.finditer(r"[A-Za-z0-9_./\\-]+\.bms", ctext, re.IGNORECASE)
            if "/" in m.group(0) or "\\" in m.group(0)
        })[:2]
        if not texs and not mshs:
            continue
        render_mode = "mesh" if (b"RenderMesh" in chunk or (mshs and b"RenderPlate" not in chunk)) else "plate"
        view_mode = "billboard" if b"ViewBillboard" in chunk else "world"
        emit_count = 6
        se_idx = chunk.find(b"StaticEmit")
        if se_idx >= 0 and se_idx + 22 <= len(chunk):
            vals = Struct("<3I").unpack_from(chunk, se_idx + 10)
            if 1 <= vals[1] <= 120:
                emit_count = vals[1]
        # Extract NormalTimeLife start/end duration when sane (milliseconds in JMXVEFF)
        duration = 1.6
        if len(chunk) >= len(b"NormalTimeLife") + 12:
            try:
                t0, t1 = Struct("<ff").unpack_from(chunk, len(b"NormalTimeLife") + 4)
                span = t1 - t0
                if math.isfinite(span) and 0.15 <= span <= 20.0:
                    duration = round(span, 3)
                elif math.isfinite(span) and 150.0 <= span <= 20000.0:
                    duration = round(span / 1000.0, 3)
            except Exception:
                pass
        rotate_speed = 0.0
        if b"Rotate" in chunk or render_mode == "mesh":
            rotate_speed = 0.85 if b"Rotate" in chunk else 0.45
        emitters.append({
            "render": render_mode,
            "view": view_mode,
            "textures": texs,
            "meshes": mshs,
            "colors": _extract_efp_colors(chunk),
            "scale": _extract_efp_scale(chunk),
            "emit_count": emit_count,
            "duration": duration,
            "rotate_speed": rotate_speed,
            "additive": b"BlendDiffuse" not in chunk or render_mode == "plate",
        })

    return {
        "format": "sroster-world3d-effect",
        "version": 2,
        "byte_length": len(raw),
        "textures": all_textures,
        "meshes": all_meshes,
        "emitters": emitters,
    }


def decode_dungeon_visual(raw: bytes, expected_region: int) -> dict:
    """Decode JMXVDOF 0101 including all visual room decorations, fog parameters and point lights."""
    if not raw.startswith(DOF_SIGNATURE):
        raise ValueError("unsupported native dungeon definition")
    cursor = Cursor(raw, len(DOF_SIGNATURE))
    offsets = cursor.read(DOF_OFFSETS)
    cursor.take(4)  # Object type
    read_text(cursor)
    cursor.take(8)
    (region,) = cursor.read(U16)
    blocks_offset, *_other_offsets, bounds_offset = offsets
    if region != expected_region:
        raise ValueError("native dungeon header and enabled region disagree")
    if (not all(not offset or cursor.offset <= offset < len(raw) for offset in offsets)
            or not blocks_offset or not bounds_offset):
        raise ValueError("invalid native dungeon offsets")

    vec3 = Struct("<3f")
    bcur = Cursor(raw, bounds_offset)
    lo_raw = bcur.read(vec3)
    hi_raw = bcur.read(vec3)
    bounds_min = [round(lo_raw[0], 3), round(lo_raw[2], 3), round(lo_raw[1], 3)]
    bounds_max = [round(hi_raw[0], 3), round(hi_raw[2], 3), round(hi_raw[1], 3)]

    block_end = min((offset for offset in offsets if offset > blocks_offset), default=len(raw))
    cursor = Cursor(raw[:block_end], blocks_offset)
    (count,) = cursor.read(U32)
    if not 1 <= count <= 4096:
        raise ValueError("invalid native dungeon block count")

    rooms = []
    for idx in range(count):
        asset = client_path(read_text(cursor))
        if asset.suffix != ".bsr":
            raise ValueError("unsupported native dungeon room asset")
        read_text(cursor)  # block name
        _, x, z_up, y, yaw, *_ = cursor.read(DOF_PLACEMENT)
        if not _finite((x, z_up, y, yaw)):
            raise ValueError("invalid native dungeon block placement")
        _unk1, fog_argb, fog_near, fog_far, fog_intensity = cursor.read(DOF_FOG)
        fog_r = round(((fog_argb >> 16) & 0xFF) / 255.0, 3)
        fog_g = round(((fog_argb >> 8) & 0xFF) / 255.0, 3)
        fog_b = round((fog_argb & 0xFF) / 255.0, 3)
        for expected_flag, size in ((1, 16), (2, 28)):
            (flag,) = cursor.read(U8)
            if flag == expected_flag:
                cursor.take(size)
            elif flag != 0:
                raise ValueError("unsupported native dungeon fog layout")
        read_text(cursor)
        room_id, floor_id = cursor.read(Struct("<II"))
        (ccount,) = cursor.read(U32)
        connected = [i for (i,) in cursor.array(U32, ccount)]
        (vcount,) = cursor.read(U32)
        visible = [i for (i,) in cursor.array(U32, vcount)]

        # Read ALL visual decorations (not only COLLISION-flagged ones!)
        deco_count, _coll_count = cursor.read(Struct("<II"))
        decorations = []
        for _ in range(deco_count):
            read_text(cursor)  # deco instance name
            d_asset_raw = read_text(cursor)
            vals = cursor.read(DOF_DECO)
            d_flags = vals[9]
            water_color = None
            if d_flags & 4:
                (wc,) = cursor.read(U32)
                water_color = wc
            cursor.take(8)
            if not d_asset_raw:
                continue
            try:
                d_asset = client_path(d_asset_raw)
            except ValueError:
                continue
            if not _finite(vals[:9]):
                continue
            deco_entry: dict = {
                "asset": d_asset.as_posix(),
                "x": round(vals[0], 3),
                "y": round(vals[2], 3),
                "z": round(vals[1], 3),
                "rotation": [round(vals[3], 4), round(vals[4], 4), round(vals[5], 4)],
                "scale": [round(vals[6], 4), round(vals[8], 4), round(vals[7], 4)],
            }
            if d_flags & 2:
                deco_entry["collision"] = True
            if d_flags & 4:
                deco_entry["water"] = True
                if water_color is not None:
                    deco_entry["water_color"] = water_color
            decorations.append(deco_entry)

        # Read native dungeon point lights (position, diffuse RGB, ambient RGB, specular RGB, attenuation)
        (light_count,) = cursor.read(U32)
        lights = []
        for _ in range(light_count):
            read_text(cursor)
            lv = cursor.read(DOF_LIGHT)
            if not _finite(lv):
                continue
            lights.append({
                "x": round(lv[0], 3),
                "y": round(lv[2], 3),
                "z": round(lv[1], 3),
                "diffuse": [round(max(0.0, min(2.0, c)), 3) for c in lv[3:6]],
                "ambient": [round(max(0.0, min(1.0, c)), 3) for c in lv[6:9]],
                "attenuation": [round(lv[12], 4), round(lv[13], 5), round(lv[14], 5)],
            })

        room_entry: dict = {
            "index": idx,
            "asset": asset.as_posix(),
            "x": round(x, 3),
            "y": round(y, 3),
            "z": round(z_up, 3),
            "yaw": round(yaw, 4),
            "room": room_id,
            "floor": floor_id,
            "connected": connected,
            "visible": visible,
            "objects": decorations,
            "lights": lights,
        }
        if math.isfinite(fog_near) and math.isfinite(fog_far) and fog_far > 0:
            room_entry["fog"] = {
                "color": [fog_r, fog_g, fog_b],
                "near": round(fog_near, 2),
                "far": round(fog_far, 2),
                "intensity": round(fog_intensity, 3) if math.isfinite(fog_intensity) else 1.0,
            }
        rooms.append(room_entry)

    return {
        "region": region,
        "bounds": {"min": bounds_min, "max": bounds_max},
        "rooms": rooms,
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
        env_id = map_m.get("env_id", 0)
    elif navmesh_heights is not None:
        grid_size = MAP_SECTOR_VERTS_AXIS
        heights = [round(v, 3) for v in navmesh_heights]
        textures = []
        brightness = []
        water = []
        env_id = 0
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
        "env_id": env_id,
        "objects": objects,
        "terrain": {},
    }
    if map_m is not None:
        bundle["terrain"]["texture_scales"] = map_m["texture_scales"]
        if read_map_asset is not None and tile_refs:
            from world3d_terrain import bake_surface

            surface = bake_surface(
                grid_size,
                textures,
                tile_refs,
                read_map_asset,
                lightmap_dds,
                texture_scales=map_m.get("texture_scales"),
            )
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


def build_cave_region_bundle(
    dungeon,
    *,
    read_asset: Callable[[PurePosixPath, int], bytes] | None = None,
    raw_dof: bytes | None = None,
) -> dict:
    """Assemble a 3D dungeon/cave region bundle with visual decorations, point lights, fog and walk surfaces."""
    if raw_dof is not None:
        visual = decode_dungeon_visual(raw_dof, dungeon.region)
        bundle = {
            "format": "sroster-world3d-region",
            "version": 1,
            "area": "cave",
            "region": visual["region"],
            "bounds": visual["bounds"],
            "rooms": visual["rooms"],
            "visual_rooms": True,
        }
    else:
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
                "lights": [],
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
