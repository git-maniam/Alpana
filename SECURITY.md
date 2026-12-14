# Security Policy

## Supported versions

Alpana is pre-1.0. Security fixes go into the latest release and `main`. Older releases are not patched.

| Version | Supported |
| ------- | --------- |
| Latest release (`v0.1.x`) and `main` | Yes |
| Anything older | No |

## Reporting a vulnerability

Please report vulnerabilities **privately**. Do not open a public issue, pull request or discussion for a security problem.

Use GitHub's private vulnerability reporting:
[Report a vulnerability](https://github.com/git-maniam/Alpana/security/advisories/new)
(or the repository's **Security** tab → **Report a vulnerability**).

Please include:

- What the issue is and its impact.
- The Alpana version or commit, and your macOS version.
- Steps to reproduce, ideally with a minimal `.mmd` or `.alpdiag` file.
- Any proof of concept, crash log or suggested fix.

## What to expect

Alpana is maintained by one person, so these are goals and not guarantees:

- Acknowledgement within 7 days.
- An assessment and a plan within 30 days.
- A fix, then a coordinated public advisory, once a patched release is available. Reporters are credited unless they ask not to be.

## Scope

Alpana opens and pastes untrusted Mermaid and `.alpdiag` files, so the most relevant reports are:

- Memory safety bugs, crashes, hangs or runaway memory or CPU use triggered by a crafted file. Parsers cap recursion depth at 1,000 and input size at 10 MB, so a way around these caps is in scope.
- Any way a document can run code or `click` callbacks, or open a link without the user's ⌘-click and confirmation. Only http, https and mailto links may open.
- Any network access or data leaving the machine. Alpana makes no network requests by default and has no telemetry.
- Unsafe code outside the `alp-app` macOS integration module.
- Problems in the release process, such as signing, notarization or tampered artifacts.

Out of scope: issues that need an attacker who already controls your machine or account, bugs in third-party tools run by the optional oracle and preview tooling (report those upstream), and rendering differences from Mermaid.

## Safe harbour

Good-faith research that follows this policy, avoids harming other people's data and gives a reasonable time to fix before disclosure will not be pursued.
