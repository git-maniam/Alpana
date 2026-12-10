# 0005: Lossless CST without rowan

**Status:** accepted

`Cst { text, tokens, nodes }` in `alp-mermaid-common`: a token stream whose concatenation equals the
source exactly, plus an arena of statement nodes with leading trivia, built by a shared
`CstBuilder`. An unchanged document is saved from the stored text, so it is byte-identical by
construction.
