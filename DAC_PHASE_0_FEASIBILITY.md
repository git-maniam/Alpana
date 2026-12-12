# Diagram as Code: phase 0 feasibility

Status: investigation started. This is repository evidence and a proposed test plan, not an approval or a claim that isolation works. The governing roadmap and security requirements are in [the multi-engine specification](ALPANA_MULTI_ENGINE_DIAGRAM_AS_CODE_SPEC.md).

## Existing project evidence

| Area | Finding | Consequence for the prototype |
| --- | --- | --- |
| Platform | [README](README.md#requirements) and [ADR 0002](docs/adr/0002-minimum-macos-and-universal-binary.md) specify macOS 10.12 on Intel, 11.0 on Apple Silicon, and a Universal 2 binary. | Test any proposed helper on both architectures and the supported minimum OS versions. If the helper cannot support a target, disable the feature there; do not silently raise Alpana's minimum. |
| Packaging | [xtask](xtask/src/main.rs) builds two slices and combines them with `lipo`. Its bundle copies the main binary and icon, generates the plist, and signs ad hoc by default or with `ALPANA_SIGN_IDENTITY`. The observed `codesign` invocation supplies no entitlement file or explicit hardened-runtime option. | A separately signed helper, its entitlements, identity, nested signing order and distribution flow remain to be designed and verified; the current bundle recipe is not evidence of a sandbox. |
| Automation | [CI](.github/workflows/ci.yml) runs macOS 14 and macOS 15 Intel jobs and calls `cargo xtask ci`; pushes trigger it for `main`, while pull requests are included. | Hosted CI alone does not cover the minimum OS versions. A push to `DAC` alone does not match the configured push trigger. Signed-device and minimum-OS checks need an explicit plan. |
| Existing cloud support | [README](README.md#status) records Mermaid `architecture-beta` parsing, serialization, edit planning, layout and sidecar work as done, with palette/gallery/inspector and later stages still pending. [alp-icons build script](crates/alp-icons/build.rs) embeds generated packs in the binary; [icon ADR](docs/adr/0014-vector-icons.md) describes registry behavior. | Assess the value of a new Python engine against existing Mermaid cloud support; do not assume provider icons require Python. Verify current user-facing support with a live journey before making product claims. |
| Icon rights | [README](README.md#known-issues) and [enterprise spec O5](docs/ENTERPRISE_HLD_SPEC.md) identify unresolved AWS redistribution terms; the project records GCP icons as Apache-2.0. | Obtain legal/release review for each selected asset and dependency, including Azure and Diagrams-supplied assets. Existing project notes are not a blanket redistribution license. |
| Rendering security | The inspected bundle recipe launches and signs the app; it does not establish a separate Python or Graphviz security boundary. No signed sandbox experiment was performed in this investigation. | Treat network, filesystem, resource and descendant-process isolation as unverified release blockers. Process separation alone is insufficient. |

## Proposed isolation spike

This is an experiment plan only. No helper or runtime is currently enabled by this document.

1. Agree on a small typed fixture (fixed nodes and edges with literal labels) and a versioned, length-bounded request/response protocol. The parent sends data bytes, not arbitrary Python, paths or shell commands. Parent independently validates response type, size and provenance.
2. Build a separately sandboxed signed helper candidate, with no network or user-document entitlement, using explicitly transferred bytes. Use direct execution with fixed executable paths and arguments if a child renderer is needed. Design and check descendant isolation separately; do not assume helper sandbox settings cover every child or OS version.
3. Exercise a simple successful rendering and then denial attempts: network access, reading/writing outside a private workspace, inherited environment/secrets, arbitrary paths and command injection, opening a URL or external asset, and attempts from descendants. Confirm denial through observable outcomes and signed entitlement inspection, not exit status alone.
4. Exercise timeouts, cancellation and repeated jobs; verify the entire process tree terminates and the private workspace is cleaned. Probe memory, CPU, process count, input/output and stderr limits, including oversized, malformed and adversarial inputs. Record actual enforcement mechanism and limits for each platform; if a limit cannot be enforced, record it as a failure.
5. Test crashed helper, malformed/forged/stale response, missing runtime and unavailable isolation. Verify the parent rejects results, preserves the source and previous preview, and never falls back to unrestricted execution. Treat generated artifacts as untrusted; separately test SVG sanitization or use a bounded raster format.
6. Repeat using real signed distribution candidates on Intel and Apple Silicon, including each supported minimum OS and current OS, and applicable Developer ID/App Store channels. Capture commands, OS/build versions, signatures and entitlements, assertions, denial evidence and observed limits. Notarization and distribution requirements remain to be established.

Exit requires platform/security review of reproducible evidence, plus the owner-approved ADR and pilot subset identified in the specification. A failed or unavailable boundary keeps rendering disabled. Actual supported versions and distribution channels remain open until tested.

## Decisions and remaining work

- Product owner: confirm the intended architecture-diagram use cases, whether existing Mermaid cloud work is sufficient, and whether generated read-only Python meets the MVP need.
- Maintainers: approve or reject the managed-document source-of-truth exception and a bounded pilot catalog before integration.
- Platform and security owners: demonstrate the helper boundary, resource limits and signing/distribution approach on supported targets; arrange independent review.
- Legal and release owners: resolve asset and runtime redistribution, notices, version pinning, vulnerability and update processes.
- QA: execute the isolation tests and existing Mermaid save/reopen regressions; record results instead of inferring security from unit tests.

## Verification performed

Read-only inspection of the referenced repository files. No build, signed helper, sandbox, live UI, minimum-OS or security test has been executed for this report.
