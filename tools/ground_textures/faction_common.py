"""Helpers shared by the faction ground generators (faction_brood, faction_choir, faction_concord).

Only helpers that are bit-identical in every script live here. The blur, luma, noise, Voronoi
and 8-bit writing code differs between the scripts in bit-level detail, so each script keeps its own.
"""
import numpy as np
from PIL import Image


def srgb_to_lin(c):
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(np.float32)


def lin_to_srgb(c):
    c = np.clip(c, 0.0, 1.0)
    return np.where(c <= 0.0031308, 12.92 * c, 1.055 * np.power(c, 1 / 2.4) - 0.055).astype(np.float32)


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return (t * t * (3.0 - 2.0 * t)).astype(np.float32)


def resize_wrap(a, size, pad):
    """Lanczos resize of a periodic H x W or H x W x C array to size x size.

    The input is wrapped by pad pixels before filtering and the margin is cropped after, so the
    filter sees the neighbouring tile at every edge and the result still tiles without a seam.
    """
    a = np.asarray(a, np.float32)
    h = a.shape[0]
    scale = size / h
    padded = np.pad(a, [(pad, pad), (pad, pad)] + [(0, 0)] * (a.ndim - 2), mode="wrap")
    crop = int(round(pad * scale))
    span = size + 2 * crop
    chans = a.shape[2] if a.ndim == 3 else 1
    res = np.empty((span, span, chans), np.float32)
    for c in range(chans):
        src = padded[..., c] if a.ndim == 3 else padded
        im = Image.fromarray(np.ascontiguousarray(src, dtype=np.float32))
        res[..., c] = np.asarray(im.resize((span, span), Image.Resampling.LANCZOS), np.float32)
    res = res[crop:crop + size, crop:crop + size]
    return res if a.ndim == 3 else res[..., 0]
