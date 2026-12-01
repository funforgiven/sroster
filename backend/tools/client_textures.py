"""Read an exported client texture without retaining the original package."""

import io
from pathlib import Path
from tempfile import NamedTemporaryFile

DDJ_HEADER = b"JMXVDDJ 1000"
MAX_DDJ_BYTES = 2 * 1024 * 1024


def png_from_ddj(source, *, max_edge, max_bytes, square=False):
    from PIL import Image

    with source.open("rb") as stream:
        raw = stream.read(MAX_DDJ_BYTES + 1)
    if len(raw) > MAX_DDJ_BYTES or not raw.startswith(DDJ_HEADER) or raw[20:24] != b"DDS ":
        raise ValueError(f"{source.name}: unsupported client texture")
    with Image.open(io.BytesIO(raw[20:]), formats=["DDS"]) as image:
        if not 1 <= min(image.size) <= max(image.size) <= max_edge or (square and image.width != image.height):
            raise ValueError(f"{source.name}: unsupported texture dimensions")
        output = io.BytesIO()
        image.convert("RGBA").save(output, format="PNG", optimize=True)
        png = output.getvalue()
    if len(png) > max_bytes:
        raise ValueError(f"{source.name}: converted texture exceeds the PNG size limit")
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
