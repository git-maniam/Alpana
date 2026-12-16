# ADR-0028: Windows installer

Status: accepted (2026-12-16)

## Context

The Windows 11 build ships as a portable zip, with no Start menu entry and no file
associations. There is no code-signing certificate.

## Decision

- `cargo xtask installer` compiles `resources/windows/alpana.iss` with Inno Setup 6 over the
  portable folder. Inno Setup is free and builds unsigned installers.
- The install is per user (`PrivilegesRequired=lowest`): no administrator prompt.
- `.mmd`, `.mermaid` and `.alpdiag` are registered for the current user as an optional task,
  through `OpenWithProgids`, so another app's existing choice is not overwritten.
- MSIX was rejected: it needs a trusted signature to install.
- The installer is not part of `cargo xtask ci`.

## Consequences

- SmartScreen warns on first run until the files are signed.
- Where another app already handles an extension, the user picks Alpana under "Open with".
- Opening a second file starts a second Alpana window, not a new tab.
- Markdown files are not associated.
