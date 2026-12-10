# 0003: Code is the source of truth; layout is a sidecar

**Status:** accepted

Mermaid text owns semantics. Geometry lives in a trailing `%% @alpana v1 … %% @end` comment block
(deflate + base64, spec Appendix E). Canvas edits become minimal text edits via the CST; moves and
resizes only change the sidecar. Position is semantic only for Grid cells, Block column spans and
DataChart values.
