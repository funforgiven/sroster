"""Read an exported client texture without retaining the original package."""

import io
from pathlib import Path
from struct import unpack_from
from tempfile import NamedTemporaryFile

DDJ_HEADER = b"JMXVDDJ 1000"
MAX_DDJ_BYTES = 2 * 1024 * 1024


def png_from_ddj(source, *, max_edge, max_bytes, square=False):
    with source.open("rb") as stream:
        raw = stream.read(MAX_DDJ_BYTES + 1)
    return png_from_ddj_bytes(raw, max_edge=max_edge, max_bytes=max_bytes, square=square)


def png_from_ddj_bytes(raw, *, max_edge, max_bytes, square=False):
    return _png_bytes(ddj_image(raw, max_edge=max_edge, square=square), max_bytes)


def ddj_image(raw, *, max_edge, square=False):
    if len(raw) > MAX_DDJ_BYTES or not raw.startswith(DDJ_HEADER):
        raise ValueError("unsupported client texture")
    return dds_image(raw[20:], max_edge=max_edge, square=square)


def dds_image(raw, *, max_edge, square=False):
    from PIL import Image

    if not 128 <= len(raw) <= MAX_DDJ_BYTES or not raw.startswith(b"DDS "):
        raise ValueError("unsupported client texture")
    height, width = unpack_from("<II", raw, 12)
    if not 1 <= min(width, height) <= max(width, height) <= max_edge or (square and width != height):
        raise ValueError("unsupported texture dimensions")
    with Image.open(io.BytesIO(raw), formats=["DDS"]) as image:
        return image.convert("RGBA")


def png_from_dds_bytes(raw, *, max_edge, max_bytes):
    return _png_bytes(dds_image(raw, max_edge=max_edge), max_bytes)


def _png_bytes(image, max_bytes):
    output = io.BytesIO()
    image.save(output, format="PNG", optimize=True)
    png = output.getvalue()
    if len(png) > max_bytes:
        raise ValueError("converted texture exceeds the PNG size limit")
    return png


def atomic_write(path, data):
    with NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        temp = Path(stream.name)
        try:
            stream.write(data)
            stream.close()
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)
