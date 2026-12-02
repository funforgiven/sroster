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


def _open_pk2_readonly(path, key=DEFAULT_PK2_KEY):
    """Open a read-only PK2 archive with on-demand directory loading (1000x faster than eager full-archive scan)."""
    try:
        from pk2api.pk2_file import Pk2File
        from pk2api.pk2_folder import Pk2Folder
        from pk2api.security.blowfish import Blowfish
        from pk2api.structures import PackFileBlock, PackFileEntryType, PackFileHeader
    except ImportError:
        from pk2api import Pk2Stream

        return Pk2Stream(path, key, read_only=True)

    class LazyPk2Stream:
        def __init__(self, archive_path, archive_key):
            self._blowfish = Blowfish()
            self._blowfish.initialize(archive_key)
            self._file_stream = open(archive_path, "rb")
            try:
                header_bytes = self._file_stream.read(PackFileHeader.SIZE)
                self._header = PackFileHeader.from_bytes(header_bytes)
                checksum = self._blowfish.encode(b"Joymax Pack File")
                if checksum is None or checksum[:3] != self._header.checksum[:3]:
                    raise ValueError("Invalid PK2 encryption key")
                self._root = Pk2Folder("", None, self._file_stream.tell())
                self._loaded = set()
            except Exception:
                self._file_stream.close()
                raise

        def __enter__(self):
            return self

        def __exit__(self, exc_type, exc, tb):
            self.close()

        def close(self):
            if getattr(self, "_file_stream", None):
                self._file_stream.close()
                self._file_stream = None

        def _ensure_loaded(self, folder):
            if folder.offset in self._loaded:
                return
            self._loaded.add(folder.offset)
            offset = folder.offset
            visited = set()
            while offset and offset not in visited:
                visited.add(offset)
                self._file_stream.seek(offset)
                raw = self._file_stream.read(PackFileBlock.SIZE)
                if len(raw) < PackFileBlock.SIZE:
                    break
                decrypted = self._blowfish.decode(raw)
                block = PackFileBlock.from_bytes(decrypted)
                for entry in block.entries:
                    if entry.entry_type == PackFileEntryType.EMPTY:
                        continue
                    if entry.entry_type == PackFileEntryType.FOLDER:
                        if entry.name in (".", ".."):
                            continue
                        low = entry.name.lower()
                        if low not in folder.folders:
                            folder.folders[low] = Pk2Folder(low, folder, entry.offset, original_name=entry.name)
                    elif entry.entry_type == PackFileEntryType.FILE:
                        low = entry.name.lower()
                        folder.files[low] = Pk2File(
                            low, folder, self._file_stream, entry.offset, entry.size, original_name=entry.name
                        )
                offset = block.entries[-1].next_block

        def get_folder(self, rel_path):
            if rel_path is None:
                return None
            parts = [p for p in rel_path.lower().replace("\\", "/").split("/") if p]
            cur = self._root
            self._ensure_loaded(cur)
            for part in parts:
                nxt = cur.folders.get(part)
                if nxt is None:
                    return None
                cur = nxt
                self._ensure_loaded(cur)
            return cur

        def get_file(self, rel_path):
            if not rel_path:
                return None
            parts = [p for p in rel_path.lower().replace("\\", "/").split("/") if p]
            if not parts:
                return None
            folder = self.get_folder("/".join(parts[:-1]))
            if folder is None:
                return None
            return folder.files.get(parts[-1])

    return LazyPk2Stream(path, key)


def extract(source, jobs):
    from client_textures import MAX_DDJ_BYTES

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
        media = stack.enter_context(_open_pk2_readonly(source["media"], DEFAULT_PK2_KEY))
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
                            native = stack.enter_context(_open_pk2_readonly(source["data"], DEFAULT_PK2_KEY))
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


MAX_EXTRAS_COUNT = 220
MAX_EXTRAS_BASE64_BYTES = 12 * 1024 * 1024


def _source_inputs(source):
    paths = [source["media"], source["data"]]
    if source.get("map") is not None or source.get("particles") is not None:
        paths.extend([source.get("map"), source.get("particles")])
    paths.extend(path for _, path in source["catalogs"])
    return [list(signature(Path(path))) if path else None for path in paths]


def _collect_string_paths(value, out):
    if isinstance(value, str):
        if value.endswith(".ddj"):
            out.append(value)
    elif isinstance(value, list):
        for item in value:
            _collect_string_paths(item, out)
    elif isinstance(value, dict):
        for item in value.values():
            _collect_string_paths(item, out)


class World3dSession:
    """Persistent PK2 + MediaCatalog session for sub-millisecond 3D extraction and transitive prefetching."""

    def __init__(self, source):
        from world3d_catalog import MediaCatalog

        self.source = source
        self.build = source["build"]
        self._stack = ExitStack()
        self.media = self._stack.enter_context(_open_pk2_readonly(source["media"], DEFAULT_PK2_KEY))
        self.native = (
            self._stack.enter_context(_open_pk2_readonly(source["data"], DEFAULT_PK2_KEY))
            if source.get("data")
            else None
        )
        self.map_pk2 = (
            self._stack.enter_context(_open_pk2_readonly(source["map"], DEFAULT_PK2_KEY))
            if source.get("map")
            else None
        )
        self.particles = (
            self._stack.enter_context(_open_pk2_readonly(source["particles"], DEFAULT_PK2_KEY))
            if source.get("particles")
            else None
        )
        self.work_dir = Path(self._stack.enter_context(tempfile.TemporaryDirectory(prefix="sroster-3d-")))
        self._tile_catalog = None
        self._object_index = None
        self._dungeon_map = None
        self._sent_keys = set()
        self.media_catalog = MediaCatalog(self._read_media_asset)

    def close(self):
        self._stack.close()

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc, tb):
        self.close()

    def check_inputs(self):
        if _source_inputs(self.source) != self.source["inputs"]:
            raise ValueError("Native client changed")

    def _read_scenery_asset(self, path, limit):
        return archive_bytes(self.native, path, limit)

    def _read_map_asset(self, path, limit):
        return archive_bytes(self.map_pk2, path, limit)

    def _read_media_asset(self, path, limit):
        return archive_bytes(self.media, path, limit)

    def _get_tile_catalog(self):
        if self._tile_catalog is None:
            from silkroad_3d import decode_tile2d_ifo

            self._tile_catalog = {}
            if self.map_pk2 is not None:
                try:
                    self._tile_catalog = decode_tile2d_ifo(
                        archive_bytes(self.map_pk2, PurePosixPath("tile2d.ifo"), 2 * 1024 * 1024)
                    )
                except (FileNotFoundError, ValueError):
                    pass
        return self._tile_catalog

    def _get_object_index(self):
        if self._object_index is None:
            from route_objects import read_index

            self._object_index = {}
            for arch, rel in (
                (self.map_pk2, PurePosixPath("object.ifo")),
                (self.native, PurePosixPath("navmesh/object.ifo")),
            ):
                if arch is None:
                    continue
                try:
                    tmp = self.work_dir / "object.ifo"
                    tmp.write_bytes(archive_bytes(arch, rel, 4 * 1024 * 1024))
                    self._object_index = read_index(tmp)
                    break
                except (FileNotFoundError, ValueError):
                    continue
        return self._object_index

    def _get_dungeon_map(self):
        if self._dungeon_map is None:
            from route_dungeon import dungeon_paths

            self._dungeon_map = {}
            if self.native is not None:
                table_path = self.work_dir / "dungeoninfo.txt"
                if not table_path.is_file():
                    table_path.write_bytes(archive_bytes(self.native, PurePosixPath("dungeon/dungeoninfo.txt"), 128 * 1024))
                self._dungeon_map = dungeon_paths(table_path)
        return self._dungeon_map

    @staticmethod
    def _encode_json(data):
        return base64.b64encode(json.dumps(data, separators=(",", ":")).encode("utf-8")).decode("ascii")

    def extract_one(self, kind, key):
        """Return (encoded_base64_or_None, decoded_obj_or_None) for one (kind, key)."""
        from client_textures import png_from_dds_bytes
        from route_dungeon import MAX_DUNGEON_BYTES, decode_dungeon
        from route_objects import MAX_ASSET_BYTES, client_path
        from route_terrain import decode_section
        from silkroad_3d import (
            build_cave_region_bundle,
            build_model_kit,
            build_outdoor_region_bundle,
            decode_ban,
            decode_bms_render,
            decode_bmt,
            decode_bsk,
            decode_efp,
            decode_map_m,
            decode_map_o2,
            decode_map_t,
            encode_ddj_to_png_base64,
        )
        from world3d_catalog import resolve_catalog_key

        if kind == "region" and isinstance(key, str) and key.startswith("region-0x"):
            reg = int(key.split("region-", 1)[1], 16)
            if reg >= 0x8000 and self.native is not None:
                resource = self._get_dungeon_map().get(reg)
                if resource is not None:
                    raw_dof = archive_bytes(self.native, resource, MAX_DUNGEON_BYTES)
                    dungeon = decode_dungeon(raw_dof, reg)
                    bundle = build_cave_region_bundle(dungeon, read_asset=self._read_scenery_asset, raw_dof=raw_dof)
                    return self._encode_json(bundle), bundle
            elif 1 <= reg < 0x8000:
                sx, sy = reg & 0xFF, (reg >> 8) & 0xFF
                map_m = None
                map_o2 = []
                lightmap_key = None
                lightmap_dds = None
                if self.map_pk2 is not None:
                    try:
                        map_m = decode_map_m(archive_bytes(self.map_pk2, PurePosixPath(f"{sy}/{sx}.m"), 512 * 1024))
                    except (FileNotFoundError, ValueError):
                        map_m = None
                    try:
                        map_o2 = decode_map_o2(archive_bytes(self.map_pk2, PurePosixPath(f"{sy}/{sx}.o2"), 2 * 1024 * 1024))
                    except (FileNotFoundError, ValueError):
                        map_o2 = []
                    try:
                        lightmap_dds = decode_map_t(self._read_map_asset(PurePosixPath(f"{sy}/{sx}.t"), 1024 * 1024))
                        lightmap_key = f"lightmap-{sy}-{sx}"
                    except (FileNotFoundError, ValueError):
                        pass
                nav_heights = None
                if map_m is None and self.native is not None:
                    try:
                        sec = decode_section(
                            reg, archive_bytes(self.native, PurePosixPath(f"navmesh/nv_{reg:04x}.nvm"), 2 * 1024 * 1024)
                        )
                        nav_heights = list(sec.heights)
                    except (FileNotFoundError, ValueError):
                        pass
                if map_m is not None or nav_heights is not None:
                    bundle = build_outdoor_region_bundle(
                        reg,
                        map_m=map_m,
                        map_o2=map_o2,
                        tile_catalog=self._get_tile_catalog(),
                        object_index=self._get_object_index(),
                        lightmap_key=lightmap_key,
                        navmesh_heights=nav_heights,
                        read_scenery_asset=self._read_scenery_asset if self.native is not None else None,
                        read_map_asset=self._read_map_asset if self.map_pk2 is not None else None,
                        lightmap_dds=lightmap_dds,
                    )
                    return self._encode_json(bundle), bundle
        elif kind == "mesh" and isinstance(key, str) and self.native is not None:
            variant = 0
            clean_key = key
            if ".v" in key and key.rsplit(".v", 1)[1].isdecimal():
                base_key, var_txt = key.rsplit(".v", 1)
                if base_key.endswith((".bsr", ".cpd")):
                    clean_key = base_key
                    variant = int(var_txt)
            ref = client_path(clean_key)
            if ref.suffix in (".bsr", ".cpd"):
                kit = build_model_kit(ref, self._read_scenery_asset, variant=variant)
                return self._encode_json(kit), kit
            elif ref.suffix == ".bms":
                raw = None
                for arch in (self.native, self.particles):
                    if arch is None:
                        continue
                    try:
                        raw = archive_bytes(arch, ref, MAX_ASSET_BYTES)
                        break
                    except (FileNotFoundError, ValueError):
                        continue
                if raw is not None:
                    mesh = decode_bms_render(raw)
                    return self._encode_json(mesh), mesh
            elif ref.suffix == ".bmt":
                bmt = decode_bmt(archive_bytes(self.native, ref, MAX_ASSET_BYTES))
                return self._encode_json(bmt), bmt
        elif kind == "catalog" and isinstance(key, str):
            entry = resolve_catalog_key(self.media_catalog, key)
            if entry is not None:
                return self._encode_json(entry), entry
        elif kind == "skeleton" and isinstance(key, str) and self.native is not None:
            ref = client_path(key)
            if ref.suffix == ".bsk":
                bsk = decode_bsk(archive_bytes(self.native, ref, 2 * 1024 * 1024))
                return self._encode_json(bsk), bsk
        elif kind == "animation" and isinstance(key, str) and self.native is not None:
            ref = client_path(key)
            if ref.suffix == ".ban":
                ban = decode_ban(archive_bytes(self.native, ref, 2 * 1024 * 1024))
                return self._encode_json(ban), ban
        elif kind == "effect" and isinstance(key, str) and self.particles is not None:
            ref = client_path(key)
            if ref.suffix == ".efp":
                efp = decode_efp(archive_bytes(self.particles, ref, 2 * 1024 * 1024))
                return self._encode_json(efp), efp
        elif kind == "texture" and isinstance(key, str):
            if key.startswith("lightmap-") and self.map_pk2 is not None:
                parts = key.split("-")
                if len(parts) == 3 and parts[1].isdecimal() and parts[2].isdecimal():
                    ref = PurePosixPath(f"{int(parts[1])}/{int(parts[2])}.t")
                    lightmap_dds = decode_map_t(self._read_map_asset(ref, 1024 * 1024))
                    png = png_from_dds_bytes(lightmap_dds, max_edge=512, max_bytes=512 * 1024)
                    return base64.b64encode(png).decode("ascii"), None
            else:
                ref = client_path(key)
                # Loading art uses 1024px wide native textures; UI / model textures fit cleanly within 1024px.
                max_bytes = 1024 * 1024
                for arch in (self.native, self.map_pk2, self.particles, self.media):
                    if arch is None:
                        continue
                    try:
                        raw = archive_bytes(arch, ref, 4 * 1024 * 1024)
                        return encode_ddj_to_png_base64(raw, max_edge=1024, max_bytes=max_bytes), None
                    except (FileNotFoundError, ValueError):
                        continue
        return None, None

    @staticmethod
    def _dependencies_for(kind, key, decoded):
        """Return ordered list of (kind, key) dependencies to prefetch so browsers avoid waterfalls."""
        if not isinstance(decoded, dict):
            return []
        deps = []
        if kind == "catalog":
            if key == "defaults":
                ui_paths = []
                _collect_string_paths(decoded.get("ui"), ui_paths)
                for tex in dict.fromkeys(ui_paths):
                    deps.append(("texture", tex))
            elif key.startswith("char-"):
                bsr = decoded.get("bsr")
                if isinstance(bsr, str):
                    variant = int(decoded.get("variant") or 0)
                    deps.append(("mesh", f"{bsr}.v{variant}" if variant > 0 else bsr))
            elif key.startswith("item-"):
                bsr = decoded.get("bsr")
                if isinstance(bsr, str):
                    deps.append(("mesh", bsr))
                icon_path = decoded.get("icon")
                if isinstance(icon_path, str):
                    deps.append(("texture", icon_path))
                rare_efp = decoded.get("rare_efp")
                if isinstance(rare_efp, str):
                    deps.append(("effect", rare_efp))
            elif key.startswith("skill-"):
                icon_path = decoded.get("icon")
                if isinstance(icon_path, str):
                    deps.append(("texture", icon_path))
                for field in ("efp_keep", "efp_cast", "efp_hit"):
                    efp = decoded.get(field)
                    if isinstance(efp, str):
                        deps.append(("effect", efp))
        elif kind == "mesh":
            for part in decoded.get("parts") or ():
                if not isinstance(part, dict):
                    continue
                tex = part.get("texture")
                if isinstance(tex, str):
                    deps.append(("texture", tex))
                lm = part.get("lightmap")
                if isinstance(lm, str):
                    deps.append(("texture", lm))
            anims = decoded.get("animations")
            if isinstance(anims, dict):
                for state in ("idle", "walk", "run", "attack", "death"):
                    ban = anims.get(state)
                    if isinstance(ban, str):
                        deps.append(("animation", ban))
        elif kind == "effect":
            for tex in decoded.get("textures") or ():
                if isinstance(tex, str):
                    deps.append(("texture", tex))
            for msh in decoded.get("meshes") or ():
                if isinstance(msh, str):
                    deps.append(("mesh", msh))
        elif kind == "region":
            if decoded.get("area") == "cave":
                # Prefetch unique room template .bsr files (typically ~10-25 unique templates per cave)
                seen_rooms = set()
                for room in decoded.get("rooms") or ():
                    asset = room.get("asset") if isinstance(room, dict) else None
                    if isinstance(asset, str) and asset not in seen_rooms:
                        seen_rooms.add(asset)
                        deps.append(("mesh", asset))
                        if len(seen_rooms) >= 24:
                            break
        return deps

    def process_batch(self, jobs, *, include_extras=False):
        self.check_inputs()
        results = []
        requested_keys = {(job.get("kind"), job.get("key")) for job in jobs}
        prefetch_queue = []

        for job in jobs:
            if self.build != job.get("build"):
                continue
            kind = job.get("kind")
            key = job.get("key")
            encoded = None
            decoded = None
            try:
                encoded, decoded = self.extract_one(kind, key)
            except (FileNotFoundError, ValueError):
                encoded = None
            except (OSError, sqlite3.Error):
                continue
            results.append({"id": job["id"], "data_base64": encoded})
            if encoded is not None:
                self._sent_keys.add((kind, key))
                if include_extras and decoded is not None:
                    prefetch_queue.extend(self._dependencies_for(kind, key, decoded))

        extras = []
        if include_extras and prefetch_queue:
            extra_bytes = 0
            idx = 0
            while idx < len(prefetch_queue) and len(extras) < MAX_EXTRAS_COUNT and extra_bytes < MAX_EXTRAS_BASE64_BYTES:
                dep_kind, dep_key = prefetch_queue[idx]
                idx += 1
                pair = (dep_kind, dep_key)
                if pair in requested_keys or pair in self._sent_keys:
                    continue
                self._sent_keys.add(pair)
                try:
                    enc, dec = self.extract_one(dep_kind, dep_key)
                except (FileNotFoundError, ValueError, OSError, sqlite3.Error):
                    continue
                if enc is None:
                    continue
                if extra_bytes + len(enc) > MAX_EXTRAS_BASE64_BYTES:
                    continue
                extra_bytes += len(enc)
                extras.append({"kind": dep_kind, "key": dep_key, "data_base64": enc})
                # One transitive hop (e.g. char -> bsr -> ddj/ban, skill -> efp -> ddj/bms, cave -> room bsr -> ddj)
                if dec is not None and dep_kind in ("mesh", "effect"):
                    prefetch_queue.extend(self._dependencies_for(dep_kind, dep_key, dec))

        self.check_inputs()
        if include_extras:
            return {"results": results, "extras": extras}
        return results


def extract_world3d(source, jobs, *, include_extras=False):
    """Extract requested 3D regions, meshes, skeletons, animations, textures or effects from PK2 archives."""
    with World3dSession(source) as session:
        return session.process_batch(jobs, include_extras=include_extras)


def run_daemon():
    """Persistent NDJSON daemon keeping PK2 archives and MediaCatalog warm across batches."""
    session = None
    try:
        for raw_line in sys.stdin.buffer:
            line = raw_line.strip()
            if not line:
                continue
            try:
                arguments = json.loads(line)
                mode = arguments.get("mode", "world3d")
                if mode == "ping":
                    response = {"ok": True}
                elif mode == "2d":
                    response = {"ok": True, "data": extract(arguments["source"], arguments["jobs"])}
                else:
                    source = arguments["source"]
                    include_extras = bool(arguments.get("include_extras", True))
                    if session is None or session.build != source["build"]:
                        if session is not None:
                            session.close()
                        session = World3dSession(source)
                    payload = session.process_batch(arguments["jobs"], include_extras=include_extras)
                    response = {"ok": True, "data": payload}
            except Exception as exc:
                if session is not None:
                    try:
                        session.close()
                    except Exception:
                        pass
                    session = None
                response = {"ok": False, "error": type(exc).__name__}
            sys.stdout.write(json.dumps(response, separators=(",", ":")) + "\n")
            sys.stdout.flush()
    finally:
        if session is not None:
            session.close()


if __name__ == "__main__":
    bundle = Path(__file__).resolve().parent
    sys.path[:0] = [str(bundle / "dependencies"), str(bundle / "tools")]
    if "--daemon" in sys.argv[1:]:
        run_daemon()
        raise SystemExit(0)
    try:
        arguments = json.loads(sys.stdin.buffer.read(512 * 1024))
        mode = arguments.get("mode", "2d")
        if mode == "world3d":
            out = extract_world3d(
                arguments["source"],
                arguments["jobs"],
                include_extras=bool(arguments.get("include_extras", False)),
            )
            print(json.dumps(out, separators=(",", ":")))
        else:
            print(json.dumps(extract(arguments["source"], arguments["jobs"]), separators=(",", ":")))
    except Exception:
        # Filesystem addresses and archive errors stay local to the asset worker.
        raise SystemExit(1)
