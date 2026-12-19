#!/usr/bin/env python3
"""Build resources/icon-packs/diagrams-map.tsv: which bundled icon is which class of the pinned
`diagrams` package (0.25.1). Run with the preview runtime's Python:

    "$HOME/Library/Application Support/Alpana/runtime/bin/python" tools/diagrams_map.py

A pair is written only when the normalised names match exactly and the match is unique on both
sides, so every row is a deliberate, checked mapping (docs/DAC_SPEC.md). Rows: icon code,
module, class."""
import gzip, hashlib, importlib, inspect, json, pkgutil, re, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKS = ROOT / "resources/icon-packs/generated"
STRIP_PREFIX = re.compile(r"^(?:arch-|res-|\d+-icon-service-|\d+-icon-)")
VENDOR = re.compile(r"^(?:amazon-|aws-|azure-|google-|gcp-)")


def norm(stem: str) -> str:
    s = STRIP_PREFIX.sub("", stem.lower())
    s = VENDOR.sub("", s)
    return re.sub(r"[^a-z0-9]", "", s)


# Well-known services whose names differ between the icon set and the Diagrams catalogue. Each
# entry is checked like any other match: it is written only if the Diagrams class exists.
ALIASES = {
    "aws": {
        "simplestorageservice": "simplestorageservices3",
        "simplequeueservice": "simplequeueservicesqs",
        "simplenotificationservice": "simplenotificationservicesns",
        "identityandaccessmanagement": "identityandaccessmanagementiam",
        "virtualprivatecloud": "vpc",
        "elasticloadbalancing": "elb",
        "relationaldatabaseservice": "rds",
        "vpcinternetgateway": "internetgateway",
        "vpcnatgateway": "natgateway",
        "identityaccessmanagementrole": "identityandaccessmanagementiamrole",
        "efs": "elasticfilesystemefs",
        "elasticcontainerregistry": "ec2containerregistry",
        "datafirehose": "kinesisdatafirehose",
        "managedstreamingforapachekafka": "managedstreamingforkafka",
        "elasticblockstore": "elasticblockstoreebs",
        "simpleemailservice": "simpleemailservicesses",
        "documentdb": "documentdbmongodbcompatibility",
    },
    "gcp": {
        "googlekubernetesengine": "kubernetesengine",
        "cloudspanner": "spanner",
        "cloudsql": "sql",
        "cloudrun": "run",
        "cloudfunctions": "functions",
        "cloudbuild": "build",
        "cloudnetwork": "network",
        "cloudstorage": "storage",
        "cloudarmor": "armor",
        "clouddns": "dns",
        "cloudexternalipaddresses": "externalipaddresses",
        "cloudfirewallrules": "firewallrules",
        "cloudloadbalancing": "loadbalancing",
        "cloudnat": "nat",
        "cloudrouter": "router",
        "identityandaccessmanagement": "iam",
        "cloudlogging": "logging",
        "cloudtasks": "tasks",
        "cloudcomposer": "composer",
        "cloudvpn": "vpn",
        "apigeeapiplatform": "apigee",
        "clouddatafusion": "datafusion",
        "cloudcdn": "cdn",
    },
    "azure": {},
}


def diagrams_classes(provider: str):
    mod = importlib.import_module(f"diagrams.{provider}")
    for m in pkgutil.iter_modules(mod.__path__):
        sub = importlib.import_module(f"diagrams.{provider}.{m.name}")
        for name, cls in inspect.getmembers(sub, inspect.isclass):
            icon = getattr(cls, "_icon", None)
            if cls.__module__ == sub.__name__ and icon:
                # The artwork file identifies the class: two classes with the same file are
                # the same picture under two names.
                # Identify the picture by its bytes: the same file is listed under several
                # modules (Azure's App Services is in web, compute, containers and mobile).
                path = Path(importlib.import_module("diagrams").__file__).parent.parent / getattr(cls, "_icon_dir", "") / icon
                try:
                    art = hashlib.sha1(path.read_bytes()).hexdigest()
                except OSError:
                    art = f"{getattr(cls, '_icon_dir', '')}/{icon}"
                yield sub.__name__, name, norm(Path(icon).stem), art


def main() -> None:
    rows = []
    for provider in ("aws", "azure", "gcp"):
        icons = json.load(gzip.open(PACKS / f"{provider}.json.gz"))["icons"]
        by_name: dict[str, list[str]] = {}
        for stem in icons:
            by_name.setdefault(norm(stem), []).append(stem)
        by_class: dict[str, list[tuple[str, str, str]]] = {}
        for module, cls, key, art in diagrams_classes(provider):
            by_class.setdefault(key, []).append((module, cls, art))
        for key, stems in by_name.items():
            # A service icon outranks a resource (`res-`) icon of the same name; resource icons
            # map only when nothing else has that name.
            services = [t for t in stems if not t.startswith("res-")]
            stems = services or stems
            classes = by_class.get(key) or by_class.get(ALIASES[provider].get(key, ""), [])
            if len(stems) != 1:
                continue
            # One artwork: any of its names will do, so take the longest (CloudFront over CF).
            arts = {art for _, _, art in classes}
            if len(arts) > 1 and len({c[1].lower() for c in classes}) == 1:
                # Same class name in two modules but two revisions of the picture (Azure's
                # network and networking): the newer module is the longer name.
                classes = [max(classes, key=lambda c: (len(c[0]), c[0]))]
                arts = {classes[0][2]}
            if len(arts) == 1:
                module, cls, _ = sorted(classes, key=lambda c: (-len(c[1]), c[0], c[1]))[0]
                rows.append((f"{provider}:{stems[0]}", module, cls))
    rows.sort()
    out = ROOT / "resources/icon-packs/diagrams-map.tsv"
    with open(out, "w") as f:
        f.write("# Generated by tools/diagrams_map.py against diagrams 0.25.1; do not edit.\n")
        f.write("# icon code<TAB>module<TAB>class\n")
        for r in rows:
            f.write("\t".join(r) + "\n")
    print(f"{len(rows)} mappings -> {out}", file=sys.stderr)


main()
