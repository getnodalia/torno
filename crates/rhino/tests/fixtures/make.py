#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Makes the .3dm fixtures of the reader's tests with McNeel's MIT-licensed rhino3dm package.

    pip install rhino3dm==9.2.0
    python3 make.py
"""
import pathlib
import struct
import uuid
import zlib

import rhino3dm as r

HERE = pathlib.Path(__file__).parent


def model(units):
    m = r.File3dm()
    m.Settings.ModelUnitSystem = units
    return m


def layer(m, name, visible=True):
    new = r.Layer()
    new.Name = name
    new.IsVisible = visible
    m.Layers.Add(new)
    return len(m.Layers) - 1


def attributes(layer_index, name=""):
    a = r.ObjectAttributes()
    a.LayerIndex = layer_index
    a.Name = name
    return a


def plane(x, y=0.0, z=0.0):
    return r.Plane(r.Point3d(x, y, z), r.Vector3d(1, 0, 0), r.Vector3d(0, 1, 0))


def box(x0, y0, z0, x1, y1, z1):
    return r.Brep.CreateFromBox(r.BoundingBox(r.Point3d(x0, y0, z0), r.Point3d(x1, y1, z1)))


def square(x0, y0, x1, y1, clockwise=False):
    corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    if clockwise:
        corners.reverse()
    line = r.Polyline()
    for x, y in corners + corners[:1]:
        line.Add(x, y, 0.0)
    return line.ToPolylineCurve()


def save(m, name, version=8):
    assert m.Write(str(HERE / name), version), name


def solids():
    m = model(r.UnitSystem.Millimeters)
    parts = layer(m, "Parts")
    m.Objects.AddBrep(box(0, 0, 0, 10, 20, 30), attributes(parts, "box"))
    circle = r.Circle(plane(70), 5)
    can = r.Cylinder(circle, 20)
    m.Objects.AddBrep(r.Brep.CreateFromCylinder(can, True, True), attributes(parts, "can"))
    unseen = attributes(parts, "unseen")
    unseen.Visible = False
    m.Objects.AddBrep(box(0, 40, 0, 1, 41, 1), unseen)
    off = layer(m, "Off", visible=False)
    m.Objects.AddBrep(box(0, 50, 0, 1, 51, 1), attributes(off))
    save(m, "solids.3dm")


def rounds():
    m = model(r.UnitSystem.Millimeters)
    parts = layer(m, "Parts")
    m.Objects.AddBrep(r.Brep.CreateFromSphere(r.Sphere(r.Point3d(40, 0, 0), 10)), attributes(parts, "ball"))
    cone = r.Cone(plane(90), 10, 5)
    m.Objects.AddBrep(r.Brep.CreateFromCone(cone, True), attributes(parts, "cone"))
    ring = r.Torus(plane(120), 10, 2)
    m.Objects.AddBrep(r.Brep.CreateFromTorus(ring), attributes(parts))
    save(m, "rounds.3dm")


def old():
    m = model(r.UnitSystem.Inches)
    parts = layer(m, "Old")
    m.Objects.AddBrep(box(0, 0, 0, 1, 2, 3), attributes(parts, "block"))
    circle = r.Circle(plane(10), 1)
    m.Objects.AddBrep(r.Brep.CreateFromCylinder(r.Cylinder(circle, 2), True, True), attributes(parts, "pin"))
    save(m, "version4.3dm", 4)


def extrusions():
    m = model(r.UnitSystem.Centimeters)
    parts = layer(m, "Profiles")
    holed = r.Extrusion.Create(square(0, 0, 10, 10), 5.0, True)
    assert holed.AddInnerProfile(square(2, 2, 4, 4, clockwise=True))
    m.Objects.AddExtrusion(holed, attributes(parts, "holed"))
    pipe = r.Extrusion.CreatePipeExtrusion(r.Cylinder(r.Circle(plane(20), 3), 10), 2, True, True)
    m.Objects.AddExtrusion(pipe, attributes(parts, "pipe"))
    tube = r.Extrusion.Create(r.Circle(plane(40), 2).ToNurbsCurve(), 4.0, False)
    m.Objects.AddExtrusion(tube, attributes(parts, "open tube"))
    save(m, "extrusions.3dm")


def mitred():
    """The holed profile with its far end cut aslant.

    rhino3dm cannot set a mitre, so the two fields are written into the file by hand: the flag of the end and its
    normal (0.28, 0, 0.96), which raise no point of the end above the path and drop x = 10 by 10 * 7/24.
    """
    m = model(r.UnitSystem.Centimeters)
    holed = r.Extrusion.Create(square(0, 0, 10, 10), 5.0, True)
    assert holed.AddInnerProfile(square(2, 2, 4, 4, clockwise=True))
    m.Objects.AddExtrusion(holed, attributes(layer(m, "Profiles"), "mitred"))
    save(m, "mitred.3dm")

    path = HERE / "mitred.3dm"
    data = bytearray(path.read_bytes())
    anonymous = struct.pack("<I", 0x40008000)

    def end(at):
        return at + 12 + struct.unpack_from("<q", data, at + 4)[0]

    # The extrusion's class id, its anonymous chunk, and in that the profile object.
    chunk = data.index(anonymous, data.index(bytes.fromhex("7531f536b872474dbf1fb4e6fc24f4b9")))
    body, profile_end = chunk + 12, end(chunk + 20)
    # Path (48), path interval (16) and up vector (24) come before the flags and normals.
    flags = profile_end + 88
    assert data[flags : flags + 50] == bytes(50)
    cache = data.index(anonymous, flags + 50)

    def check_sum():
        # Of the chunk's own bytes: its version and the fields between the profile and the mesh cache.
        return struct.pack("<I", zlib.crc32(data[body : body + 8] + data[profile_end:cache]))

    assert data[end(chunk) - 4 : end(chunk)] == check_sum()
    data[flags + 1] = 1
    data[flags + 26 : flags + 50] = struct.pack("<3d", 0.28, 0.0, 0.96)
    data[end(chunk) - 4 : end(chunk)] = check_sum()
    path.write_bytes(bytes(data))

    read = r.File3dm.Read(str(path))
    assert read is not None and next(iter(read.Objects)).Geometry.IsMiteredAtEnd


def blocks():
    m = model(r.UnitSystem.Millimeters)
    parts = layer(m, "Blocks")
    off = layer(m, "Off", visible=False)
    bar = box(0, 0, 0, 1, 2, 3)
    peg = r.Brep.CreateFromCylinder(r.Cylinder(r.Circle(plane(5), 1), 2), True, True)
    index = m.InstanceDefinitions.Add("pair", "", r.Point3d(0, 0, 0), [bar, peg], [attributes(parts, "bar"), attributes(parts)])
    definition = m.InstanceDefinitions.FindIndex(index)

    def place(rows, name, layer_index=parts):
        t = r.Transform(1.0)
        for i in range(3):
            for j in range(4):
                setattr(t, f"M{i}{j}", float(rows[i][j]))
        use = r.InstanceReferenceGeometry(definition.Id, t)
        m.Objects.AddInstanceObject(use, attributes(layer_index, name))

    place([[1, 0, 0, 100], [0, 1, 0, 0], [0, 0, 1, 0]], "moved")
    place([[-1, 0, 0, 0], [0, 1, 0, 100], [0, 0, 1, 0]], "mirrored")
    place([[2, 0, 0, 200], [0, 3, 0, 0], [0, 0, 1, 0]], "stretched")
    place([[1, 0, 0, 300], [0, 1, 0, 0], [0, 0, 1, 0]], "", off)
    save(m, "blocks.3dm")


def nested():
    """A block of two uses of another block, and a layer under a hidden one."""
    m = model(r.UnitSystem.Millimeters)
    off = layer(m, "Off", visible=False)
    under = r.Layer()
    under.Name = "Under"
    under.ParentLayerId = m.Layers.FindIndex(off).Id
    m.Layers.Add(under)
    under = len(m.Layers) - 1
    parts = layer(m, "Parts")

    def moved(x, y=0.0):
        t = r.Transform(1.0)
        t.M03, t.M13 = float(x), float(y)
        return t

    def define(name, geometry):
        index = m.InstanceDefinitions.Add(name, "", r.Point3d(0, 0, 0), geometry, [attributes(parts) for _ in geometry])
        return m.InstanceDefinitions.FindIndex(index).Id

    unit = define("unit", [box(0, 0, 0, 1, 1, 1)])
    two = define("two", [r.InstanceReferenceGeometry(unit, moved(10)), r.InstanceReferenceGeometry(unit, moved(20))])
    m.Objects.AddInstanceObject(r.InstanceReferenceGeometry(two, moved(0, 100)), attributes(parts))
    m.Objects.AddBrep(box(0, 0, 0, 1, 1, 1), attributes(under, "under"))
    save(m, "nested.3dm")

    # The same model with the uses of "unit" turned into uses of "two", which then contains itself. rhino3dm will
    # not make such a model; only the reference's definition id (after its version byte) is changed.
    data = (HERE / "nested.3dm").read_bytes()
    before, after = (b"\x10" + uuid.UUID(str(i)).bytes_le for i in (unit, two))
    assert data.count(before) == 2
    (HERE / "cycle.3dm").write_bytes(data.replace(before, after))


def surfaces():
    m = model(r.UnitSystem.Millimeters)
    parts = layer(m, "Skins")
    ball = r.Sphere(r.Point3d(0, 0, 0), 4).ToBrep().Surfaces[0].ToNurbsSurface()
    m.Objects.AddSurface(ball, attributes(parts, "shell"))
    sheet = r.NurbsSurface.Create(3, False, 2, 2, 2, 2)
    for i, x in enumerate((0, 10)):
        for j, y in enumerate((0, 20)):
            sheet.Points.SetPoint(i, j, r.Point3d(x + 20, y, 0))
    sheet.KnotsU.CreateUniformKnots(10)
    sheet.KnotsV.CreateUniformKnots(20)
    m.Objects.AddSurface(sheet, attributes(parts, "plate"))
    save(m, "surfaces.3dm")


for make in (solids, rounds, old, extrusions, mitred, blocks, nested, surfaces):
    make()
for made in sorted(HERE.glob("*.3dm")):
    print(made.name, made.stat().st_size)
