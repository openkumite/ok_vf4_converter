# Evolution Island sand (SLUS-20616)

UMI uses sand, unlike the original VF4 Island water stage. Static stage geometry
does not contain its fighting surface. The former collision-plane fallback
was therefore wrong for EVOPS2_ST_UMI.

The converter rebuilds the initial surface in Rust from init_sand_grd_data
(0x284660), calc_normal (0x284410), and ps2MakeSandGrd (0x281e40). It reads
the radial profile at 0x4504a0, sparse 104-grid depressions at 0x552110,
normal-neighbor pairs at 0x552df0, material/light at 0x4503c0, and UV scales
at 0x4503b0/0x4503b8. Geometry is a 76x76 grid starting at -5.25; the draw
uses two overlapping 38-column strips and 75 rows (74x74 cells). Odd rows
change strip order and UV staggering. Native f32 reconstruction differs from
EE arithmetic by a few millionths, checked with a 0.00005 tolerance.

The texture lookup is `_STG__efumi_tex08`: entry named `efumi_tex08` in
EVOEF_UMI.TEX. Alpha zero in the vertex buffer is not transparency here: the
original disables blending. The export is opaque with lit vertex colors.

Live pointers: positions 0x788bc0, UVs 0x788bb8, colors 0x788bb0. Tests use
38 samples outside existing footprints and their normal neighborhoods. Edge
rows in the original can read outside the grid during normal calculation;
the export keeps a defined neutral border instead. Runtime deformation,
foot contact height, sand particles and exact edge lighting remain open.
