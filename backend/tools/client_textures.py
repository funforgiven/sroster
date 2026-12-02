"""Read an exported client texture without retaining the original package."""

import io
from pathlib import Path
from struct import unpack_from
from tempfile import NamedTemporaryFile

DDJ_HEADER = b"JMXVDDJ 1000"
MAX_DDJ_BYTES = 4 * 1024 * 1024


def _unpremultiply_rgba(image):
    rgba = image.convert("RGBA")
    px = bytearray(rgba.tobytes())
    for i in range(0, len(px), 4):
        a = px[i + 3]
        if 0 < a < 255:
            px[i] = min(255, (px[i] * 255) // a)
            px[i + 1] = min(255, (px[i + 1] * 255) // a)
            px[i + 2] = min(255, (px[i + 2] * 255) // a)
    from PIL import Image

    return Image.frombytes("RGBA", rgba.size, bytes(px))


def _decode_uncompressed_dds(raw, width, height):
    from PIL import Image

    pf_flags, _fourcc, rgb_bits, r_mask, g_mask, b_mask, a_mask = unpack_from("<7I", raw, 80)
    bpp = rgb_bits // 8
    if bpp not in (1, 2, 3, 4) or 128 + width * height * bpp > len(raw):
        raise ValueError("unsupported uncompressed DDS layout")
    data = raw[128 : 128 + width * height * bpp]
    out = bytearray(width * height * 4)

    def shift_and_scale(mask):
        if not mask:
            return 0, 0
        shift = (mask & -mask).bit_length() - 1
        maxv = mask >> shift
        return shift, maxv

    rs, rm = shift_and_scale(r_mask)
    gs, gm = shift_and_scale(g_mask)
    bs, bm = shift_and_scale(b_mask)
    as_, am = shift_and_scale(a_mask)
    is_lum = bool(pf_flags & 0x20000) and not (pf_flags & 0x40)
    for idx in range(width * height):
        val = int.from_bytes(data[idx * bpp : (idx + 1) * bpp], "little")
        o = idx * 4
        if is_lum:
            lum = ((val & r_mask) >> rs) * 255 // rm if rm else (val & 0xFF)
            out[o] = out[o + 1] = out[o + 2] = lum
        else:
            out[o] = ((val & r_mask) >> rs) * 255 // rm if rm else 0
            out[o + 1] = ((val & g_mask) >> gs) * 255 // gm if gm else 0
            out[o + 2] = ((val & b_mask) >> bs) * 255 // bm if bm else 0
        out[o + 3] = ((val & a_mask) >> as_) * 255 // am if am else 255
    return Image.frombytes("RGBA", (width, height), bytes(out))


def png_from_ddj(source, *, max_edge, max_bytes, square=False):
    with source.open("rb") as stream:
        raw = stream.read(MAX_DDJ_BYTES + 1)
    return png_from_ddj_bytes(raw, max_edge=max_edge, max_bytes=max_bytes, square=square)


def png_from_ddj_bytes(raw, *, max_edge, max_bytes, square=False):
    return _png_bytes(ddj_image(raw, max_edge=max_edge, square=square), max_bytes)


def ddj_image(raw, *, max_edge, square=False):
    from PIL import Image

    if len(raw) > MAX_DDJ_BYTES or not raw.startswith(DDJ_HEADER):
        raise ValueError("unsupported client texture")
    payload = raw[20:]
    if payload.startswith(b"DDS "):
        return dds_image(payload, max_edge=max_edge, square=square)
    # Some Silkroad UI .ddj assets (e.g. interface/loading/gauge_loading.ddj) wrap JPEG/PNG/BMP directly.
    if payload.startswith((b"\xff\xd8\xff", b"\x89PNG\r\n\x1a\n", b"BM")):
        try:
            with Image.open(io.BytesIO(payload)) as image:
                width, height = image.size
                if not 1 <= min(width, height) <= max(width, height) <= max(max_edge, 4096) or (square and width != height):
                    raise ValueError("unsupported texture dimensions")
                rgba = image.convert("RGBA")
        except (OSError, ValueError) as exc:
            raise ValueError("unsupported client texture") from exc
        if max(rgba.width, rgba.height) > max_edge:
            rgba.thumbnail((max_edge, max_edge), Image.Resampling.LANCZOS)
        return rgba
    raise ValueError("unsupported client texture")


def dds_image(raw, *, max_edge, square=False):
    from PIL import Image

    if not 128 <= len(raw) <= MAX_DDJ_BYTES or not raw.startswith(b"DDS "):
        raise ValueError("unsupported client texture")
    height, width = unpack_from("<II", raw, 12)
    if not 1 <= min(width, height) <= max(width, height) <= max(max_edge, 4096) or (square and width != height):
        raise ValueError("unsupported texture dimensions")
    # DXT2 / DXT4 share identical block layout with DXT3 / DXT5, only premultiplied by alpha.
    fourcc = raw[84:88]
    premultiplied = fourcc in (b"DXT2", b"DXT4")
    patched = raw[:84] + (b"DXT3" if fourcc == b"DXT2" else b"DXT5") + raw[88:] if premultiplied else raw
    try:
        with Image.open(io.BytesIO(patched), formats=["DDS"]) as image:
            rgba = _unpremultiply_rgba(image) if premultiplied else image.convert("RGBA")
    except (NotImplementedError, OSError):
        rgba = _decode_uncompressed_dds(raw, width, height)
    if max(rgba.width, rgba.height) > max_edge:
        rgba.thumbnail((max_edge, max_edge), Image.Resampling.LANCZOS)
    return rgba


def png_from_dds_bytes(raw, *, max_edge, max_bytes):
    return _png_bytes(dds_image(raw, max_edge=max_edge), max_bytes)


def _png_bytes(image, max_bytes):
    from PIL import Image

    cur = image
    for _ in range(3):
        output = io.BytesIO()
        cur.save(output, format="PNG", compress_level=1)
        png = output.getvalue()
        if len(png) <= max_bytes:
            return png
        output = io.BytesIO()
        cur.save(output, format="PNG", optimize=True)
        png = output.getvalue()
        if len(png) <= max_bytes:
            return png
        cur = cur.resize((max(1, cur.width // 2), max(1, cur.height // 2)), Image.Resampling.LANCZOS)
    raise ValueError("converted texture exceeds the PNG size limit")


def atomic_write(path, data):
    with NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        temp = Path(stream.name)
        try:
            stream.write(data)
            stream.close()
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)
