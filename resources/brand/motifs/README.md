# Motifs

Original, generated artwork (spec F.5): `kolam-lotus` (the Hrudaya Kamalam kolam), `creeper-border`, `rings`, `dot-chain` and `rice-sheaf`. Nature and geometric forms only. Each has a light variant (`<name>.svg`, for rice-paper surfaces) and a dark one (`<name>-dark.svg`, for earth surfaces). Strokes use round caps and joins with 90-110 % width variation; colours come from `../tokens.json`.

Regenerate with `python3 build_motifs.py` (pure Python, no packages).

Motifs are decoration. They never carry meaning in the UI and never appear in exported files (F.11). Pre-tessellated canvas meshes are not committed; they are produced from these SVGs.
