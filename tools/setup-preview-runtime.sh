#!/bin/sh
# Creates the Python environment the Diagrams preview uses (docs/DAC_SPEC.md, "Python/Graphviz
# track"): a virtual environment with a pinned `diagrams`, at the place Alpana looks first.
# Needs Homebrew's python@3.14 and graphviz (`brew install python@3.14 graphviz`) and network
# access for pip. Alpana itself never downloads anything.
set -eu
DIAGRAMS_VERSION="0.25.1"
PYTHON="${PYTHON:-/opt/homebrew/bin/python3.14}"
VENV="${1:-$HOME/Library/Application Support/Alpana/runtime}"
"$PYTHON" --version
"$PYTHON" -m venv "$VENV"
"$VENV/bin/pip" install --quiet "diagrams==$DIAGRAMS_VERSION"
echo "Preview runtime ready: $VENV/bin/python"
command -v dot >/dev/null 2>&1 || [ -x /opt/homebrew/bin/dot ] || echo "Graphviz is missing: brew install graphviz"
