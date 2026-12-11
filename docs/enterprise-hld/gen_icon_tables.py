#!/usr/bin/env python3
"""Reference generator for the icon-code appendices of docs/ENTERPRISE_HLD_SPEC.md (prototype of
`cargo xtask icon-packs --tables`). Lists every vendor icon in the zips and the
Mermaid code Alpana will write for it. AWS and Azure come from the zip listings (no
extraction); GCP comes from the Iconify `gcp` set (@iconify-json/gcp icons.json).

usage: python3 -I docs/enterprise-hld/gen_icon_tables.py ZipFiles docs/enterprise-hld <@iconify-json/gcp icons.json>
"""
import re, sys, zipfile, collections, json
from pathlib import PurePosixPath as P

root, out, gcp_json = sys.argv[1], sys.argv[2], sys.argv[3]
gpack_version = "1.2.3"


def slug(s: str) -> str:
    s = s.lower().replace("&", " and ").replace("+", " and ")
    s = re.sub(r"[^a-z0-9]+", "-", s)
    return s.strip("-")


def names(zipname):
    with zipfile.ZipFile(f"{root}/{zipname}") as z:
        return [n for n in z.namelist()
                if n.lower().endswith(".svg") and "__MACOSX" not in n and "/._" not in n]


def nice(s):
    return re.sub(r"\s+", " ", s.replace("-", " ").replace("_", " ")).strip()


rows = collections.defaultdict(list)  # vendor -> [(code, display, set, category, file)]

# ---------------- AWS ----------------
SIZE = re.compile(r"_(16|32|48|64)(_Dark)?$")
aws = collections.OrderedDict()
pref = {"Arch": 64, "Res": 48, "Group": 32, "Cat": 64}
for n in names("AWS Icons.zip"):
    p = P(n)
    stem = p.stem
    dark = stem.endswith("_Dark")
    m = SIZE.search(stem)
    size = int(m.group(1)) if m else 0
    base = SIZE.sub("", stem)
    top = p.parts[0]
    if top.startswith("Architecture-Service"):
        kind, cat = "Service", p.parts[1].removeprefix("Arch_")
        disp = base.removeprefix("Arch_")
    elif top.startswith("Resource-Icons"):
        kind, cat = "Resource", p.parts[1].removeprefix("Res_")
        disp = base.removeprefix("Res_")
    elif top.startswith("Architecture-Group"):
        kind, cat, disp = "Group", "Groups", base
    elif top.startswith("Category-Icons"):
        kind, cat = "Category", "Categories"
        disp = base.removeprefix("Arch-Category_")
    else:
        continue
    code = slug(base)
    e = aws.setdefault(code, {"code": code, "disp": nice(disp), "set": kind, "cat": nice(cat),
                              "light": None, "dark": None, "lsize": 0})
    if dark:
        e["dark"] = n
    else:
        want = {"Service": 64, "Resource": 48, "Group": 32, "Category": 64}[kind]
        if e["light"] is None or size == want or (e["lsize"] != want and size > e["lsize"]):
            e["light"], e["lsize"] = n, size
for e in aws.values():
    rows["aws"].append(e)

# ---------------- Azure ----------------
az = collections.OrderedDict()
for n in names("Azure Icons.zip"):
    p = P(n)
    stem = p.stem
    cat = p.parts[-2]
    code = slug(stem)
    disp = re.sub(r"^\d+-icon-service-", "", stem)
    e = az.setdefault(code, {"code": code, "disp": nice(disp), "set": "Service", "cat": cat,
                             "light": n, "dark": None, "also": []})
    if e["cat"] != cat:
        e["also"].append(cat)
for e in az.values():
    rows["azure"].append(e)

# ---------------- GCP ----------------
# GCP is NOT built from the zips: it is the Iconify `gcp` set (@iconify-json/gcp, Apache-2.0),
# whose icon names are the exact Mermaid codes (Mermaid Chart's published `gcp:api` is one).
ACR = {"api", "apis", "ai", "gke", "gce", "iot", "sql", "dns", "cdn", "nat", "vpn", "gpu", "tpu",
       "hsm", "ekm", "ids", "nlp", "os", "ssd", "cx", "dlp", "qna", "ip", "vmware"}
with open(gcp_json) as fh:
    gpack = json.load(fh)
for code in gpack["icons"]:
    disp = " ".join(w.upper() if w in ACR else w.capitalize() for w in code.split("-"))
    rows["gcp"].append({"code": code, "disp": disp, "set": "Product", "cat": "Google Cloud",
                        "light": f"@iconify-json/gcp@{gpack_version}/icons.json#{code}", "dark": None})

# ---------------- checks + output ----------------
title = {"aws": "Amazon Web Services", "azure": "Microsoft Azure", "gcp": "Google Cloud"}
zipn = {"aws": "AWS Icons.zip", "azure": "Azure Icons.zip",
        "gcp": None}
summary = {}
for v, rs in rows.items():
    codes = [r["code"] for r in rs]
    assert len(codes) == len(set(codes)), f"{v}: duplicate codes"
    for c in codes:
        assert re.fullmatch(r"[a-z0-9]+(-[a-z0-9]+)*", c), c
    order = {"Service": 0, "Product": 0, "Resource": 1, "Group": 2, "Category": 3}
    rs.sort(key=lambda r: (order[r["set"]], r["cat"].lower(), r["code"]))
    summary[v] = collections.Counter(r["set"] for r in rs)
    with open(f"{out}/icons-{v}.md", "w") as f:
        f.write(f"# Appendix: {title[v]} icon codes\n\n")
        src_desc = (f"`ZipFiles/{zipn[v]}`" if zipn[v] else
                    f"the Iconify `gcp` set (`@iconify-json/gcp@{gpack_version}`, Apache-2.0)")
        f.write(f"Generated from {src_desc} by the icon-pack generator "
                f"(spec §6). Do not edit by hand. {len(rs)} icons.\n\n")
        f.write(f"Each code is written into Mermaid as `{v}:<code>`, for example "
                f"`service x({v}:{rs[0]['code']})[{rs[0]['disp']}]`.\n\n")
        sets = list(dict.fromkeys(r["set"] for r in rs))
        for s in sets:
            sub = [r for r in rs if r["set"] == s]
            f.write(f"## {s} icons ({len(sub)})\n\n")
            f.write("| Mermaid code | Name | Category | Source file | Dark variant |\n|---|---|---|---|---|\n")
            for r in sub:
                src = r["light"] or r["dark"]
                f.write(f"| `{v}:{r['code']}` | {r['disp']} | {r['cat']} | `{src}` | "
                        f"{'yes' if r['dark'] else ''} |\n")
            f.write("\n")
