#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Makes the .3dm fixtures of Torno's Rhino import tests with McNeel's MIT-licensed rhino3dm package.

    pip install rhino3dm==9.2.0
    python3 make_3dm.py
"""
import pathlib

import rhino3dm as r

HERE = pathlib.Path(__file__).resolve().parent


def box(m, name, lo, hi, layer=0):
    a = r.ObjectAttributes()
    a.Name = name
    a.LayerIndex = layer
    brep = r.Brep.CreateFromBox(r.BoundingBox(r.Point3d(*lo), r.Point3d(*hi)))
    m.Objects.AddBrep(brep, a)


def model():
    m = r.File3dm()
    m.Settings.ModelUnitSystem = r.UnitSystem.Millimeters
    for name, visible in [("Default", True), ("Off", False)]:
        layer = r.Layer()
        layer.Name = name
        layer.IsVisible = visible
        m.Layers.Add(layer)
    return m


def save(m, name):
    assert m.Write(str(HERE / name), 8), name
    print(name, (HERE / name).stat().st_size)


m = model()
box(m, "Block", (0, 0, 0), (10, 20, 30))
save(m, "block.3dm")

m = model()
box(m, "Seen", (0, 0, 0), (2, 3, 4))
box(m, "Unseen", (5, 0, 0), (6, 1, 1), layer=1)
save(m, "pair.3dm")
