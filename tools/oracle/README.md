# Oracle

Renders `.mmd` files with the pinned `mmdc` (mermaid-cli 12.2.0, Mermaid overridden to 12.3.0).

    cd tools/oracle && npm ci      # one-time
    cargo xtask oracle             # runs the ignored `oracle` tests

Without `node_modules` the oracle tests SKIP locally. Set `ALPANA_REQUIRE_ORACLE=1` (CI does)
to turn a missing oracle into a failure.
