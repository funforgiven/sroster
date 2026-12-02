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


def _tile_crops(image, step, repeat):
    from PIL import Image

    period = step * repeat
    layer = image.resize((period, period), Image.Resampling.LANCZOS)
    return [
        layer.crop((x, y, x + step, y + step))
        for y in range(0, period, step) for x in range(0, period, step)
    ]


def bake_surface(grid_size, tile_ids, tile_refs, read_tile, lightmap_dds=None, texture_scales=None):
    from PIL import Image, ImageChops

    if not 2 <= grid_size <= 97 or len(tile_ids) != grid_size ** 2:
        return None

    step = PIXELS_PER_CELL
    repeat = TEXTURE_REPEAT_CELLS
    use_scales = isinstance(texture_scales, list) and len(texture_scales) == grid_size ** 2

    # Base repeat=8 plus optional denser repeat=4 when native upper texture-scale bits are nonzero.
    tiles = {}
    scaled_tiles = {}
    for tile_id, _count in Counter(tile_ids).most_common(MAX_TILE_LAYERS):
        source = tile_refs.get(str(tile_id))
        if source is None:
            continue
        try:
            raw = read_tile(PurePosixPath(source), MAX_DDJ_BYTES)
            image = ddj_image(raw, max_edge=1024).convert("RGB")
        except (OSError, ValueError):
            continue
        tiles[tile_id] = _tile_crops(image, step, repeat)
        if use_scales:
            scaled_tiles[tile_id] = _tile_crops(image, step, repeat // 2)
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
            corner_indices = (at, at + 1, at + grid_size, at + grid_size + 1)
            corner_ids = [tile_ids[idx] for idx in corner_indices]
            corner_crops = []
            fallback = None
            for idx, tid in zip(corner_indices, corner_ids):
                dense = use_scales and texture_scales[idx] >= 16 and tid in scaled_tiles
                if dense:
                    rep = repeat // 2
                    crop = scaled_tiles[tid][(y % rep) * rep + (x % rep)]
                elif tid in tiles:
                    crop = tiles[tid][(y % repeat) * repeat + (x % repeat)]
                else:
                    crop = None
                if crop is not None and fallback is None:
                    fallback = crop
                corner_crops.append(crop)
            if fallback is None:
                continue
            a, b, c, d = [crop or fallback for crop in corner_crops]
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
            # Preserve warm ambient floor while keeping Silkroad's directional sun-shadow contrast.
            light = light.point(lambda value: round(92 + value * (163 / 255)))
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
