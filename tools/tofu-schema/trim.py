#!/usr/bin/env python3
"""Trim a provider schema to what a catalogue needs (docs/adr/0029-opentofu.md).

    tofu providers schema -json > schema.json   # in a directory pinning the provider
    python3 -I tools/tofu-schema/trim.py resources/tofu/aws.json schema.json \\
        > resources/tofu/aws.schema.json

Every provider fact the catalogue uses comes from this output, never from memory. Attributes keep
their type and flags. A nested block is kept when the provider requires it or the catalogue names it.
"""

import json
import sys

FLAGS = ("required", "optional", "computed", "sensitive", "write_only")


def attributes(block):
    out = {}
    for name, attr in sorted(block.get("attributes", {}).items()):
        if attr.get("deprecated"):
            continue
        entry = {"type": attr.get("type", "object")}
        entry.update({flag: True for flag in FLAGS if attr.get(flag)})
        out[name] = entry
    return out


def trim(block, wanted):
    """`wanted` maps block names the catalogue uses to their own `wanted` map."""
    out = {"attributes": attributes(block)}
    blocks = {}
    for name, nested in sorted(block.get("block_types", {}).items()):
        required = nested.get("min_items", 0) > 0
        if not required and name not in wanted:
            continue
        entry = trim(nested["block"], wanted.get(name, {}))
        for key in ("min_items", "max_items"):
            if nested.get(key):
                entry[key] = nested[key]
        blocks[name] = entry
    if blocks:
        out["blocks"] = blocks
    return out


def wanted_blocks(entry):
    return {b["name"]: wanted_blocks(b) for b in entry.get("blocks", [])}


def main(catalogue_path, schema_path):
    with open(catalogue_path, encoding="utf-8") as handle:
        catalogue = json.load(handle)
    with open(schema_path, encoding="utf-8") as handle:
        schemas = json.load(handle)["provider_schemas"]
    ((source, schema),) = schemas.items()
    resources = schema["resource_schemas"]
    out = {}
    for entry in catalogue["resources"]:
        name = entry["type"]
        wanted = wanted_blocks(entry)
        # A "one of these" rule may name a block the catalogue has no fields for.
        for rule in entry.get("one_of", []):
            for item in rule["names"]:
                wanted.setdefault(item, {})
        out[name] = trim(resources[name]["block"], wanted)
    document = {"source": source, "version": catalogue["provider"]["version"], "resources": out}
    # Keep only provider settings suitable for a diagram. Exclude credentials, endpoint
    # overrides and filesystem inputs, even when a provider omits the sensitive flag.
    allowed = {
        "aws": "region profile allowed_account_ids forbidden_account_ids max_retries retry_mode s3_use_path_style",
        "azure": "subscription_id tenant_id environment resource_provider_registrations auxiliary_tenant_ids",
        "gcp": "project region zone billing_project user_project_override request_timeout default_labels",
    }[catalogue["cloud"]].split()
    attrs = attributes(schema["provider"]["block"])
    document["provider"] = {"attributes": {k: attrs[k] for k in allowed if k in attrs}}
    json.dump(document, sys.stdout, separators=(",", ":"), sort_keys=True)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
