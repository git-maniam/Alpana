# Alpana remaining work

Reviewed 2026-12-18. This list organizes the outstanding work recorded in the linked sources. Older milestone logs describe historical states and need checking against later work before an item is implemented. An unchecked item is not a claim that a defect remains unfixed.

## 1. Release-critical verification

- [x] **BUG-018:** On 2026-12-18, the workspace macOS bundle preserved added objects and a connector for Flowchart, Event Modeling and Block through save, close and reopen. Immediate canvas edits were also saved and reopened in each kind. Source and canvas were checked. [QA handoff](qa/REMAINING_WORK_SPEC.md)
- [ ] **BUG-001:** Exercise red close, menu Quit, Cmd-Q and Dock Quit with multiple dirty tabs. Cover Save, Don't Save, Cancel, canceled and failed Save As, and system shutdown. [QA handoff](qa/REMAINING_WORK_SPEC.md)
  - 2026-12-18: Cmd-Q with multiple dirty tabs left Alpana running. A process sample showed the main thread waiting for a macOS alert response. UI automation could not inspect or answer that alert, so the prompt contents and outcomes are unverified. `cargo test -p alp-app termination_is_canceled_and_queues_a_close_request` passed, covering the delegate queue only.
- [x] **BUG-016:** The workspace bundle's native Open dialog selected and opened temporary `.mmd`, `.mermaid` and `.md` diagrams on 2026-12-18. [QA handoff](qa/REMAINING_WORK_SPEC.md)
- [ ] **BUG-017:** Verify Finder Open With and double-click in the intended installed distribution. Registration and signing are separate from an ad-hoc local bundle. [QA handoff](qa/REMAINING_WORK_SPEC.md)
- [ ] **BUG-004:** Check dense architecture labels and contrast at fit zoom in both appearances and explicit themes, plus Gantt labels. [QA handoff](qa/REMAINING_WORK_SPEC.md)
  - 2026-12-18: GCP data-platform corpus example inspected at 57% in light and dark. Nodes and labels are visible, but connector lines cross labels including `reads/writes` and `events`. The light Gantt release-plan starter was legible at 100% by eye. Explicit themes and broader Gantt cases remain unchecked.
  - In progress: Architecture now draws opaque theme-colored backgrounds behind edge labels, after all edge lines. Scene tests, architecture conformance and Clippy pass. The first translucent version was inspected by eye and revised; the final opaque version was rebuilt but has not been checked in the app. Explicit themes and dark-mode visual validation remain.
- [ ] Run the full release verification and required ignored oracle/performance checks with their dependencies, and record actual results. Review the prior audit as historical evidence, not a current test result. [QA handoff](qa/REMAINING_WORK_SPEC.md), [release guide](docs/RELEASING.md)
  - 2026-12-18: `cargo fmt --all -- --check`, offline workspace Clippy with warnings denied, and offline workspace tests passed (2,299 passed, 24 ignored). The separate offline QA runner passed 22/22. `cargo xtask icon-packs --check` and `cargo deny check` passed, the latter with warnings. The full release pipeline, other ignored tests, oracle, signed distribution and live checks remain. Oracle packages are absent.
  - `cargo xtask check-minos` passed for arm64 macOS 12. The ignored `alp-ui` QA suites `qa_ui`, `qa_palette` and `qa_misc` passed all 10 tests. Other ignored cases remain.
  - Oracle dependencies were installed with `npm ci --ignore-scripts` and the Puppeteer headless shell. `ALPANA_REQUIRE_ORACLE=1 cargo xtask oracle` passed, including the cross-diagram corpus test (8 oracle tests passed). Other release checks remain.
- [ ] Before release, perform the documented name/trademark review, assess AWS icon rights, verify the signed and notarized distribution on a clean account, and complete the visual and VoiceOver checks. Publication and tagging require the owner's decision. [Release guide](docs/RELEASING.md), [HLD risks](docs/ENTERPRISE_HLD_SPEC.md#15-open-items-and-risks)

## 2. OpenTofu correctness and coverage

- [ ] Finish the manual export checks, including overwrite/shadow and formatting prompts, draft close behavior, and Mermaid loss confirmation. Check VoiceOver and complete keyboard navigation. The progress log distinguishes checks already completed. [Progress log](OPENTOFU_PROGRESS_LOG.md#in-progress)
- [ ] Verify the new outside-VPC availability-zone field in the running app. Extend to independent target choices only with preservation and round-trip tests. [Progress log](OPENTOFU_PROGRESS_LOG.md#in-progress)
- [ ] Add Google KMS grants per verified service identity and project, with least-privilege role and tests. Keep explicit TODOs when identity is unresolved. [OpenTofu status](docs/OPENTOFU.md#implementation-status-2026-12-18)
- [ ] Add remaining nested encryption targets individually, preserving existing blocks and rejecting conflicts. Verify pinned provider fields, identity and versioned versus versionless key requirements for each target. [OpenTofu status](docs/OPENTOFU.md#implementation-status-2026-12-18)
- [ ] Design and implement multiple IP-target listeners with independent settings, conflict handling and import/round-trip tests. Node-target listeners already support multiple ports. [Progress log](OPENTOFU_PROGRESS_LOG.md#in-progress)
- [ ] Reconstruct Lambda and Auto Scaling target links on import where regeneration is equivalent. Preserve unsupported configurations verbatim. Investigate Azure and Google IP-target variants separately. [OpenTofu status](docs/OPENTOFU.md#implementation-status-2026-12-18)
- [ ] Audit unresolved acceptance and preservation gaps, including `tofu.not_persisted`, old-binary preservation, deprecated attributes, edge ambiguity and provider/topology conditions. Reconcile stale Blocked/Deferred entries against implementation and tests before changing behavior. [Progress log](OPENTOFU_PROGRESS_LOG.md#deferred-owner-step), [OpenTofu evidence](docs/OPENTOFU.md#172-remaining-t1-work-blocking-s1s3-and-t2)
- [ ] Assess the large-diagram Redraw UI-thread delay with a reproducible benchmark before choosing a change. [Progress log](OPENTOFU_PROGRESS_LOG.md#t7-by-eye-keyboard-docs-built-2026-12-18)
  - 2026-12-18: the ignored release-mode 2,000-resource acceptance test passed, reporting review 79.5 ms, apply 236.9 ms and save/reopen 246.3 ms. This measures engine operations and does not establish interactive UI responsiveness.

## 3. Native UX and integration verification

- [ ] Complete BUG-006 export-panel choices, filenames, overwrite, cancel and failure cases. Multi-file icon-pack export is not transactional as a group. [QA handoff](qa/REMAINING_WORK_SPEC.md)
- [ ] Exercise BUG-009/010/011/012 tab overflow, recent files, minimap, labels, About and contrast at varied sizes. [QA handoff](qa/REMAINING_WORK_SPEC.md)
- [ ] Exercise BUG-013/015 external modification/deletion, encoding guidance, file drops and unknown-diagram diagnostics, and QA-018/019 native dialog defaults and status clearing. [QA handoff](qa/REMAINING_WORK_SPEC.md)
- [ ] Run the bundled Free Hand Render preview button with the runtime present and a clean environment. Review icon mapping and remaining fallback icons. [DAC pending work](docs/DAC_SPEC.md#pending-work)
- [ ] Verify live mouse gestures for the 12 ComplexDiag kinds and reconcile remaining gallery badge/polish items against the current app. [ComplexDiag handoff](docs/COMPLEX_DIAG_PLAN.md#resume-work-closed-the-complexdiag-branch-was-merged-into-main-at-05a4b86-and-deleted-its-worktree-is-gone)
- [ ] Scope localization and branding/content alignment (BUG-014). [QA handoff](qa/REMAINING_WORK_SPEC.md)

## 4. Product deferrals and future scope

> **CR-013 (2026-12-19):** the four items below were audited; every deferred item now has a status, evidence and a proposed priority in [docs/CR-013_AUDIT.md](docs/CR-013_AUDIT.md). The boxes stay unchecked until the owner picks which items to build.

- [ ] Audit the per-kind deferred canvas, parser and inspector features against current code, then prioritize separately. The source lists detailed gaps for Sequence, ZenUML, GitGraph, Gantt, Timeline, Journey, Kanban and Event Modeling, plus other shapes. [Specification appendix G.1](Alpana_Specification.md#g1-decisions-that-refine-the-spec)
- [ ] Reconcile older M4/M5 visual, editing and oracle gaps with newer commits and tests. In particular, check whether oracle output containing a rendered syntax error is detected. [Specification appendix G.2](Alpana_Specification.md#g2-status-against-the-milestone-table-17)
  - The historical claim that the oracle ignores rendered error diagrams is stale. `tools/oracle/render.mjs` checks the SVG for syntax-error text and the error role; a malformed Flowchart probe was rejected by the current renderer. Other historical gaps remain to be audited.
- [ ] Reconcile Enterprise HLD open items and the historic step-7 bookmark with later implementation and ADRs. Treat the Mermaid 13 migration as conditional on a version upgrade. [HLD open items](docs/ENTERPRISE_HLD_SPEC.md#15-open-items-and-risks)
- [ ] Review M9 release polish, preview and any owner decisions against current implementation; older plans contain superseded platform and milestone statements. [Execution plan](docs/EXECUTION_PLAN.md#roadmap-m4-to-m9-each-detailed-at-the-start-of-its-milestone), [ADR-0018](docs/adr/0018-alpdiag-and-apple-silicon.md)

## Execution notes

Work in the order above unless a dependency or observed defect changes the order. Record exact commands, environment, results and remaining limits in the relevant source log. Use disposable files for interactive checks. Provider changes need evidence for the pinned versions, positive and conflict tests, and import/save/reopen verification. Do not claim a manual or release check passed without observing it.
