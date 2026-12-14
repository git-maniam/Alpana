# Wordmark

`alpana-latin-light.svg` (dark ink, for rice-paper surfaces) and `alpana-latin-dark.svg` (rice ink, for earth surfaces) are the Latin "Alpana" wordmark as stroked vector paths with rounded terminals (spec F.7). There is no font dependency. The vermilion dot in the A is the bindu from the kolam icon. Colours come from `../tokens.json`.

Regenerate with `python3 build_wordmark.py` (pure Python, no packages).

## Not yet delivered

- The Bengali wordmark (`alpana-bengali.svg`, আলপনা) is out of scope until the font decision is made (Noto Sans Bengali, Noto Serif Bengali or the system Bangla fonts, spec F.7). It must ship as pre-rendered vector paths, never live text.
- Lockups (`lockup-horizontal.svg`, `lockup-stacked.svg`) wait for the Bengali wordmark.
- Spec F.10 names a single `alpana-latin.svg`; the light and dark variants replace it.
