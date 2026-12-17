# 0029: OpenTofu for the vendor diagrams

**Status:** accepted for implementation (CR-010; spec [OPENTOFU.md](../OPENTOFU.md) D1–D10)

## Decision

- **Crate.** New `alp-tofu` (catalogue loader, generator, HCL lexer and parser) depends on `alp-core`
  and is used by `alp-sync`. It never depends on `alp-diagrams` and names no diagram kind.
- **Data types** live in `alp-core` beside `LayoutSidecar`, so the sidecar, undo and saving need
  nothing from `alp-tofu`.
- **Storage.** `LayoutSidecar.tofu: Option<TofuSidecar>` is the `tofu` member of the layout block,
  written only when present. `TofuSidecar::V1` is the typed model; `TofuSidecar::Opaque` keeps any
  other JSON (a newer `version`, a shape this build cannot read, or one over the caps) unchanged and
  read-only. Unknown fields inside v1 structs are kept with `#[serde(flatten)]`.
- **Maps** are written in a fixed order (resources and links by model order, variables by name),
  so a file does not depend on editing history. HCL ordering is the generator's job (§8).
- **Reconciliation.** `tofu` follows only a recognisably identical element (id or label for nodes;
  ends and label for edges), never an ordinal match. Identical parallel edges with different
  relations are moved to `unresolved_links` when a text edit changes their number, or a canvas
  command reduces it. One change reaches every kind: a canvas delete now takes the deleted
  elements out of matching, so a surviving parallel edge keeps its own id and styles.
- **Keys** are Architecture layout keys. Reconciliation rewrites `resources` keys, `links` keys and
  each link's `source` and `target` through the same key map as positions, and drops entries of
  removed elements. `tofu` is part of `SideRest` and `same_content`, so it is undoable and dirties
  the file like any sidecar change.
- **Capability bridge.** The Architecture-specific view (nodes, parents, icons, edge keys, id
  allocation) is a `DiagramKind` method returning a type-neutral graph (ADR-0007). Availability
  follows the icon preset, not the kind.
- **Catalogue.** `resources/tofu/{aws,azure,gcp}.json`, keyed by provider resource type with a
  reverse icon index. Loaded and validated offline. Field facts come from the provider schema
  ([evidence](../opentofu/evidence-aws.md)) or cited provider documentation, never from memory.
- **Containment.** A catalogue argument marked `parent` is filled from the containing group:
  directly, or through a companion that itself has a `parent` argument (AWS subnet groups). Lists
  start with the parent; further members are explicit. Types attached the other way round (Azure
  private endpoints, virtual network rules) are M-TOFU2.
- **Untrusted data.** The generator writes only catalogue arguments and blocks and the catalogue's
  provider arguments; other stored members are reported, not written. Kept text is the exception
  and is flagged in the view.
- **Versions.** OpenTofu `~> 1.13.0`; `aws` 6.75.0, `azurerm` 5.16.0, `google` 8.12.0.
- **CLI.** Only the optional `tofu fmt -` (§13). No new third-party dependency.

## Consequences

- An older build keeps `tofu` as an unknown block field and writes it back.
- Every new field added to `LayoutSidecar` must be wired into `SideRest`, `same_content`,
  `render_tail` and `rebuild_sidecar`; missing one loses data silently (spec F1).

## AWS three-tier constraints

Verified 2026-12-17 for §17.2.

Use the [6.75.0 schema](../opentofu/evidence-aws.md) for field types and the following
rules for the S1 creation path. These are implementation requirements. The catalogue's
`one_of` checks presence only. Strict still needs to check exclusivity and topology.

- [New RDS instance][db]. Ask for storage, engine and username unless restoring a snapshot
  or replicating a DB or DB cluster. Keep `manage_master_user_password` absent when supplying
  either password argument. Choose one password source. Pair `password_wo` with
  `password_wo_version` and change the version on rotation.
- [Application load balancer][lb]. Use subnets or subnet mappings. For standard
  [Availability Zones][az], require at least two distinct zones with one subnet each.
  Two subnet IDs alone do not establish this. Attach the ALB security group via
  `security_groups`. This is an S1 choice. The provider makes that argument optional.
- [Instance target group][tg]. Supply port, protocol and VPC ID. The [attachment][attach]
  takes the target group's ARN and the EC2 instance ID. Omit the port override unless requested.
- [Ingress][in] and [egress][out] share an [exactly-one validator][peer] for the peer
  (security group ID, IPv4 CIDR, IPv6 CIDR or prefix list ID). For [TCP][tcp] set both
  port bounds to the requested port. Omit both for protocol `-1`. For [ALB to EC2][sg],
  pair ALB egress to the instance group with instance ingress from the ALB group.
  Include a distinct health-check port if configured. Do not grant reverse initiation.
- [Role][role] requires a trust policy. [Policy][policy] requires permissions JSON.
  [Attach][bind] by role name and policy ARN. Put the role name into the
  [instance profile][profile] and give EC2 the profile name.
- [Bucket encryption][sse]. Set the bucket ID and one rule. Within the optional
  `apply_server_side_encryption_by_default` block require `sse_algorithm`
  (`AES256`, `aws:kms` or `aws:kms:dsse`).

[az]: https://docs.aws.amazon.com/elasticloadbalancing/latest/application/application-load-balancers.html#subnets-load-balancer
[sg]: https://docs.aws.amazon.com/elasticloadbalancing/latest/application/load-balancer-update-security-groups.html
[tcp]: https://docs.aws.amazon.com/AWSEC2/latest/APIReference/API_IpPermission.html
[peer]: https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/ec2/vpc_security_group_ingress_rule.go#L405-L414
[db]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/db_instance.html.markdown
[lb]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/lb.html.markdown
[tg]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/lb_target_group.html.markdown
[attach]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/lb_target_group_attachment.html.markdown
[in]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/vpc_security_group_ingress_rule.html.markdown
[out]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/vpc_security_group_egress_rule.html.markdown
[role]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/iam_role.html.markdown
[policy]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/iam_policy.html.markdown
[bind]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/iam_role_policy_attachment.html.markdown
[profile]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/iam_instance_profile.html.markdown
[sse]: https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/s3_bucket_server_side_encryption_configuration.html.markdown
