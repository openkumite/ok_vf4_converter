# Evolution model polygons

Verified against the USA Evolution executable, SLUS-20616.

The word-indexed path `put_dc_poly` at `0x1e5500` dispatches command kinds 6, 7, 8 and 9
to flat, Gouraud, flat textured and Gouraud textured polygon readers.
The normal readers are `0x1e68d0`, `0x1e65b0`, `0x1e66c0`, and
`0x1e63a0`, respectively. Each accepts three or four vertices and calls
`El3D_dc_pnt3` (`0x39dd20`) or `El3D_dc_pnt4` (`0x39dcd0`).
The vertices retain their perimeter order. `El3D_draw_prim_any` at
`0x399034` emits GS primitive 5 (triangle fan); the specialized textured
Gouraud path also selects primitive 5 at `0x399c30`.

The byte-indexed path is different: `cmd_prim_poly_ft` at `0x1d7590`
passes byte indices to `glexVbufDrawElements` (`0x2f1d50`), with mode 1
(strip), including strips longer than four vertices. The converter must keep
the compact format's existing strip/fan selection separate from the word
format's polygon outlines. A full rendered check of Akira, Brad, Aoi and Lau
caught this distinction; treating their strips as fans visibly tears the mesh.

The previous converter treated even kinds in both formats as triangle strips. A word-indexed quad
with indices `[0,1,2,3]` became `[0,1,2], [2,1,3]`, overlapping half of
the surface and leaving a hole. All four word-indexed kinds now become
`[0,1,2], [0,2,3]`. This also preserves UV interpolation over the correct
diagonal. Byte-indexed even kinds retain triangle strip expansion.

The raw training stage `VF4FILES/STAGE/EVOPS2_ST_TRA1.PLY` contains
perimeter quads in kind 8, including objects 584 and 1000. Object 1000
belongs to display group 0, used by Training Room 1. These surfaces are
covered by a real-disc regression test; synthetic tests cover every kind
with both index widths and check each format's winding and area.

This fixes polygon topology. It does not establish parity for stage lighting,
reflections, transparency, animation, or effects.
