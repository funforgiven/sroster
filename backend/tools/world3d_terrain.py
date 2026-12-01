"""Compose one outdoor region's native tile colors and optional baked lightmap."""

import base64
from collections import Counter
import io
from pathlib import PurePosixPath

from client_textures import MAX_DDJ_BYTES, ddj_image, dds_image


PIXELS_PER_CELL = 16
TEXTURE_REPEAT_CELLS = 8
MAX_TILE_LAYERS = 128
MAX_SURFACE_BYTES = 768 * 1024


def bake_surface(grid_size, tile_ids, tile_refs, read_tile, lightmap_dds=None):
    from PIL import Image, ImageChops

    if not 2 <= grid_size <= 97 or len(tile_ids) != grid_size ** 2:
        return None

    step = PIXELS_PER_CELL
    repeat = TEXTURE_REPEAT_CELLS
    period = step * repeat
    tiles = {}
    for tile_id, _count in Counter(tile_ids).most_common(MAX_TILE_LAYERS):
        source = tile_refs.get(str(tile_id))
        if source is None:
            continue
        try:
            raw = read_tile(PurePosixPath(source), MAX_DDJ_BYTES)
            image = ddj_image(raw, max_edge=1024).convert("RGB")
            layer = image.resize((period, period), Image.Resampling.LANCZOS)
        except (OSError, ValueError):
            continue
        # A layer repeats every eight cells, with a common origin throughout the region.
        tiles[tile_id] = [
            layer.crop((x, y, x + step, y + step))
            for y in range(0, period, step) for x in range(0, period, step)
        ]
    if not tiles:
        return None

    cells = grid_size - 1
    edge = cells * step
    surface = Image.new("RGB", (edge, edge), (128, 128, 128))
    gradient = bytes(round(255 * (x + 0.5) / step) for x in range(step)) * step
    blend_x = Image.frombytes("L", (step, step), gradient)
    blend_y = blend_x.transpose(Image.Transpose.TRANSPOSE)

    for y in range(cells):
        for x in range(cells):
            at = y * grid_size + x
            corner_ids = (tile_ids[at], tile_ids[at + 1], tile_ids[at + grid_size], tile_ids[at + grid_size + 1])
            layers = [tiles.get(tile_id) for tile_id in corner_ids]
            fallback = next((layer for layer in layers if layer is not None), None)
            if fallback is None:
                continue
            phase = (y % repeat) * repeat + x % repeat
            a, b, c, d = [(layer or fallback)[phase] for layer in layers]
            if a is b is c is d:
                cell = a
            else:
                lower = Image.composite(b, a, blend_x)
                upper = Image.composite(d, c, blend_x)
                cell = Image.composite(upper, lower, blend_y)
            surface.paste(cell, (x * step, y * step))

    baked_light = False
    if lightmap_dds is not None:
        try:
            light = dds_image(lightmap_dds, max_edge=512).convert("L")
            light = light.resize(surface.size, Image.Resampling.BILINEAR)
            # Preserve ambient visibility when combining the baked shadow with live illumination.
            light = light.point(lambda value: round(97 + value * (158 / 255)))
            surface = ImageChops.multiply(surface, light.convert("RGB"))
            baked_light = True
        except (OSError, ValueError):
            pass

    for quality in (90, 76, 64):
        output = io.BytesIO()
        surface.save(output, format="JPEG", quality=quality, subsampling=0, optimize=True)
        if output.tell() <= MAX_SURFACE_BYTES:
            return {
                "jpeg": base64.b64encode(output.getvalue()).decode("ascii"),
                "edge": edge,
                "tile_count": len(tiles),
                "missing_tile_count": len(set(tile_ids) - tiles.keys()),
                "baked_light": baked_light,
            }
    return None
