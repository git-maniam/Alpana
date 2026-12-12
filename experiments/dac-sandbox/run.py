#!/usr/bin/env python3
"""Local feasibility experiment only; never enable production rendering from this."""
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def command(*args):
    return subprocess.run(args, text=True, capture_output=True, timeout=10)


def main():
    if sys.platform != "darwin":
        print("UNAVAILABLE: requires macOS")
        return 2
    with tempfile.TemporaryDirectory(prefix="alpana-dac-spike-") as temp:
        root = Path(temp)
        fixture = root / "fixture.txt"
        fixture.write_text("fixture-only\n", encoding="utf-8")
        control, sandboxed = root / "control", root / "sandboxed"
        result = command("/usr/bin/xcrun", "clang", "-Wall", "-Wextra", "-o", str(control), str(HERE / "helper.c"))
        if result.returncode:
            print("UNAVAILABLE: compiler failed", result.stderr)
            return 2
        shutil.copy2(control, sandboxed)
        for path, entitlements in ((control, None), (sandboxed, HERE / "entitlements.plist")):
            args = ["/usr/bin/codesign", "--force", "--sign", "-"]
            if entitlements:
                args += ["--entitlements", str(entitlements)]
            result = command(*args, str(path))
            if result.returncode:
                print("UNAVAILABLE: codesign failed", result.stderr)
                return 2
        listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        listener.bind(("127.0.0.1", 0))
        listener.listen(4)
        port = str(listener.getsockname()[1])
        expected = {("control", "baseline"): 0, ("control", "read"): 0,
                    ("control", "network"): 0, ("sandboxed", "baseline"): 0,
                    ("sandboxed", "read"): 1, ("sandboxed", "network"): 1}
        ok = True
        for label, binary in (("control", control), ("sandboxed", sandboxed)):
            for test, arg in (("baseline", None), ("read", str(fixture)), ("network", port)):
                try:
                    result = command(str(binary), test, *([arg] if arg else []))
                except subprocess.TimeoutExpired:
                    print(f"{label} {test}: TIMEOUT")
                    ok = False
                    continue
                print(f"{label} {test}: exit={result.returncode} stdout={result.stdout.strip()!r} stderr={result.stderr.strip()!r}")
                # A generic crash is not a denial: require an explicit permission errno.
                passed = result.returncode == expected[label, test]
                if label == "sandboxed" and test != "baseline":
                    passed &= result.stdout.startswith(("errno=1 ", "errno=13 "))
                ok &= passed
        listener.close()
        print("RESULT: " + ("observed expected local outcomes" if ok else "INCONCLUSIVE / FAILED"))
        return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
