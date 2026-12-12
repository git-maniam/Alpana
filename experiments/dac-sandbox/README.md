# Local macOS sandbox feasibility experiment

Run `python3 experiments/dac-sandbox/run.py` from the repository root on macOS with Xcode command-line tools. The script creates a temporary fixture and loopback listener, compiles two identical minimal helpers, ad-hoc signs both, and gives one the App Sandbox entitlement. It checks a baseline operation, file read and loopback connection against an unsandboxed control; it removes all generated files afterward. A crash, missing tooling, or denial without an explicit permission errno does not count as success.

This is an experiment, not a renderer or production security mechanism. It does not test XPC, distribution signing, minimum macOS versions, descendant isolation, paths other than the fixture, memory/CPU/process limits, timeouts, arbitrary code, or Graphviz. An ad-hoc standalone executable can behave differently from a properly packaged signed helper; failure and unexpected access are useful feasibility findings. Run the complete signed-helper test plan in `DAC_PHASE_0_FEASIBILITY.md` before any production decision.

## Initial observation

On macOS 27.2.1 (26B7131), arm64, the control succeeded at all three operations. The ad-hoc-signed sandbox-entitled executable terminated with signal 5 on every operation, including the baseline; the script returned 1 (inconclusive/failed). The termination cause has not been established. This does **not** demonstrate file or network isolation. A properly packaged and signed helper must be investigated separately.
