"""Draws the app's logo, a white knob in a ring of every colour, into icon.ico and icon.png beside this file.

Needs numpy and Pillow. Run it after changing the drawing, then build the app again.
"""
from pathlib import Path

import numpy as np
from PIL import Image

SIZES = (256, 128, 64, 48, 40, 32, 24, 20, 16)
RING = np.array(
    [(255, 70, 86), (255, 170, 50), (240, 226, 70), (46, 222, 132), (50, 214, 238), (70, 138, 255),
     (176, 92, 255), (255, 78, 178), (255, 70, 86)], float)


def fade(top, bottom, t):
    return np.array(top, float) * (1 - t[..., None]) + np.array(bottom, float) * t[..., None]


def logo(size):
    small = size <= 32  # Thicker shapes and no glow, to stay readable.
    n = size * max(4, -(-1024 // size))  # Drawn large on a 256-wide grid, then averaged down.
    axis = (np.arange(n) + 0.5) / n * 256
    gx, gy = np.meshgrid(axis, axis)
    zoom = 1.12 if small else 1.0
    x, y = (gx - 128) / zoom + 128, (gy - 128) / zoom + 128
    colour, alpha = np.zeros((n, n, 3)), np.zeros((n, n))

    def lay(mask, paint):
        nonlocal colour, alpha
        under = alpha * (1 - mask)
        alpha = mask + under
        colour = (np.asarray(paint, float) * mask[..., None] + colour * under[..., None]) \
            / np.maximum(alpha, 1e-6)[..., None]

    def inside(distance, pixel=256 / n / zoom):
        return np.clip(0.5 - distance / pixel, 0, 1)

    # The dark rounded tile, with a faint lighter rim.
    qx, qy = abs(gx - 128) - 66, abs(gy - 128) - 66
    edge = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - 56
    tile = inside(edge, 256 / n)
    lay(tile, fade((44, 48, 60), (20, 21, 27), gy / 256))
    lay(np.clip(1 - abs(edge + 1.5) / 1.5, 0, 1) * 0.5, fade((92, 98, 118), (44, 47, 58), gy / 256))

    # The ring, red at the top.
    from_centre = np.hypot(x - 128, y - 128)
    turn = (np.arctan2(y - 128, x - 128) / (2 * np.pi) + 0.25) % 1 * (len(RING) - 1)
    stop = np.clip(turn.astype(int), 0, len(RING) - 2)
    part = (turn - stop)[..., None]
    hues = RING[stop] * (1 - part) + RING[stop + 1] * part
    width = 30 if small else 24
    ring = abs(from_centre - 92 + width / 2) - width / 2
    if not small:
        lay(0.38 * np.exp(-np.maximum(ring, 0) / 10) * tile, hues)
    lay(inside(ring) * tile, hues)

    # The knob, its shadow and its pointer.
    radius = 46 if small else 50
    if not small:
        shadow = np.maximum(np.hypot(x - 128, y - 133) - radius, 0)
        lay(0.45 * np.clip(1 - shadow / 12, 0, 1), (0, 0, 0))
    lay(inside(from_centre - radius), fade((255, 255, 255), (212, 216, 226), np.clip((y - 78) / 100, 0, 1)))
    ux, uy = np.cos(np.radians(-50)), np.sin(np.radians(-50))
    start, end = (8, radius - 13) if small else (18, radius - 14)
    along = np.clip((x - 128) * ux + (y - 128) * uy, start, end)
    pointer = np.hypot(x - 128 - along * ux, y - 128 - along * uy) - (8 if small else 5.5)
    lay(inside(pointer), (30, 32, 40))

    k = n // size
    a = alpha.reshape(size, k, size, k).mean((1, 3))
    c = (colour * alpha[..., None]).reshape(size, k, size, k, 3).mean((1, 3)) / np.maximum(a, 1e-6)[..., None]
    return Image.fromarray(np.dstack([c.clip(0, 255), a * 255]).round().astype(np.uint8), "RGBA")


if __name__ == "__main__":
    first, *rest = [logo(size) for size in SIZES]
    first.save(Path(__file__).with_name("icon.ico"), sizes=[(s, s) for s in SIZES], append_images=rest)
    first.save(Path(__file__).with_name("icon.png"))
