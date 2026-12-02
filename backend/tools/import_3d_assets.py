"""Export authorized Silkroad Online client assets (unpacked or directly from PK2 archives) into Sroster's private 3D asset layout."""

from __future__ import annotations

import argparse
from contextlib import ExitStack
import json
from pathlib import Path, PurePosixPath
import tempfile
from typing import Callable

from client_textures import MAX_DDJ_BYTES, png_from_ddj_bytes, png_from_dds_bytes
from route_dungeon import MAX_DUNGEON_BYTES, decode_dungeon, dungeon_paths
from route_objects import MAX_ASSET_BYTES, ObjectCatalog, bounded_read, client_path, read_index
from route_terrain import decode_section
from silkroad_3d import (
    build_cave_region_bundle,
    build_model_kit,
    build_outdoor_region_bundle,
    decode_ban,
    decode_bms_render,
    decode_efp,
    decode_map_m,
    decode_map_o2,
    decode_map_t,
    decode_tile2d_ifo,
)
from world3d_catalog import MediaCatalog


DEFAULT_PK2_KEY = "169841"


def _write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, separators=(",", ":")), encoding="utf-8")


def _write_bytes(path: Path, raw: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw)


def _export_texture(
    dest_root: Path,
    key: str,
    readers: list[Callable[[PurePosixPath, int], bytes]],
    written: set[str],
) -> bool:
    if key in written:
        return False
    written.add(key)
    ref = client_path(key)
    for read_fn in readers:
        try:
            raw = read_fn(ref, MAX_DDJ_BYTES * 2)
            png = png_from_ddj_bytes(raw, max_edge=1024, max_bytes=1024 * 1024, square=False)
            _write_bytes(dest_root / "texture" / f"{ref.as_posix()}.png", png)
            return True
        except (OSError, ValueError):
            continue
    return False


def _export_model_kit_and_deps(
    dest_root: Path,
    resource: str,
    read_data: Callable[[PurePosixPath, int], bytes],
    texture_readers: list[Callable[[PurePosixPath, int], bytes]],
    written_models: set[str],
    written_textures: set[str],
    written_anims: set[str],
    *,
    variant: int = 0,
    export_anims: bool = False,
) -> tuple[int, int, int]:
    key = resource if variant == 0 else f"{resource}.v{variant}"
    if key in written_models:
        return 0, 0, 0
    written_models.add(key)
    try:
        kit = build_model_kit(PurePosixPath(resource), read_data, variant=variant)
    except (OSError, ValueError):
        return 0, 0, 0
    _write_json(dest_root / "mesh" / f"{key}.json", kit)
    tex_count = 0
    anim_count = 0
    for part in kit.get("parts") or ():
        for tfield in ("texture", "lightmap"):
            tkey = part.get(tfield)
            if tkey and _export_texture(dest_root, tkey, texture_readers, written_textures):
                tex_count += 1
    if export_anims:
        for stance_map in (kit.get("animations") or {}).values():
            for ban_key in stance_map.values():
                if ban_key in written_anims:
                    continue
                written_anims.add(ban_key)
                try:
                    ban = decode_ban(read_data(PurePosixPath(ban_key), 2 * 1024 * 1024))
                    _write_json(dest_root / "animation" / f"{ban_key}.json", ban)
                    anim_count += 1
                except (OSError, ValueError):
                    continue
    return 1, tex_count, anim_count


def import_outdoor_regions(
    map_root: Path,
    data_root: Path | None,
    dest_root: Path,
    regions: list[int] | None = None,
) -> dict:
    tile_catalog = {}
    map_assets = ObjectCatalog(map_root)
    tile_ifo = map_root / "tile2d.ifo"
    if tile_ifo.is_file():
        try:
            tile_catalog = decode_tile2d_ifo(bounded_read(tile_ifo, 2 * 1024 * 1024))
        except ValueError:
            pass

    def read_map_asset(path, limit):
        return bounded_read(map_assets.asset_path(path), limit)

    object_index = {}
    obj_ifo = map_root / "object.ifo"
    if not obj_ifo.is_file() and data_root is not None:
        obj_ifo = data_root / "navmesh" / "object.ifo"
    if obj_ifo.is_file():
        object_index = read_index(obj_ifo)
    assets = ObjectCatalog(data_root) if data_root is not None else None

    def read_asset(path, limit):
        return bounded_read(assets.asset_path(path), limit)

    exported_regions = 0
    exported_lightmaps = 0

    candidates: list[tuple[int, Path]] = []
    if regions:
        for reg in regions:
            sx, sy = reg & 0xFF, (reg >> 8) & 0xFF
            path = map_root / str(sy) / f"{sx}.m"
            if path.is_file():
                candidates.append((reg, path))
    else:
        for y_dir in sorted(map_root.iterdir()):
            if not y_dir.is_dir() or not y_dir.name.isdecimal():
                continue
            sy = int(y_dir.name)
            if not 0 <= sy < 128:
                continue
            for m_file in sorted(y_dir.glob("*.m")):
                if not m_file.stem.isdecimal():
                    continue
                sx = int(m_file.stem)
                if 0 <= sx <= 255:
                    candidates.append(((sy << 8) | sx, m_file))

    for reg, m_file in candidates:
        sx, sy = reg & 0xFF, (reg >> 8) & 0xFF
        map_m = decode_map_m(m_file.read_bytes())
        o2_file = m_file.with_suffix(".o2")
        try:
            map_o2 = decode_map_o2(bounded_read(o2_file, 2 * 1024 * 1024)) if o2_file.is_file() else []
        except ValueError:
            map_o2 = []
        t_file = m_file.with_suffix(".t")
        lightmap_key = None
        lightmap_dds = None
        if t_file.is_file():
            try:
                lightmap_dds = decode_map_t(bounded_read(t_file, 1024 * 1024))
                png = png_from_dds_bytes(lightmap_dds, max_edge=512, max_bytes=512 * 1024)
                lm_key = f"lightmap-{sy}-{sx}"
                _write_bytes(dest_root / "texture" / f"{lm_key}.png", png)
                lightmap_key = lm_key
                exported_lightmaps += 1
            except (OSError, ValueError):
                pass
        bundle = build_outdoor_region_bundle(
            reg,
            map_m=map_m,
            map_o2=map_o2,
            tile_catalog=tile_catalog,
            object_index=object_index,
            lightmap_key=lightmap_key,
            read_scenery_asset=read_asset if assets is not None else None,
            read_map_asset=read_map_asset,
            lightmap_dds=lightmap_dds,
        )
        _write_json(dest_root / "region" / f"region-0x{reg:04x}.json", bundle)
        exported_regions += 1

    # Also support navmesh-only outdoor sections if .m files were absent for requested regions
    if data_root is not None and regions:
        nav_dir = data_root / "navmesh"
        for reg in regions:
            out_file = dest_root / "region" / f"region-0x{reg:04x}.json"
            if out_file.is_file() or reg >= 0x8000:
                continue
            nvm = nav_dir / f"nv_{reg:04x}.nvm"
            if nvm.is_file():
                section = decode_section(reg, nvm.read_bytes())
                bundle = build_outdoor_region_bundle(
                    reg,
                    navmesh_heights=list(section.heights),
                    object_index=object_index,
                )
                _write_json(out_file, bundle)
                exported_regions += 1

    return {"outdoor_regions": exported_regions, "lightmaps": exported_lightmaps}


def import_cave_regions(data_root: Path, dest_root: Path, regions: list[int] | None = None) -> int:
    catalog = ObjectCatalog(data_root)
    try:
        table = catalog.asset_path(PurePosixPath("dungeon/dungeoninfo.txt"))
    except FileNotFoundError:
        return 0

    def read_asset(path, limit):
        return bounded_read(catalog.asset_path(path), limit)

    active = dungeon_paths(table)
    exported = 0
    written_models: set[str] = set()
    written_textures: set[str] = set()
    written_anims: set[str] = set()
    for reg, rel in active.items():
        if regions and reg not in regions:
            continue
        try:
            raw = read_asset(rel, MAX_DUNGEON_BYTES)
        except FileNotFoundError:
            continue
        dungeon = decode_dungeon(raw, reg)
        bundle = build_cave_region_bundle(dungeon, read_asset=read_asset, raw_dof=raw)
        _write_json(dest_root / "region" / f"region-0x{reg:04x}.json", bundle)
        # Export visual room & decoration model kits and textures alongside the cave region
        for room in bundle.get("rooms") or ():
            _export_model_kit_and_deps(
                dest_root, room["asset"], read_asset, [read_asset], written_models, written_textures, written_anims
            )
            for deco in room.get("objects") or ():
                _export_model_kit_and_deps(
                    dest_root, deco["asset"], read_asset, [read_asset], written_models, written_textures, written_anims
                )
        exported += 1
    return exported


def import_from_pk2_client(
    client_dir: Path,
    dest_root: Path,
    *,
    regions: list[int] | None = None,
    char_models: list[int] | None = None,
    item_models: list[int] | None = None,
    skill_ids: list[int] | None = None,
    pk2_key: str = DEFAULT_PK2_KEY,
) -> dict:
    """Export regions, cave visual kits, actors, equipment, skills, effects and UI textures directly from PK2 archives."""
    from pk2api import Pk2Stream

    def archive_reader(stream):
        def _read(path: PurePosixPath, limit: int) -> bytes:
            entry = stream.get_file(path.as_posix())
            if entry is None:
                raise FileNotFoundError(path.as_posix())
            if not 0 < entry.size <= limit:
                raise ValueError(f"entry exceeds limit: {path.as_posix()}")
            return entry.get_content()
        return _read

    summary = {
        "outdoor_regions": 0,
        "cave_regions": 0,
        "models": 0,
        "textures": 0,
        "animations": 0,
        "effects": 0,
        "catalogs": 0,
    }
    written_models: set[str] = set()
    written_textures: set[str] = set()
    written_anims: set[str] = set()
    written_effects: set[str] = set()

    with ExitStack() as stack:
        data_pk2 = stack.enter_context(Pk2Stream(str(client_dir / "Data.pk2"), pk2_key, read_only=True))
        map_pk2 = stack.enter_context(Pk2Stream(str(client_dir / "Map.pk2"), pk2_key, read_only=True)) if (client_dir / "Map.pk2").is_file() else None
        media_pk2 = stack.enter_context(Pk2Stream(str(client_dir / "Media.pk2"), pk2_key, read_only=True)) if (client_dir / "Media.pk2").is_file() else None
        part_pk2 = stack.enter_context(Pk2Stream(str(client_dir / "Particles.pk2"), pk2_key, read_only=True)) if (client_dir / "Particles.pk2").is_file() else None
        work_dir = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="sroster-import-3d-")))

        read_data = archive_reader(data_pk2)
        read_map = archive_reader(map_pk2) if map_pk2 is not None else None
        read_media = archive_reader(media_pk2) if media_pk2 is not None else None
        read_part = archive_reader(part_pk2) if part_pk2 is not None else None
        tex_readers = [fn for fn in (read_data, read_map, read_part, read_media) if fn is not None]

        # 1. Regions (outdoor & cave)
        tile_catalog = {}
        object_index = {}
        if read_map is not None:
            try:
                tile_catalog = decode_tile2d_ifo(read_map(PurePosixPath("tile2d.ifo"), 2 * 1024 * 1024))
            except (OSError, ValueError):
                pass
            try:
                obj_tmp = work_dir / "object.ifo"
                obj_tmp.write_bytes(read_map(PurePosixPath("object.ifo"), 4 * 1024 * 1024))
                object_index = read_index(obj_tmp)
            except (OSError, ValueError):
                pass

        dungeon_map: dict[int, PurePosixPath] = {}
        try:
            di_tmp = work_dir / "dungeoninfo.txt"
            di_tmp.write_bytes(read_data(PurePosixPath("dungeon/dungeoninfo.txt"), 128 * 1024))
            dungeon_map = dungeon_paths(di_tmp)
        except (OSError, ValueError):
            pass

        for reg in regions or []:
            if reg >= 0x8000:
                rel = dungeon_map.get(reg)
                if rel is None:
                    continue
                raw_dof = read_data(rel, MAX_DUNGEON_BYTES)
                dungeon = decode_dungeon(raw_dof, reg)
                bundle = build_cave_region_bundle(dungeon, read_asset=read_data, raw_dof=raw_dof)
                _write_json(dest_root / "region" / f"region-0x{reg:04x}.json", bundle)
                summary["cave_regions"] += 1
                for room in bundle.get("rooms") or ():
                    m, t, a = _export_model_kit_and_deps(
                        dest_root, room["asset"], read_data, tex_readers, written_models, written_textures, written_anims
                    )
                    summary["models"] += m; summary["textures"] += t; summary["animations"] += a
                    for deco in room.get("objects") or ():
                        m, t, a = _export_model_kit_and_deps(
                            dest_root, deco["asset"], read_data, tex_readers, written_models, written_textures, written_anims
                        )
                        summary["models"] += m; summary["textures"] += t; summary["animations"] += a
            elif read_map is not None:
                sx, sy = reg & 0xFF, (reg >> 8) & 0xFF
                try:
                    map_m = decode_map_m(read_map(PurePosixPath(f"{sy}/{sx}.m"), 512 * 1024))
                except (OSError, ValueError):
                    continue
                try:
                    map_o2 = decode_map_o2(read_map(PurePosixPath(f"{sy}/{sx}.o2"), 2 * 1024 * 1024))
                except (OSError, ValueError):
                    map_o2 = []
                lightmap_dds = None
                lightmap_key = None
                try:
                    lightmap_dds = decode_map_t(read_map(PurePosixPath(f"{sy}/{sx}.t"), 1024 * 1024))
                    lm_png = png_from_dds_bytes(lightmap_dds, max_edge=512, max_bytes=512 * 1024)
                    lightmap_key = f"lightmap-{sy}-{sx}"
                    _write_bytes(dest_root / "texture" / f"{lightmap_key}.png", lm_png)
                    summary["textures"] += 1
                except (OSError, ValueError):
                    pass
                bundle = build_outdoor_region_bundle(
                    reg,
                    map_m=map_m,
                    map_o2=map_o2,
                    tile_catalog=tile_catalog,
                    object_index=object_index,
                    lightmap_key=lightmap_key,
                    read_scenery_asset=read_data,
                    read_map_asset=read_map,
                    lightmap_dds=lightmap_dds,
                )
                _write_json(dest_root / "region" / f"region-0x{reg:04x}.json", bundle)
                summary["outdoor_regions"] += 1
                # Export any outdoor scenery textures that exceeded the 4 MiB inline region bundle budget.
                scenery = bundle.get("scenery") or {}
                inline_tex = scenery.get("textures") or {}
                for parts in (scenery.get("models") or {}).values():
                    for part in parts:
                        tkey = part.get("texture")
                        if tkey and tkey not in inline_tex:
                            if _export_texture(dest_root, tkey, tex_readers, written_textures):
                                summary["textures"] += 1

        # 2. Catalog defaults, characters, items, skills & UI/sky textures
        if read_media is not None:
            catalog = MediaCatalog(read_media)
            defaults = catalog.defaults()
            _write_json(dest_root / "catalog" / "defaults.json", defaults)
            summary["catalogs"] += 1
            for bsr in (defaults.get("bodies") or {}).values():
                if bsr:
                    m, t, a = _export_model_kit_and_deps(
                        dest_root, bsr, read_data, tex_readers, written_models, written_textures, written_anims, export_anims=True
                    )
                    summary["models"] += m; summary["textures"] += t; summary["animations"] += a
            for armor_set in (defaults.get("starter_armor") or {}).values():
                for bsr in armor_set.values():
                    if bsr:
                        m, t, a = _export_model_kit_and_deps(
                            dest_root, bsr, read_data, tex_readers, written_models, written_textures, written_anims
                        )
                        summary["models"] += m; summary["textures"] += t; summary["animations"] += a
            for bsr in list((defaults.get("starter_weapons") or {}).values()) + list((defaults.get("drop_meshes") or {}).values()):
                if bsr:
                    m, t, a = _export_model_kit_and_deps(
                        dest_root, bsr, read_data, tex_readers, written_models, written_textures, written_anims
                    )
                    summary["models"] += m; summary["textures"] += t; summary["animations"] += a
            ui_textures: list[str] = []

            def collect_ui_paths(node) -> None:
                if isinstance(node, str) and node.endswith(".ddj"):
                    ui_textures.append(node)
                elif isinstance(node, list):
                    for child in node:
                        collect_ui_paths(child)
                elif isinstance(node, dict):
                    for child in node.values():
                        collect_ui_paths(child)

            collect_ui_paths(defaults.get("ui") or {})
            for tkey in dict.fromkeys(ui_textures):
                if _export_texture(dest_root, tkey, tex_readers, written_textures):
                    summary["textures"] += 1

            def export_efp_ref(efp_key: str) -> None:
                if not read_part or efp_key in written_effects:
                    return
                written_effects.add(efp_key)
                try:
                    decoded = decode_efp(read_part(PurePosixPath(efp_key), 2 * 1024 * 1024))
                    _write_json(dest_root / "effect" / f"{efp_key}.json", decoded)
                    summary["effects"] += 1
                    for tkey in decoded.get("textures") or ():
                        if _export_texture(dest_root, tkey, tex_readers, written_textures):
                            summary["textures"] += 1
                    for mkey in decoded.get("meshes") or ():
                        if mkey in written_models:
                            continue
                        written_models.add(mkey)
                        try:
                            mesh = decode_bms_render(read_part(PurePosixPath(mkey), MAX_ASSET_BYTES))
                            _write_json(dest_root / "mesh" / f"{mkey}.json", mesh)
                            summary["models"] += 1
                        except (OSError, ValueError):
                            continue
                except (OSError, ValueError):
                    pass

            for mid in char_models or []:
                entry = catalog.character(mid)
                if not entry:
                    continue
                _write_json(dest_root / "catalog" / f"char-{mid}.json", entry)
                summary["catalogs"] += 1
                if entry.get("bsr"):
                    m, t, a = _export_model_kit_and_deps(
                        dest_root, entry["bsr"], read_data, tex_readers, written_models, written_textures, written_anims,
                        variant=entry.get("variant", 0), export_anims=True,
                    )
                    summary["models"] += m; summary["textures"] += t; summary["animations"] += a

            for iid in item_models or []:
                entry = catalog.item(iid)
                if not entry:
                    continue
                _write_json(dest_root / "catalog" / f"item-{iid}.json", entry)
                summary["catalogs"] += 1
                if entry.get("icon") and _export_texture(dest_root, entry["icon"], tex_readers, written_textures):
                    summary["textures"] += 1
                for field in ("bsr", "bsr_alt", "drop_bsr"):
                    if entry.get(field):
                        m, t, a = _export_model_kit_and_deps(
                            dest_root, entry[field], read_data, tex_readers, written_models, written_textures, written_anims
                        )
                        summary["models"] += m; summary["textures"] += t; summary["animations"] += a
                if entry.get("rare_efp"):
                    export_efp_ref(entry["rare_efp"])

            for sid in skill_ids or []:
                entry = catalog.skill(sid)
                if not entry:
                    continue
                _write_json(dest_root / "catalog" / f"skill-{sid}.json", entry)
                summary["catalogs"] += 1
                if entry.get("icon") and _export_texture(dest_root, entry["icon"], tex_readers, written_textures):
                    summary["textures"] += 1
                for field in ("efp_cast", "efp_hit", "efp_keep"):
                    if entry.get(field):
                        export_efp_ref(entry[field])

    return summary


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, help="Exact roster server name")
    parser.add_argument("--client-dir", type=Path, help="Silkroad client directory containing Data.pk2, Map.pk2, Media.pk2, Particles.pk2")
    parser.add_argument("--map", type=Path, help="Exported Map.pk2 directory")
    parser.add_argument("--data", type=Path, help="Exported Data.pk2 directory")
    parser.add_argument("--destination", type=Path, required=True, help="Private 3D asset root (SROSTER_3D_ASSETS)")
    parser.add_argument("--region", action="append", type=lambda v: int(v, 0), help="Optional specific region ID(s)")
    parser.add_argument("--char-model", action="append", type=int, help="Optional character/mob/NPC/pet model ID(s)")
    parser.add_argument("--item-model", action="append", type=int, help="Optional equipment/weapon/drop model ID(s)")
    parser.add_argument("--skill-id", action="append", type=int, help="Optional skill ID(s)")
    args = parser.parse_args()

    dest_root = args.destination / args.server
    dest_root.mkdir(parents=True, exist_ok=True)
    summary: dict = {"server": args.server}
    if args.client_dir:
        summary.update(
            import_from_pk2_client(
                args.client_dir,
                dest_root,
                regions=args.region,
                char_models=args.char_model,
                item_models=args.item_model,
                skill_ids=args.skill_id,
            )
        )
    else:
        summary.update({"outdoor_regions": 0, "lightmaps": 0, "cave_regions": 0})
        if args.map:
            summary.update(import_outdoor_regions(args.map, args.data, dest_root, args.region))
        if args.data:
            summary["cave_regions"] = import_cave_regions(args.data, dest_root, args.region)
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
