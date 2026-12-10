# nodalia-cam

Nodalia's own 2.5D milling engine, std only. It turns outlines and hole positions into toolpaths
and the toolpaths into G-code.

- `facing`: zigzag lines over a rectangle.
- `contour`: along an outline, inside, outside or on it.
- `pocket`: concentric rings from the wall inward, islands left standing.
- `drill`: peck drilling.
- `post`: ISO and GRBL G-code (modal words, millimetres, absolute).

Maturity: experimental. Toolpaths are straight segments (the caller flattens arcs), entry is a
plain plunge, only a flat cutter is modelled, and there is no stock or machine simulation. The
tests sample the pocket and check no point is left uncut and no wall or island is gouged; they do
not compare against any commercial CAM system. Nothing in the app calls this crate yet.

Clean room: the offset is written from the textbook construction (move each edge aside, close
right turns with an arc, cut at crossings, keep the pieces at full distance from the outline).
