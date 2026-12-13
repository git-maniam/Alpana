#!/bin/sh
# Builds the preview runtime that `cargo xtask bundle` copies into Alpana.app
# (docs/DAC_SPEC.md, "Python/Graphviz track"): a relocatable Python 3.14 with the pinned
# `diagrams`, and a Graphviz `dot` built for macOS 12. Output: target/runtime (or $1).
#
# Network is used here, at build time, and nowhere else: the app never downloads anything.
# Every download is pinned and checked against a SHA-256 below. Needs: gh, curl, cmake or a
# Graphviz tarball with `configure`, Xcode command line tools.
set -eu

PBS_TAG="20261211"
PBS_FILE="cpython-3.14.11+${PBS_TAG}-aarch64-apple-darwin-install_only_stripped.tar.gz"
PBS_SHA256="fc033ff8bcac2d58601590d86883d681631f3482132c143672e7fc3179954c47"
DIAGRAMS_VERSION="0.25.1"
GRAPHVIZ_VERSION="16.1.2"
GRAPHVIZ_URL="https://gitlab.com/api/v4/projects/4207231/packages/generic/graphviz-releases/${GRAPHVIZ_VERSION}/graphviz-${GRAPHVIZ_VERSION}.tar.xz"
GRAPHVIZ_SHA256="9780938f03659e2effbbfbbaec94940108e794199b73196fa339ca911890e8c9"
export MACOSX_DEPLOYMENT_TARGET="12.0"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/target/runtime}"
WORK="${TMPDIR:-/tmp}/alpana-runtime-build.$$"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK"
rm -rf "$OUT"
mkdir -p "$OUT"

sha_ok() { [ "$(shasum -a 256 "$1" | cut -d' ' -f1)" = "$2" ]; }

echo "== Python ($PBS_FILE)"
gh release download "$PBS_TAG" -R astral-sh/python-build-standalone -p "$PBS_FILE" -D "$WORK"
sha_ok "$WORK/$PBS_FILE" "$PBS_SHA256" || { echo "Python checksum mismatch" >&2; exit 1; }
tar -xzf "$WORK/$PBS_FILE" -C "$WORK"
cp -R "$WORK/python/." "$OUT/"
PY="$OUT/bin/python3.14"
ln -sf python3.14 "$OUT/bin/python"
# Not needed to run generated Diagrams programs; saves about half the size.
rm -rf "$OUT"/lib/python3.14/test "$OUT"/lib/python3.14/idlelib "$OUT"/lib/python3.14/tkinter \
    "$OUT"/lib/python3.14/turtledemo "$OUT"/lib/python3.14/ensurepip "$OUT"/lib/tcl* "$OUT"/lib/tk* \
    "$OUT"/lib/itcl* "$OUT"/lib/thread* "$OUT"/share "$OUT"/include
rm -f "$OUT"/lib/python3.14/lib-dynload/_tkinter*.so
rm -f "$OUT"/bin/idle* "$OUT"/bin/pydoc* "$OUT"/bin/2to3* "$OUT"/bin/python3-config "$OUT"/bin/python3.14-config
# Binary wheels only: nothing is compiled, and no macOS minimum is raised by a local build.
HOME="$WORK/home" "$PY" -I -m pip install --quiet --no-cache-dir --only-binary :all: \
    --disable-pip-version-check "diagrams==$DIAGRAMS_VERSION"
"$PY" -I -m pip uninstall --quiet -y pip setuptools 2>/dev/null || true
# Precompile now: nothing may write into the signed bundle at run time.
"$PY" -I -m compileall -q "$OUT/lib/python3.14" >/dev/null || true

echo "== Graphviz $GRAPHVIZ_VERSION (macOS $MACOSX_DEPLOYMENT_TARGET, quartz renderer, no Homebrew libraries)"
[ -n "$GRAPHVIZ_SHA256" ] || { echo "Set GRAPHVIZ_SHA256 (see the script header)" >&2; exit 1; }
curl -fsSL -o "$WORK/graphviz.tar.xz" "$GRAPHVIZ_URL"
sha_ok "$WORK/graphviz.tar.xz" "$GRAPHVIZ_SHA256" || { echo "Graphviz checksum mismatch" >&2; exit 1; }
tar -xJf "$WORK/graphviz.tar.xz" -C "$WORK"
SRC="$WORK/graphviz-$GRAPHVIZ_VERSION"
GV="$OUT/graphviz"
(
    cd "$SRC"
    # An empty pkg-config and a clean PATH keep Homebrew's libraries out of the link.
    PKG_CONFIG=false PKG_CONFIG_PATH= PATH="/usr/bin:/bin:/usr/sbin:/sbin" \
    ./configure --prefix="$GV" --disable-shared --enable-static --disable-ltdl --with-quartz=yes \
        --disable-swig --disable-sharp --disable-go --disable-guile --disable-java \
        --disable-lua --disable-ocaml --disable-perl --disable-php --disable-python \
        --disable-r --disable-ruby --disable-tcl \
        --without-pangocairo --without-gdk --without-gtk --without-gts --without-ghostscript \
        --without-glut --without-qt --without-rsvg --without-webp --without-poppler \
        --without-x --without-expat --without-devil --without-lasi --without-ortho --without-sfdp >/dev/null
    # Only the static `dot` (plugins built in, quartz for PNG); the other tools are not needed.
    PATH="/usr/bin:/bin:/usr/sbin:/sbin" make -j"$(sysctl -n hw.ncpu)" -C lib >/dev/null
    PATH="/usr/bin:/bin:/usr/sbin:/sbin" make -j"$(sysctl -n hw.ncpu)" -C plugin >/dev/null
    PATH="/usr/bin:/bin:/usr/sbin:/sbin" make -C cmd/dot dot_static >/dev/null
    mkdir -p "$GV/bin"
    cp cmd/dot/dot_static "$GV/bin/dot"
)
{
    echo "Third-party software in this folder"
    echo
    echo "Python 3.14 (python-build-standalone $PBS_TAG): Python Software Foundation License; the"
    echo "  distribution lists its own components' licences in lib/python3.14/LICENSE.txt."
    echo "diagrams $DIAGRAMS_VERSION: MIT licence. The vendor icon artwork inside it belongs to"
    echo "  AWS, Microsoft, Google and the others and keeps their terms."
    echo "Graphviz $GRAPHVIZ_VERSION: Eclipse Public License 1.0. Source: $GRAPHVIZ_URL"
    echo "Other Python packages installed with diagrams (graphviz, jinja2, markupsafe, typed-ast"
    echo "  as pinned by diagrams): MIT or BSD licences; see each package's dist-info folder."
} >"$OUT/THIRD_PARTY.txt"
echo "Runtime ready: $OUT"
