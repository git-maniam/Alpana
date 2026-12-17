# OpenTofu for Enterprise Diagrams (CR-010)

Status: **Draft for review** · Owner: product · Date: 2026-12-17
Builds on [ENTERPRISE_HLD_SPEC.md](ENTERPRISE_HLD_SPEC.md); plan and owner Q&A in [OPENTOFU_PLAN.md](OPENTOFU_PLAN.md).

The AWS, Azure and Google Cloud diagrams (`architecture-beta` with a vendor preset) also produce and read **OpenTofu v1.13** code, next to Mermaid and Python. Drawing and setting properties generates OpenTofu; pasting OpenTofu redraws the canvas. Specification only: nothing here is implemented.

## 1. Decisions

| ID | Topic | Decision |
|---|---|---|
| D1 | Scope | The three vendor presets only; one cloud per diagram. Other vendors' icons are diagram-only. |
| D2 | Properties | Stored in the `%% @alpana` layout block. Mermaid stays valid. |
| D3 | Connectors | Network connectivity, IAM/identity, Dependency, Data flow (diagram only), Load-balancer target, Event trigger, Encryption key, Containment. |
| D4 | Coverage | M-TOFU1: about 30–45 resource types per cloud. M-TOFU2: full coverage. |
| D5 | Strict mode | "Strictly align with OpenTofu" turns on at once. Violations are marked on the canvas and in Problems, and OpenTofu output skips them. |
| D6 | Unmapped HCL | Draw what maps. Modules become a group. Everything else is kept verbatim, re-emitted unchanged, and listed as "kept, not drawn". |
| D7 | Editing | The OpenTofu side is editable; changes apply only through the Redraw dialog. |
| D8 | CLI | Optional `tofu fmt` only, if `tofu` is on PATH. No init, validate or network. |
| D9 | Layout of code | One sectioned view; export writes `versions.tofu`, `providers.tofu`, `variables.tofu`, `main.tofu`, `outputs.tofu`. |
| D10 | Secrets | Literals allowed, each with a plain-text warning. The one-click fix is an `ephemeral` + `sensitive` variable feeding a write-only argument where one exists, else a `sensitive` variable with a "still stored in state" warning. |

## 2. Research findings (verified 2026-12-17)

- Latest stable OpenTofu is v1.13.11 (2026-11-30); no 1.14. Licence MPL-2.0. HCL is OpenTofu's fork of `hcl/v2` 2.20.1. [Releases](https://github.com/opentofu/opentofu/releases), [go.mod](https://github.com/opentofu/opentofu/blob/v1.13.11/go.mod)
- Latest providers: `hashicorp/aws` 6.75.0, `azurerm` 5.16.0, `google` 8.12.0. Default registry is `registry.opentofu.org`. [Requirements](https://opentofu.org/docs/v1.13/language/providers/requirements/)
- A `.tofu` file makes OpenTofu ignore the `.tf` with the same base name. Override files are `*_override.tf|tofu`. [Files](https://opentofu.org/docs/v1.13/language/files/)
- `tofu fmt -` reads stdin. [fmt](https://opentofu.org/docs/v1.13/cli/commands/fmt/)
- Style: two-space indent, aligned `=`, meta-arguments first, arguments before blocks. [Style](https://opentofu.org/docs/v1.13/language/syntax/style/)
- Identifiers: letters, digits, `_`, `-`; no leading digit. [Syntax](https://opentofu.org/docs/v1.13/language/syntax/configuration/). Literal `${` and `%{` are written `$${` and `%%{`. [Strings](https://opentofu.org/docs/v1.13/language/expressions/strings/)
- `lifecycle.enabled` (1.11) cannot be combined with `count` or `for_each`. [enabled](https://opentofu.org/docs/v1.13/language/meta-arguments/enabled/). `lifecycle.destroy` is new in 1.12. [1.12](https://opentofu.org/docs/v1.12/intro/whats-new/)
- Sensitive values are still plain text in state and plan; ephemeral values are never stored. [Ephemerality](https://opentofu.org/docs/v1.13/language/ephemerality/), [write-only](https://opentofu.org/docs/v1.13/language/ephemerality/write-only-attributes/)
- A provider `for_each` needs an `alias`; `version` inside `provider` is deprecated. [Providers](https://opentofu.org/docs/v1.13/language/providers/configuration/)
- 1.13 removes WinRM connections and adds experimental symbol libraries. [1.13.0](https://opentofu.org/blog/opentofu-1-13-0/)
- Provider "required" arguments are not enough for a usable resource: `aws_instance`, `aws_lb` and `aws_security_group` list none. Sources: provider docs at the tags above (`website/docs/r/` in each `hashicorp/terraform-provider-*` repository).

## 3. Use cases

| ID | Use case | Result |
|---|---|---|
| UC-T1 | Start a vendor diagram | OpenTofu side shows provider and versions |
| UC-T2 | Place a resource, fill required properties | Block appears; missing arguments are listed |
| UC-T3 | Draw network connectivity | Rules with ports, protocol, direction |
| UC-T4 | Grant access | Role, policy or role assignment |
| UC-T5 | Nest in VPC/VNet/subnet/resource group | Reference arguments set |
| UC-T6 | Turn Strict on or off | Violations marked or cleared; nothing deleted |
| UC-T7 | View, edit, apply OpenTofu | Redraw dialog, then canvas update |
| UC-T8 | Paste `.tf`/`.tofu` | Drawn / kept / ignored review, then canvas |
| UC-T9 | Export a folder | The five files |
| UC-T10 | Format with `tofu fmt` | Formatted text, or the error shown |
| UC-T11 | Fix a violation | One-click fix, Problem clears |
| UC-T12 | Reopen in an older build | Diagram opens; `tofu` data survives a save |

## 4. User scenarios

**S1, AWS three-tier.** Pick Amazon Web Services. Drag a VPC group, two subnets, a load balancer, EC2, RDS and S3. The inspector asks for CIDRs, AMI, instance type and database class. Draw ALB → EC2 as *Network* (tcp 443) and EC2 → RDS (tcp 5432); draw EC2 → S3 as *IAM* (read). Canvas labels read `tcp/443`, `tcp/5432`, `s3:read`. OpenTofu shows security groups and ingress rules, an IAM role, policy and instance profile, and the database password as an ephemeral variable feeding `password_wo`. Python output is unchanged by the properties.

**S2, Azure AKS with Key Vault.** A resource group contains a VNet, subnet, AKS and Key Vault. AKS → Key Vault *IAM* (secrets user) produces `azurerm_role_assignment` with the cluster identity; Key Vault gets `rbac_authorization_enabled = true`.

**S3, GCP Cloud Run with Cloud SQL.** Cloud Run → Cloud SQL *IAM* produces a service account and `google_project_iam_member`; the Secret Manager secret feeds the database password through `secret_data_wo`.

**S4, paste a module-based file.** The review lists drawn resources, two modules as groups, and variables, locals, outputs and data sources as *kept*. Apply draws the canvas. Exporting re-emits kept blocks byte for byte.

**S5, Strict on in a mixed diagram.** A free arrow, a Python-only shape (CR-004) and a GitHub icon get markers. Problems offers "Choose relation" for the arrow. The status chip reads "3 items not in OpenTofu".

## 5. UX

- **Gallery:** an "OpenTofu" format label on the three vendor cards, from a new semantic token in `resources/brand/tokens.json`.
- **Palette:** Strict shows only mappable items, plus a section **Infrastructure Connectors**.
- **Inspector:** a form per resource type, asked fields first with markers, defaults and inline checks (CIDR, port range, name); a **Relation** field on edges; the **Strictly align with OpenTofu** toggle on the Diagram tab (also in the Code toolbar).
- **Code tab:** a third side, **OpenTofu**, for the three presets, with HCL highlighting and Apply/Discard.
- **Preview pane (OpenTofu side):** a resource summary (type, name, count, missing arguments), not a drawing.
- **Status chip** and Problems codes `tofu.*`.

## 6. Usability guidelines

1. Never lose user text.
2. Show every generated change before it applies.
3. Asked fields come first.
4. Errors are plain language with a one-click fix.
5. Keyboard and VoiceOver labels on every control.
6. Proper Case labels; provider argument names in monospace.
7. No blocking dialogs except Redraw, secret warnings and overwrite on export.
8. Follow the CR-004 and CR-006 patterns.

## 7. Data model and storage

A new optional sidecar field `tofu`, skipped when empty so existing files re-save byte-identical:

- `strict: bool`
- `provider { region | location | project, … }`
- `resources: { <layout key>: { type, name, args } }`
- `links: { <edge key>: { relation, args } }`
- `kept: [verbatim block]`

Caps: 2,000 resources, 10 MB. Validated on read. Older builds keep it through `BlockExtras.extra` (`crates/alp-sync/src/sidecar.rs`). Undo goes through `SideRest` and `same_content` (`crates/alp-sync/src/document.rs`). The resource name is the Mermaid id, sanitised to the identifier rules (a leading digit gets a `_` prefix); collisions get a numeric suffix.

## 8. Generation

- Canonical `tofu fmt` style, deterministic: an unchanged model gives identical text.
- Order: `terraform`, `provider`, `variable`, `locals`, `data`, resources (containers first), `module`, `output`, kept blocks.
- `required_version = "~> 1.13"`; providers `~> 6.0`, `~> 5.0`, `~> 8.0`.
- References are expressions (`aws_vpc.main.id`), never copied literals.
- Companion resources are implicit: security group per endpoint, instance profile, target group attachment, S3 encryption resource. One S3 bucket notification resource per bucket, however many edges (to be confirmed, §17).
- Secrets follow D10. A write-only argument also gets its `_wo_version`.
- A resource with a missing provider-required argument is still emitted, with a `# TODO` comment and a Problem.

## 9. Reading OpenTofu

- A hand-written safe-subset HCL lexer and parser, in the style of `python_parse.rs`. Nothing is evaluated.
- Limits: 10 MB, nesting depth 64, 2,000 resources.
- Resource type maps to an icon through the catalogue; references and `depends_on` become typed connectors.
- **Any** unrecognised block or expression is kept verbatim (`ephemeral`, `removed`, `moved`, `import`, `check`, `symbols`, future ones).
- A new review variant in `paste_dialog::Review` lists drawn / kept / ignored; the flow reuses `begin_paste` and `resolve_paste`.

## 10. Resource catalogue (M-TOFU1)

Columns: resource type (provider prefix omitted), icon code (`–` means a companion with no icon of its own), provider-required arguments. `[x]` is a nested block; *wo* marks a write-only secret. The shipped catalogue adds an **asked** list per type (for example `ami`, `instance_type`).

### 10.1 AWS (`aws_`, icons `aws:`)

| Type | Icon | Required |
|---|---|---|
| vpc | arch-amazon-virtual-private-cloud (group) | none |
| subnet | private-subnet (group) | vpc_id |
| internet_gateway / nat_gateway | res-amazon-vpc-internet-gateway / res-amazon-vpc-nat-gateway | none |
| eip | res-amazon-ec2-elastic-ip-address | none |
| route_table, route_table_association | – | vpc_id; route_table_id |
| security_group | – | none |
| vpc_security_group_ingress_rule / egress_rule | – | ip_protocol, security_group_id |
| lb | arch-elastic-load-balancing | none |
| lb_target_group, lb_target_group_attachment, lb_listener | – | none; target_group_arn, target_id; load_balancer_arn, [default_action] |
| instance | arch-amazon-ec2 | none |
| launch_template, autoscaling_group | arch-amazon-ec2-auto-scaling | none; min_size, max_size |
| lambda_function (+ permission, event_source_mapping) | arch-aws-lambda | function_name, role |
| ecs_cluster, ecs_service | arch-amazon-elastic-container-service | name |
| eks_cluster | arch-amazon-elastic-kubernetes-service | name, role_arn, [vpc_config] |
| db_instance / rds_cluster | arch-amazon-rds / arch-amazon-aurora | instance_class (*wo* password_wo) / engine (*wo* master_password_wo) |
| dynamodb_table | arch-amazon-dynamodb | name, hash_key, [attribute] |
| elasticache_replication_group | arch-amazon-elasticache | replication_group_id, description (*wo* auth_token_wo) |
| s3_bucket (+ sse configuration, notification) | arch-amazon-simple-storage-service | none; bucket, [rule]; bucket |
| cloudfront_distribution | arch-amazon-cloudfront | enabled, [origin, default_cache_behavior, restrictions, viewer_certificate] |
| route53_zone, route53_record | arch-amazon-route-53, res-amazon-route-53-hosted-zone | name; zone_id, name, type |
| wafv2_web_acl | arch-aws-waf | scope, [default_action, visibility_config] |
| acm_certificate | arch-aws-certificate-manager | domain_name (*wo* private_key_wo) |
| apigatewayv2_api | arch-amazon-api-gateway | name, protocol_type |
| sqs_queue / sns_topic (+ subscription) | arch-amazon-simple-queue-service / arch-amazon-simple-notification-service | none; topic_arn, protocol, endpoint |
| cloudwatch_event_rule, event_target | arch-amazon-eventbridge | none; rule, arn |
| sfn_state_machine | arch-aws-step-functions | definition, role_arn |
| iam_role, iam_policy, role_policy_attachment, instance_profile | res-aws-identity-access-management-role | assume_role_policy; policy; role, policy_arn; none |
| kms_key | arch-aws-key-management-service | none |
| secretsmanager_secret, secret_version | arch-aws-secrets-manager | none; secret_id (*wo* secret_string_wo) |
| ec2_transit_gateway | arch-aws-transit-gateway | none |

### 10.2 Azure (`azurerm_`, icons `azure:`)

N = name, RG = resource_group_name, L = location. Icon codes are `<number>-icon-service-<name>`.

| Type | Icon | Required |
|---|---|---|
| resource_group | 10007-…-resource-groups (group) | N, L |
| virtual_network / subnet | 10061-…-virtual-networks / 02742-…-subnet (groups) | N,RG,L / N,RG,virtual_network_name |
| network_security_group, rule, subnet association | 10067-…-network-security-groups | N,RG,L; +protocol, access, priority, direction; subnet_id, network_security_group_id |
| application_security_group | 10244-…-application-security-groups | N,RG,L |
| public_ip / nat_gateway | 10069-…-public-ip-addresses / 10310-…-nat | N,RG,L,allocation_method / N,RG,L |
| application_gateway | 10076-…-application-gateways | N,RG,L,[sku, frontend_ip_configuration, frontend_port, gateway_ip_configuration, backend_address_pool, …] |
| lb, backend pool, NIC association | 10062-…-load-balancers | N,RG,L; N,loadbalancer_id |
| linux/windows_virtual_machine, network_interface | 10021-…-virtual-machine, 10080-…-network-interfaces | N,RG,L,size,network_interface_ids,[os_disk]; N,RG,L,[ip_configuration] |
| linux_virtual_machine_scale_set | 10034-…-vm-scale-sets | N,RG,L,sku,admin_username,[network_interface, os_disk] |
| kubernetes_cluster | 10023-…-kubernetes-services | N,RG,L,[default_node_pool], node_provisioning_profile (§17) |
| container_app_environment, container_app | 02989-…-container-apps-environments | N,RG,L; N,RG,container_app_environment_id,revision_mode,[template] |
| service_plan / linux_web_app | 00046-…-app-service-plans / 10035-…-app-services | N,RG,L,os_type,sku_name / N,RG,L,service_plan_id,[site_config] |
| linux_function_app (flex: function_app_flex_consumption) | 10029-…-function-apps | N,RG,L,service_plan_id,[site_config] |
| storage_account, storage_container | 10086-…-storage-accounts, 10839-…-storage-container | N,RG,L,account_tier,account_replication_type; N,storage_account_id |
| mssql_server, mssql_database | 10132-…-sql-server, 10130-…-sql-database | N,RG,L,version (*wo*); N,server_id |
| postgresql_flexible_server | 10131-…-azure-database-postgresql-server | N,RG,L (*wo*) |
| cosmosdb_account | 10121-…-azure-cosmos-db | N,RG,L,offer_type,[consistency_policy, geo_location] |
| managed_redis (preferred), redis_cache | 03675-…-azure-managed-redis, 10137-…-cache-redis | N,RG,L,sku_name; +capacity, family |
| key_vault, key_vault_key | 10245-…-key-vaults | N,RG,L,sku_name,tenant_id,rbac_authorization_enabled; N,key_vault_id,key_type,key_opts |
| user_assigned_identity, role_assignment | 10227-…-managed-identities | N,RG,L; scope, principal_id, role name or id |
| servicebus_namespace / eventhub_namespace | 10836-…-azure-service-bus / 00039-…-event-hubs | N,RG,L,sku |
| eventgrid_system_topic, event_subscription | 02073-…-system-topic, 10221-…-event-grid-subscriptions | N,RG,L,topic_type; N,scope |
| api_management | 10042-…-api-management-services | N,RG,L,publisher_name,publisher_email,sku_name |
| cdn_frontdoor_profile / dns_zone | 10073-…-front-door-and-cdn-profiles / 10064-…-dns-zones | N,RG,sku_name / N,RG |
| firewall | 10084-…-firewalls | N,RG,L,sku_name,sku_tier |
| log_analytics_workspace / application_insights | 00009-…-log-analytics-workspaces / 00012-…-application-insights | N,RG,L / +application_type |
| disk_encryption_set, storage_account_customer_managed_key | 00398-…-disk-encryption-sets | N,RG,L,[identity],key_vault_key_id; storage_account_id,key_vault_key_id |

### 10.3 Google Cloud (`google_`, icons `gcp:`)

| Type | Icon | Required |
|---|---|---|
| compute_network / compute_subnetwork | virtual-private-cloud (group) / – | name / name, network |
| compute_firewall | cloud-firewall-rules | name, network |
| compute_router, router_nat | cloud-router, cloud-nat | name; name, router, source_subnetwork_ip_ranges_to_nat |
| compute_address | cloud-external-ip-addresses | name |
| compute_instance, instance_template, region_instance_group_manager | compute-engine | name, machine_type, [boot_disk, network_interface]; machine_type, [disk, network_interface]; name, base_instance_name, [version] |
| compute_backend_service, url_map, target_https_proxy, global_forwarding_rule, region_network_endpoint_group | cloud-load-balancing | name; name; name, url_map; name; name, region |
| container_cluster, container_node_pool | google-kubernetes-engine | name; cluster |
| cloud_run_v2_service | cloud-run | name, location, [template] |
| cloudfunctions2_function | cloud-functions | name, location |
| sql_database_instance, sql_database, sql_user | cloud-sql | database_version, [settings.tier] (*wo* root_password_wo); name, instance; name, instance (*wo* password_wo) |
| spanner_instance / bigtable_instance | cloud-spanner / bigtable | config, display_name / name, [cluster] |
| firestore_database / redis_instance | firestore / memorystore | name, location_id, type / name, memory_size_gb |
| storage_bucket, storage_bucket_iam_member | cloud-storage | name, location; bucket, role, member |
| bigquery_dataset, bigquery_table | bigquery | dataset_id; dataset_id, table_id |
| pubsub_topic, pubsub_subscription | pubsub | name; name, topic |
| eventarc_trigger | eventarc | name, location, [matching_criteria, destination] |
| service_account, project_iam_member | identity-and-access-management | §17; project, role, member |
| kms_key_ring, kms_crypto_key, kms_crypto_key_iam_member | key-management-service | name, location; name, key_ring; §17 |
| secret_manager_secret, secret_version | secret-manager | secret_id, [replication]; secret (*wo* secret_data_wo) |
| dns_managed_zone | cloud-dns | name, dns_name |
| compute_security_policy | cloud-armor | name |

`google_api_gateway_api` is left out: it needs the `google-beta` provider.

## 11. Connector semantics

The catalogue maps (source type, target type, relation) to resources and arguments, so no code is special-cased per pair.

| Relation | AWS | Azure | GCP |
|---|---|---|---|
| Network | security group ingress and egress rules | NSG rules or application security groups | `compute_firewall` with tags or service accounts |
| IAM | role, policy, instance profile | managed identity + `role_assignment` | service account + `*_iam_member` |
| Load-balancer target | `lb_listener` → `lb_target_group` + attachment | backend pool + NIC association; App Gateway inline | `backend_service.backend.group` + URL map, proxy, forwarding rule |
| Event trigger | `lambda_event_source_mapping`, `sns_topic_subscription`, `cloudwatch_event_target` + `lambda_permission`, `s3_bucket_notification` | `eventgrid_event_subscription` | `eventarc_trigger`, `pubsub_subscription` push |
| Encryption key | per-resource argument (`kms_key_id`, `kms_master_key_id`, …); S3 SSE resource | `customer_managed_key`, `key_vault_key_id`, `disk_encryption_set` | `kms_key_name`, `kms_key_self_link`, … |
| Dependency | `depends_on` | `depends_on` | `depends_on` |
| Data flow | Mermaid only; refused in Strict | same | same |
| Containment (groups) | VPC and subnet references | resource group, VNet, subnet | network and subnetwork |

On Mermaid each relation is an ordinary edge with a label such as `tcp/443`.

## 12. Sync and compatibility

- Other diagram kinds are unchanged; files without `tofu` re-save byte-identical.
- Property edits change neither Mermaid nor Python output.
- CR-004 foreign shapes are allowed outside Strict and left out of OpenTofu with a warning.
- Apply on the OpenTofu side makes minimal Mermaid edits, matched by resource name.

## 13. Security

- Never run pasted code. The only process is the optional `tofu fmt -` over stdin, with a timeout.
- No network and no provider downloads.
- Input caps (§9); secret-literal warnings (D10).
- Export warns and confirms before writing into a folder with `.tf` or `.tofu` files, because `.tofu` hides the same-named `.tf`.
- Exports carry no brand decoration.

## 14. Architecture

- New crate `alp-tofu` (lexer, parser, generator, catalogue loader), beside `alp-render`; it names no diagram kind.
- Data in `resources/tofu/{aws,azure,gcp}.json`, keyed by icon code.
- Availability follows the preset (`alp_icons::presets`), not the kind, unlike `DiagramKind::python_target`.
- `CodeLang::OpenTofu` and `ExportFormat::OpenTofu` (`crates/alp-app/src/main.rs`); `hcl_highlight.rs` beside `python_highlight.rs`.
- ADR-0029 at implementation start. No new crates preferred; any must support macOS 12.

## 15. Milestones

- **M-TOFU1:** T1 ADR and catalogue check → T2 sidecar and catalogue → T3 generator, highlighter, Code side → T4 inspector forms, connectors, Strict → T5 reader and Redraw → T6 folder export and fmt → T7 by-eye pass, tests, docs.
- **M-TOFU2:** full coverage from a committed offline provider-schema dump and `cargo xtask tofu-catalogue`; more relations (peering, private endpoints, DNS); `count`/`for_each` drawn as stacked shapes; modules opened as nested diagrams.

## 16. Tests and acceptance

- Golden generator output for S1–S3.
- Generate → parse → same model.
- Kept blocks re-emitted byte for byte.
- Strict diagnostics; old and new sidecar compatibility.
- Fuzzing of the HCL reader.
- Every catalogue icon code exists in the generated packs.
- By-eye screenshots of the three Code tab sides.

## 17. Open items

- The §10 arguments were read by small-model subagents and not spot-checked. Re-check every type in T1, especially AKS `node_provisioning_profile`.
- Partly read pages: `aws_autoscaling_group`, `aws_wafv2_web_acl`, `google_compute_url_map`, `google_compute_global_forwarding_rule`, `google_compute_backend_service`, `google_container_cluster`.
- Not read (fetch refused): `google_service_account`, `google_kms_crypto_key_iam_member`.
- Not checked: companions such as `aws_ecs_task_definition` and `aws_db_subnet_group`; the one-notification-per-bucket rule.
- No icon of their own yet: AWS route table, security group, target group; GCP subnetwork.
