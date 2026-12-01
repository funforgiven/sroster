"""Export authorized Silkroad Online client assets into Sroster's private 3D asset layout."""

from __future__ import annotations

import argparse
import json
from pathlib import Path, PurePosixPath
import sys

from client_textures import png_from_dds_bytes
from route_dungeon import MAX_DUNGEON_BYTES, decode_dungeon, dungeon_paths
from route_objects import ObjectCatalog, bounded_read, read_index
from route_terrain import decode_section
from silkroad_3d import (
    build_cave_region_bundle,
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


def _write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, separators=(",", ":")), encoding="utf-8")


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
                lm_path = dest_root / "texture" / f"{lm_key}.png"
                lm_path.parent.mkdir(parents=True, exist_ok=True)
                lm_path.write_bytes(png)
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
    for reg, rel in active.items():
        if regions and reg not in regions:
            continue
        try:
            raw = read_asset(rel, MAX_DUNGEON_BYTES)
        except FileNotFoundError:
            continue
        dungeon = decode_dungeon(raw, reg)
        bundle = build_cave_region_bundle(dungeon, read_asset=read_asset)
        _write_json(dest_root / "region" / f"region-0x{reg:04x}.json", bundle)
        exported += 1
    return exported


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True, help="Exact roster server name")
    parser.add_argument("--map", type=Path, help="Exported Map.pk2 directory")
    parser.add_argument("--data", type=Path, help="Exported Data.pk2 directory")
    parser.add_argument("--destination", type=Path, required=True, help="Private 3D asset root (SROSTER_3D_ASSETS)")
    parser.add_argument("--region", action="append", type=lambda v: int(v, 0), help="Optional specific region ID(s)")
    args = parser.parse_args()

    dest_root = args.destination / args.server
    dest_root.mkdir(parents=True, exist_ok=True)
    summary = {"server": args.server, "outdoor_regions": 0, "lightmaps": 0, "cave_regions": 0}
    if args.map:
        summary.update(import_outdoor_regions(args.map, args.data, dest_root, args.region))
    if args.data:
        summary["cave_regions"] = import_cave_regions(args.data, dest_root, args.region)
    print(json.dumps(summary))


if __name__ == "__main__":
    main()
