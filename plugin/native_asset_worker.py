"""Read only the requested 2D images from a locally selected Silkroad client."""

import base64
from collections import defaultdict
from contextlib import ExitStack, closing
from functools import lru_cache
import hashlib
import json
from pathlib import Path, PurePosixPath
import sqlite3
from struct import unpack_from
import sys
import tempfile


VSRO = 22
DEFAULT_PK2_KEY = "169841"  # Joymax's documented default. Other keys need a qualified source.
MAX_PROFILE = 1024 * 1024
MAX_ICON = 64 * 1024
MAX_TILE = 512 * 1024


def signature(path):
    stat = path.stat()
    return (str(path), stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns, stat.st_ctime_ns)


@lru_cache(maxsize=16)
def profile_records(identity):
    with Path(identity[0]).open("rb") as stream:
        raw = stream.read(MAX_PROFILE + 1)
    return json.loads(raw.decode("utf-8-sig")) if len(raw) <= MAX_PROFILE else {}


def archive(directory, filename):
    # Native config may specify a basename. Local profile values never go to the receiver.
    if not isinstance(filename, str) or Path(filename).name != filename or Path(filename).suffix.casefold() != ".pk2":
        return None
    path = (directory / filename).resolve(strict=True)
    return path if path.parent == directory and path.is_file() else None


@lru_cache(maxsize=128)
def catalog_version(identity, saved_path):
    with closing(database(Path(identity[0]))) as db:
        observed = dict(db.execute("SELECT k,v FROM data WHERE k IN ('path','version')"))
    path, version = observed.get("path"), observed.get("version")
    if isinstance(path, str) and Path(path) == Path(saved_path) and isinstance(version, str) and version.isascii() and version.isdecimal() and len(version) <= 10:
        return int(version)
    return None


def database(path):
    return sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=0.25)


def discover(root, server, locale, client_path):
    """Match one exact vSRO profile and one path/version-qualified phBot catalog."""
    if locale != VSRO:
        return None
    try:
        profiles = profile_records(signature(root / "vSRO.json"))
        if not isinstance(profiles, dict):
            return None
        matches = [profile for profile in profiles.values() if isinstance(profile, dict)
                   and isinstance(profile.get("servers"), list) and server in profile["servers"]
                   and isinstance(profile.get("path"), str) and type(profile.get("version")) is int]
        if len(matches) != 1:
            return None
        profile, = matches
        saved_path = profile["path"]
        path = Path(saved_path)
        if not path.is_absolute():
            return None
        directory = (path if path.is_dir() else path.parent).resolve(strict=True)
        if client_path:
            client = Path(client_path)
            actual = (client if client.is_dir() else client.parent).resolve(strict=True)
            if actual != directory:
                return None
        media = archive(directory, profile.get("media") or "Media.pk2")
        if media is None:
            return None
        try:
            data = archive(directory, "Data.pk2")
        except FileNotFoundError:
            data = None
        try:
            map_pk2 = archive(directory, "Map.pk2")
        except FileNotFoundError:
            map_pk2 = None
        try:
            particles_pk2 = archive(directory, "Particles.pk2")
        except FileNotFoundError:
            particles_pk2 = None
        data_root = (root / "Data").resolve(strict=True)
        candidates = []
        for candidate in sorted(data_root.glob("*.db3"))[:64]:
            try:
                candidate = candidate.resolve(strict=True)
                if candidate.parent == data_root and candidate.is_file():
                    version = catalog_version(signature(candidate), saved_path)
                    if version is not None:
                        candidates.append((version, candidate))
            except (OSError, sqlite3.Error):
                continue
        inputs = [signature(value) if value is not None else None for value in (media, data)]
        if map_pk2 is not None or particles_pk2 is not None:
            inputs.extend(signature(value) if value is not None else None for value in (map_pk2, particles_pk2))
        inputs.extend(signature(path) for _, path in candidates)
        asset_build = hashlib.sha256(json.dumps([server, locale, profile["version"], inputs]).encode()).hexdigest()
        return {"build": asset_build, "media": str(media), "data": str(data) if data else None,
                "map": str(map_pk2) if map_pk2 else None,
                "particles": str(particles_pk2) if particles_pk2 else None,
                "catalogs": [(version, str(path)) for version, path in candidates], "inputs": inputs}
    except (OSError, ValueError, TypeError, RuntimeError, sqlite3.Error):
        return None


def archive_bytes(source, relative, limit):
    asset = source.get_file(relative.as_posix())
    if asset is None:
        raise FileNotFoundError("Native archive entry unavailable")
    if not 0 < asset.size <= limit:
        raise ValueError("Native archive entry exceeds the size limit")
    return asset.get_content()


def client_version(media):
    from pk2api.security.blowfish import Blowfish

    raw = archive_bytes(media, PurePosixPath("sv.t"), 1024)
    if len(raw) < 12 or unpack_from("<I", raw)[0] != 8:
        return None
    # SV.T uses one encrypted eight-byte field after its little-endian byte count.
    cipher = Blowfish()
    cipher.initialize_raw(b"SILKROAD")
    version = cipher.decode(raw[4:12]).rstrip(b"\x00")
    return int(version) if version.isdigit() else None


def matching_catalog(catalogs, version):
    matches = [path for observed, path in catalogs if version == observed]
    return matches[0] if len(matches) == 1 else None


def image(raw, *, tile=False, band=None):
    from client_textures import png_from_ddj_bytes

    png = png_from_ddj_bytes(raw, max_edge=1024 if tile else 128, max_bytes=MAX_TILE if tile else MAX_ICON, square=tile)
    return {"band": band, "png": base64.b64encode(png).decode("ascii")}


def icon(media, catalog, request):
    from client_textures import MAX_DDJ_BYTES
    from route_objects import client_path

    if catalog is None:
        return []
    row = catalog.execute("SELECT servername,name,icon FROM items WHERE id=?", [request["model"]]).fetchone()
    if row is None:
        return []
    code, name, icon_path = row
    match = code == request["code"] if request["code"] is not None else isinstance(name, str) and name.strip() == request["name"]
    if not match or not isinstance(icon_path, str):
        return []
    reference = client_path(icon_path)
    if reference.suffix != ".ddj":
        return []
    return [image(archive_bytes(media, PurePosixPath("icon") / reference, MAX_DDJ_BYTES))]


def cave_catalog(media, native, work_dir, region):
    from import_cave_minimap import TILE_NAME, floor_altitudes, floor_geometry, match_tiles, minimap_folders
    from route_dungeon import MAX_DUNGEON_BYTES, decode_dungeon, dungeon_paths
    from route_objects import MAX_ASSET_BYTES, ObjectCatalog, client_path

    class ArchiveObjects(ObjectCatalog):
        def asset_path(self, reference):
            reference = client_path(reference.as_posix())
            if reference.suffix not in {".txt", ".dof", ".bsr", ".bms", ".cpd"}:
                raise ValueError("Unsupported native collision resource")
            dest = self.root.joinpath(*reference.parts)
            if not dest.is_file():
                raw = archive_bytes(native, reference, MAX_ASSET_BYTES)
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(raw)
            return dest

    assets = ArchiveObjects(work_dir)
    region_file = work_dir / "regioninfo.txt"
    if not region_file.exists():
        region_file.write_bytes(archive_bytes(media, PurePosixPath("server_dep/silkroad/textdata/regioninfo.txt"), 512 * 1024))
    declared = minimap_folders(region_file)
    folders = declared.get(region)
    if not folders or len(folders) != 1:
        return {}
    folder, = folders
    path = PurePosixPath("minimap_d") / folder
    directory = media.get_folder(path.as_posix())
    if directory is None:
        return {}
    resource = dungeon_paths(assets.asset_path(PurePosixPath("dungeon/dungeoninfo.txt"))).get(region)
    if resource is None:
        return {}
    groups = defaultdict(dict)
    for entry in directory.files.values():
        match = TILE_NAME.fullmatch(entry.name)
        if match:
            prefix, column, row = match[1].casefold(), int(match[2]), int(match[3])
            if column <= 255 and row <= 255:
                if (column, row) in groups[prefix]:
                    return {}
                groups[prefix][column, row] = path / entry.name
    definition = decode_dungeon(archive_bytes(native, resource, MAX_DUNGEON_BYTES), region)
    floors = floor_geometry(definition, assets)
    altitudes = floor_altitudes(floors)
    shared_folder = sum(folder in areas for areas in declared.values()) > 1
    layers = list(match_tiles(resource, floors, groups, shared_folder))
    if len(layers) != len(floors) or len(altitudes) != len(floors) or len(floors) > 4:
        return {}
    cells = defaultdict(list)
    for floor, tiles in layers:
        altitude = altitudes[floor]
        band = [altitude["min"], altitude["max"]] if altitude is not None else None
        for cell, reference in tiles.items():
            cells[cell].append((reference, band))
    return cells


def extract(source, jobs):
    from client_textures import MAX_DDJ_BYTES
    from pk2api import Pk2Stream

    def current_inputs():
        paths = [source["media"], source["data"]]
        if source.get("map") is not None or source.get("particles") is not None:
            paths.extend([source.get("map"), source.get("particles")])
        paths.extend(path for _, path in source["catalogs"])
        return [list(signature(Path(path))) if path else None for path in paths]

    if current_inputs() != source["inputs"]:
        raise ValueError("Native client changed")
    result = []
    with ExitStack() as stack:
        media = stack.enter_context(Pk2Stream(source["media"], DEFAULT_PK2_KEY, read_only=True))
        catalog = None
        if source["catalogs"] and any(job["request"]["kind"] == "icon" for job in jobs):
            # The saved phBot profile can lag a launcher patch. Match the archive version.
            try:
                catalog_path = matching_catalog(source["catalogs"], client_version(media))
                if catalog_path:
                    catalog = stack.enter_context(closing(database(Path(catalog_path))))
            except (OSError, ValueError, sqlite3.Error):
                pass
        work_dir = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="sroster-asset-")))
        native = None
        caves = {}
        outdoor_tiles = None
        for job in jobs:
            if source["build"] != job["build"]:
                continue
            request = job["request"]
            try:
                if request["kind"] == "icon":
                    images = icon(media, catalog, request)
                else:
                    cave, column, row = (request[field] for field in ("cave", "column", "row"))
                    if cave is None:
                        if outdoor_tiles is None:
                            from import_minimap import TILE_NAME

                            directory = media.get_folder("minimap")
                            outdoor_tiles = {}
                            if directory is not None:
                                for entry in directory.files.values():
                                    match = TILE_NAME.fullmatch(entry.name)
                                    if match:
                                        key = (int(match[1]), int(match[2]))
                                        outdoor_tiles[key] = None if key in outdoor_tiles else PurePosixPath("minimap") / entry.name
                        reference = outdoor_tiles.get((column, row))
                        tiles = [(reference, None)] if reference else []
                    elif source["data"]:
                        if native is None:
                            native = stack.enter_context(Pk2Stream(source["data"], DEFAULT_PK2_KEY, read_only=True))
                        if cave not in caves:
                            caves[cave] = cave_catalog(media, native, work_dir, cave)
                        tiles = caves[cave].get((column, row), [])
                    else:
                        tiles = []
                    images = [image(archive_bytes(media, reference, MAX_DDJ_BYTES), tile=True, band=band)
                              for reference, band in tiles]
            except (FileNotFoundError, ValueError):
                images = []
            except (OSError, sqlite3.Error):
                continue
            result.append({"id": job["id"], "images": images})
    if current_inputs() != source["inputs"]:
        raise ValueError("Native client changed")
    return result


def fast_pk2_blowfish():
    from array import array

    from pk2api.security.blowfish import Blowfish

    try:
        from Crypto.Cipher import Blowfish as NativeBlowfish

        # Verify the runtime can load the native cipher before replacing the
        # pinned reader's factory. Old bundles can still use its Python cipher.
        NativeBlowfish.new(b"pk2 probe", NativeBlowfish.MODE_ECB)
    except (ImportError, OSError):
        return Blowfish

    class DirectoryBlowfish(Blowfish):
        def _initialize_with_raw_key(self, key):
            super()._initialize_with_raw_key(key)
            self.native = NativeBlowfish.new(key, NativeBlowfish.MODE_ECB) if len(key) >= 4 else None

        def decode(self, data, offset=0, length=None):
            if length is None:
                length = len(data) - offset
            if length <= 0 or length % 8:
                return None
            if self.native is None:
                return super().decode(data, offset, length)
            # PK2 uses little-endian 32-bit halves in every Blowfish block.
            # The native API uses network byte order, so reverse each half.
            words = array("I")
            words.frombytes(data[offset:offset + length])
            words.byteswap()
            decoded = array("I")
            decoded.frombytes(self.native.decrypt(words.tobytes()))
            decoded.byteswap()
            return decoded.tobytes()

    return DirectoryBlowfish


def extract_world3d(source, jobs):
    """Extract requested 3D regions, meshes, skeletons, animations, textures or effects from PK2 archives."""
    from pk2api import Pk2Stream
    from client_textures import png_from_dds_bytes
    from route_dungeon import MAX_DUNGEON_BYTES, decode_dungeon, dungeon_paths
    from route_objects import MAX_ASSET_BYTES, client_path, read_index
    from route_terrain import decode_section
    from silkroad_3d import (
        build_cave_region_bundle,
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
        encode_ddj_to_png_base64,
    )
    from world3d_catalog import MediaCatalog, resolve_catalog_key

    def current_inputs():
        paths = [source["media"], source["data"]]
        if source.get("map") is not None or source.get("particles") is not None:
            paths.extend([source.get("map"), source.get("particles")])
        paths.extend(path for _, path in source["catalogs"])
        return [list(signature(Path(path))) if path else None for path in paths]

    if current_inputs() != source["inputs"]:
        raise ValueError("Native client changed")

    result = []
    with ExitStack() as stack:
        media = source["media"]
        native = source.get("data")
        map_pk2 = source.get("map")
        particles = source.get("particles")
        work_dir = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="sroster-3d-")))
        archives = {}

        def read_archive(path, reference, limit):
            if path is None:
                raise FileNotFoundError
            if path not in archives:
                archives[path] = stack.enter_context(Pk2Stream(path, DEFAULT_PK2_KEY, read_only=True))
            return archive_bytes(archives[path], reference, limit)

        tile_catalog = None
        object_index = None

        def get_tile_catalog():
            nonlocal tile_catalog
            if tile_catalog is None:
                tile_catalog = {}
                if map_pk2 is not None:
                    try:
                        tile_catalog = decode_tile2d_ifo(read_archive(map_pk2, PurePosixPath("tile2d.ifo"), 2 * 1024 * 1024))
                    except (FileNotFoundError, ValueError):
                        pass
            return tile_catalog

        def get_object_index():
            nonlocal object_index
            if object_index is None:
                object_index = {}
                for arch, rel in ((map_pk2, PurePosixPath("object.ifo")), (native, PurePosixPath("navmesh/object.ifo"))):
                    if arch is None:
                        continue
                    try:
                        tmp = work_dir / "object.ifo"
                        tmp.write_bytes(read_archive(arch, rel, 4 * 1024 * 1024))
                        object_index = read_index(tmp)
                        break
                    except (FileNotFoundError, ValueError):
                        continue
            return object_index

        def encode_json(data):
            return base64.b64encode(json.dumps(data, separators=(",", ":")).encode("utf-8")).decode("ascii")

        def read_scenery_asset(path, limit):
            return read_archive(native, path, limit)

        def read_map_asset(path, limit):
            return read_archive(map_pk2, path, limit)

        def read_media_asset(path, limit):
            return read_archive(media, path, limit)

        media_catalog = MediaCatalog(read_media_asset)

        for job in jobs:
            if source["build"] != job.get("build"):
                continue
            kind = job.get("kind")
            key = job.get("key")
            encoded = None
            try:
                if kind == "region" and isinstance(key, str) and key.startswith("region-0x"):
                    reg = int(key.split("region-", 1)[1], 16)
                    if reg >= 0x8000 and native is not None:
                        table_path = work_dir / "dungeoninfo.txt"
                        if not table_path.is_file():
                            table_path.write_bytes(read_archive(native, PurePosixPath("dungeon/dungeoninfo.txt"), 128 * 1024))
                        resource = dungeon_paths(table_path).get(reg)
                        if resource is not None:
                            raw_dof = read_archive(native, resource, MAX_DUNGEON_BYTES)
                            dungeon = decode_dungeon(raw_dof, reg)
                            encoded = encode_json(build_cave_region_bundle(dungeon, read_asset=read_scenery_asset, raw_dof=raw_dof))
                    elif 1 <= reg < 0x8000:
                        sx, sy = reg & 0xFF, (reg >> 8) & 0xFF
                        map_m = None
                        map_o2 = []
                        lightmap_key = None
                        lightmap_dds = None
                        if map_pk2 is not None:
                            try:
                                map_m = decode_map_m(read_archive(map_pk2, PurePosixPath(f"{sy}/{sx}.m"), 512 * 1024))
                            except (FileNotFoundError, ValueError):
                                map_m = None
                            try:
                                map_o2 = decode_map_o2(read_archive(map_pk2, PurePosixPath(f"{sy}/{sx}.o2"), 2 * 1024 * 1024))
                            except (FileNotFoundError, ValueError):
                                map_o2 = []
                            try:
                                lightmap_dds = decode_map_t(read_map_asset(PurePosixPath(f"{sy}/{sx}.t"), 1024 * 1024))
                                lightmap_key = f"lightmap-{sy}-{sx}"
                            except (FileNotFoundError, ValueError):
                                pass
                        nav_heights = None
                        if map_m is None and native is not None:
                            try:
                                sec = decode_section(reg, read_archive(native, PurePosixPath(f"navmesh/nv_{reg:04x}.nvm"), 2 * 1024 * 1024))
                                nav_heights = list(sec.heights)
                            except (FileNotFoundError, ValueError):
                                pass
                        if map_m is not None or nav_heights is not None:
                            bundle = build_outdoor_region_bundle(
                                reg,
                                map_m=map_m,
                                map_o2=map_o2,
                                tile_catalog=get_tile_catalog(),
                                object_index=get_object_index(),
                                lightmap_key=lightmap_key,
                                navmesh_heights=nav_heights,
                                read_scenery_asset=read_scenery_asset if native is not None else None,
                                read_map_asset=read_map_asset if map_pk2 is not None else None,
                                lightmap_dds=lightmap_dds,
                            )
                            encoded = encode_json(bundle)
                elif kind == "mesh" and isinstance(key, str) and native is not None:
                    variant = 0
                    clean_key = key
                    if ".v" in key and key.rsplit(".v", 1)[1].isdecimal():
                        base_key, var_txt = key.rsplit(".v", 1)
                        if base_key.endswith((".bsr", ".cpd")):
                            clean_key = base_key
                            variant = int(var_txt)
                    ref = client_path(clean_key)
                    if ref.suffix in (".bsr", ".cpd"):
                        encoded = encode_json(build_model_kit(ref, read_scenery_asset, variant=variant))
                    elif ref.suffix == ".bms":
                        raw = None
                        for arch in (native, particles):
                            if arch is None:
                                continue
                            try:
                                raw = read_archive(arch, ref, MAX_ASSET_BYTES)
                                break
                            except (FileNotFoundError, ValueError):
                                continue
                        if raw is not None:
                            encoded = encode_json(decode_bms_render(raw))
                    elif ref.suffix == ".bmt":
                        encoded = encode_json(decode_bmt(read_archive(native, ref, MAX_ASSET_BYTES)))
                elif kind == "catalog" and isinstance(key, str):
                    entry = resolve_catalog_key(media_catalog, key)
                    if entry is not None:
                        encoded = encode_json(entry)
                elif kind == "skeleton" and isinstance(key, str) and native is not None:
                    ref = client_path(key)
                    if ref.suffix == ".bsk":
                        encoded = encode_json(decode_bsk(read_archive(native, ref, 2 * 1024 * 1024)))
                elif kind == "animation" and isinstance(key, str) and native is not None:
                    ref = client_path(key)
                    if ref.suffix == ".ban":
                        encoded = encode_json(decode_ban(read_archive(native, ref, 2 * 1024 * 1024)))
                elif kind == "effect" and isinstance(key, str) and particles is not None:
                    ref = client_path(key)
                    if ref.suffix == ".efp":
                        encoded = encode_json(decode_efp(read_archive(particles, ref, 2 * 1024 * 1024)))
                elif kind == "texture" and isinstance(key, str):
                    if key.startswith("lightmap-") and map_pk2 is not None:
                        parts = key.split("-")
                        if len(parts) == 3 and parts[1].isdecimal() and parts[2].isdecimal():
                            ref = PurePosixPath(f"{int(parts[1])}/{int(parts[2])}.t")
                            lightmap_dds = decode_map_t(read_map_asset(ref, 1024 * 1024))
                            png = png_from_dds_bytes(lightmap_dds, max_edge=512, max_bytes=512 * 1024)
                            encoded = base64.b64encode(png).decode("ascii")
                    else:
                        ref = client_path(key)
                        for arch in (native, map_pk2, particles, media):
                            if arch is None:
                                continue
                            try:
                                raw = read_archive(arch, ref, 4 * 1024 * 1024)
                                encoded = encode_ddj_to_png_base64(raw, max_edge=1024, max_bytes=1024 * 1024)
                                break
                            except (FileNotFoundError, ValueError):
                                continue
            except (FileNotFoundError, ValueError):
                encoded = None
            except (OSError, sqlite3.Error):
                continue
            result.append({"id": job["id"], "data_base64": encoded})

    if current_inputs() != source["inputs"]:
        raise ValueError("Native client changed")
    return result


if __name__ == "__main__":
    bundle = Path(__file__).resolve().parent
    sys.path[:0] = [str(bundle / "dependencies"), str(bundle / "tools")]
    try:
        arguments = json.loads(sys.stdin.buffer.read(128 * 1024))
        mode = arguments.get("mode", "2d")
        if mode == "world3d":
            from pk2api import pk2_stream

            pk2_stream.Blowfish = fast_pk2_blowfish()
            print(json.dumps(extract_world3d(arguments["source"], arguments["jobs"]), separators=(",", ":")))
        else:
            print(json.dumps(extract(arguments["source"], arguments["jobs"]), separators=(",", ":")))
    except Exception:
        # Filesystem addresses and archive errors stay local to the asset worker.
        raise SystemExit(1)
