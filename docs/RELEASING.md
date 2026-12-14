# Releasing Alpana

Alpana ships as a Developer ID signed and notarized disk image for Apple Silicon Macs (arm64, macOS 12 or later; ADR-0018). Direct download only: the Mac App Store needs a sandbox and is not planned (spec Q2).

## Steps

1. `git pull`, then `cargo xtask ci`. It runs fmt, clippy, tests, `cargo deny` (skipped when not installed), the `mmdc` oracle and the release build with the `minos` check. All of it must pass.
2. Sign the bundle with the hardened runtime:
   `ALPANA_SIGN_IDENTITY="Developer ID Application: Ravi Subramaniam (XU8XWLY8Q9)" cargo xtask bundle`
3. Build the disk image: `ALPANA_SIGN_IDENTITY=... cargo xtask dmg` writes `target/bundle/Alpana-<version>.dmg`.
4. Notarize and staple: `cargo xtask notarize`. It submits the image with the `alpana-notary` notarytool keychain profile (override with `ALPANA_NOTARY_PROFILE`), waits for the verdict and runs `stapler staple` and `stapler validate`. The profile is created once with `xcrun notarytool store-credentials`; the app-specific password never goes into the repository or a chat.
5. Check the result on a clean machine or account: `spctl -a -vv -t install Alpana-<version>.dmg` must say "accepted, source=Notarized Developer ID". Open the app from the mounted image.
6. Tag `v<version>`, push the tag and attach the image and the release notes (`docs/RELEASE_NOTES_<version>.md`) to a GitHub release. Publishing is the owner's decision.

## Before the first release

- Run a trademark and App Store name search for "Alpana" (spec Q1) and settle the domain.
- The AWS icons are bundled by owner decision (2026-12-14, spec O5); no written AWS permission is on file.
- By-eye checks that need a person: the document icon in Finder, the welcome animation timing, an exported PDF in Preview.app, and a VoiceOver pass over the canvas, Code tab and inspector.
- The DMG has no background artwork yet (spec Appendix F lists `dmg/background.png`).
