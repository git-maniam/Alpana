#!/usr/bin/env python3
"""
Alpana QA CLI & Process Stability Harness (Testing-only, does not modify app code).
Drives the compiled Alpana binary via ALPANA_SCREENSHOT with negative/boundary CLI arguments,
recording exit codes, timing, and rendered image dimensions.
"""
import json
import os
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "target/debug/Alpana"
OUT_JSON = Path(os.environ.get("ALPANA_CLI_REPORT", ROOT / "qa/evidence/cli_audit_results.json"))


def run_shot(args, out_png: Path, extra_env=None, timeout=15):
    env = os.environ.copy()
    env["ALPANA_SCREENSHOT"] = str(out_png)
    if extra_env:
        env.update(extra_env)
    t0 = time.monotonic()
    proc = subprocess.run(
        [str(BIN)] + args,
        env=env,
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    dt_ms = round((time.monotonic() - t0) * 1000.0, 1)
    exists = out_png.exists() and out_png.stat().st_size > 0
    return {
        "args": args,
        "returncode": proc.returncode,
        "duration_ms": dt_ms,
        "screenshot_created": exists,
        "screenshot_bytes": out_png.stat().st_size if exists else 0,
        "stderr": proc.stderr.strip()[:300],
    }


def main():
    if not BIN.exists():
        raise SystemExit(f"Binary not found: {BIN}")

    results = []
    with tempfile.TemporaryDirectory() as tmp:
        td = Path(tmp)

        # 1. Gallery cold launch
        results.append(("CLI-01 Gallery cold launch", run_shot([], td / "c1.png")))

        # 2. Missing file argument
        results.append(
            ("CLI-02 Missing file argument (silent drop check)", run_shot([str(td / "does_not_exist.mmd")], td / "c2.png"))
        )

        # 3. Directory argument instead of file
        results.append(("CLI-03 Directory argument", run_shot([str(ROOT / "corpus")], td / "c3.png")))

        # 4. Binary file (>0x00)
        bin_f = td / "binary.mmd"
        bin_f.write_bytes(b"\x00\x01\x02\x03\xFF\xFE\xFDflowchart TD\nA-->B\n")
        results.append(("CLI-04 Binary NUL file load", run_shot([str(bin_f)], td / "c4.png")))

        # 5. Oversized >10MB file
        big_f = td / "over10mb.mmd"
        big_f.write_bytes(b"flowchart TD\n" + b"    A --> B\n" * 1_100_000)
        results.append(("CLI-05 Oversized >10MB file load", run_shot([str(big_f)], td / "c5.png", timeout=30)))

        # 6. UTF-16LE BOM file
        u16_f = td / "utf16.mmd"
        u16_f.write_bytes("flowchart TD\n    A --> B\n".encode("utf-16"))
        results.append(("CLI-06 UTF-16LE BOM file load", run_shot([str(u16_f)], td / "c6.png")))

        # 7. Malformed syntax + Code + Problems open
        bad_f = td / "broken.mmd"
        bad_f.write_text("flowchart TD\n    A -->\n    end\n")
        results.append(
            (
                "CLI-07 Malformed syntax with Code+Problems",
                run_shot([str(bad_f)], td / "c7.png", {"ALPANA_TAB": "code", "ALPANA_PROBLEMS": "1"}),
            )
        )

    OUT_JSON.parent.mkdir(parents=True, exist_ok=True)
    payload = [{"case": name, **res} for name, res in results]
    OUT_JSON.write_text(json.dumps(payload, indent=2))
    for row in payload:
        print(
            f"{row['case']}: rc={row['returncode']} time={row['duration_ms']}ms "
            f"shot={row['screenshot_created']}({row['screenshot_bytes']}B) err={row['stderr']!r}"
        )


if __name__ == "__main__":
    main()
