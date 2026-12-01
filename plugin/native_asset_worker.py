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
        inputs.extend(signature(path) for _, path in candidates)
        asset_build = hashlib.sha256(json.dumps([server, locale, profile["version"], inputs]).encode()).hexdigest()
        return {"build": asset_build, "media": str(media), "data": str(data) if data else None,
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
        paths = [source["media"], source["data"], *[path for _, path in source["catalogs"]]]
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


if __name__ == "__main__":
    bundle = Path(__file__).resolve().parent
    sys.path[:0] = [str(bundle / "dependencies"), str(bundle / "tools")]
    try:
        arguments = json.loads(sys.stdin.buffer.read(64 * 1024))
        print(json.dumps(extract(arguments["source"], arguments["jobs"]), separators=(",", ":")))
    except Exception:
        # Filesystem addresses and archive errors stay local to the asset worker.
        raise SystemExit(1)
