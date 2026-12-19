#!/usr/bin/env python3
"""Append catalogue entries for chosen resource types (docs/adr/0029-opentofu.md).

    python3 -I tools/tofu-schema/add_types.py resources/tofu/aws.json schema.json batch.txt

`batch.txt` has one line per type: `<type> <icon code> [arg=Type.attr ...]`. Every attribute the
provider requires (from the full schema, never memory) becomes an *asked* field; `arg=Type.attr`
makes that field a reference to a type already in the catalogue; a trailing `!` (`arg=Type.attr!`) also fills it from the containing group, as `resource_group_name` is filled from the resource group. A type the schema lacks, or one
whose required attribute is sensitive or write-only, or one that needs a nested block, is refused:
those need a hand-written entry. Entries are appended as text so the rest of the file is untouched.
"""
import json
import sys

catalogue, schema, batch = sys.argv[1:4]
resources = next(iter(json.load(open(schema))["provider_schemas"].values()))["resource_schemas"]
have = {r["type"] for r in json.load(open(catalogue))["resources"]}
out, refused = [], []
for line in open(batch):
    parts = line.split()
    if not parts:
        continue
    kind, icon, refs = parts[0], parts[1], dict(p.split("=", 1) for p in parts[2:])
    if kind in have:
        refused.append(f"{kind}: already in the catalogue")
        continue
    if kind not in resources:
        refused.append(f"{kind}: not in the schema")
        continue
    block = resources[kind]["block"]
    attrs = block.get("attributes", {})
    required = sorted(k for k, v in attrs.items() if v.get("required"))
    needs = [k for k, v in block.get("block_types", {}).items() if v.get("min_items", 0) > 0]
    secret = [k for k in required if attrs[k].get("sensitive") or attrs[k].get("write_only")]
    if needs or secret:
        refused.append(f"{kind}: needs blocks {needs} / secrets {secret}")
        continue
    args = []
    for name in required:
        arg = {"name": name}
        if name in refs:
            target = refs.pop(name)
            arg["ref"] = [target.rstrip("!")]
            arg["asked"] = True
            if target.endswith("!"):
                arg["parent"] = True
        arg["asked"] = True
        args.append(arg)
    for name, target in refs.items():
        if name in attrs:
            arg = {"name": name, "ref": [target.rstrip("!")]}
            if target.endswith("!"):
                arg["parent"] = True
            args.append(arg)
        else:
            refused.append(f"{kind}: no attribute {name}")
    fields = ",\n".join("        " + json.dumps(a).replace('{"', '{ "').replace('}', ' }').replace('": ', '": ') for a in args)
    body = f'    {{\n      "type": "{kind}",\n      "icons": ["{icon}"],\n      "args": [\n{fields}\n      ]\n    }}' if args else f'    {{\n      "type": "{kind}",\n      "icons": ["{icon}"],\n      "args": []\n    }}'
    out.append(body)
    have.add(kind)
text = open(catalogue).read()
tail = "\n  ]\n}\n"
assert text.endswith(tail), "unexpected end of catalogue"
open(catalogue, "w").write(text[: -len(tail)] + ",\n" + ",\n".join(out) + tail)
print(f"added {len(out)}", file=sys.stderr)
for r in refused:
    print("REFUSED", r, file=sys.stderr)
