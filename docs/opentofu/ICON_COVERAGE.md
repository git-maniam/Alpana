# Which icons have an OpenTofu resource

Measured from `tofu providers schema -json` (AWS 6.75.0, azurerm 5.16.0, google 8.12.0) against the bundled icon packs, by `tools/tofu-schema/coverage.py`. The per-icon list is [icon-coverage.tsv](icon-coverage.tsv).

| | AWS | Azure | GCP |
|---|---|---|---|
| Resource types in the provider | 1,775 | 1,115 | 1,423 |
| Icons in the pack (services and resources, no groups or categories) | 768 | 645 | 214 |
| Icons Alpana draws and generates now | 65 | 73 | 52 |
| Icons whose name matches a resource (exact or family) | 150 | 131 | 47 |

## How to read it

- **Supported now** (`supported_now = yes`) is what a person can use today: Alpana draws the icon from OpenTofu, writes the resource back, and the catalogue has the provider schema behind it. That is 190 icons (AWS grew by 30 in the first breadth batch, 2026-12-19; every new type was generated and passed `tofu validate`, see `alp-sync/tests/tofu_validate.rs`); Azure grew by 28 in the second and Google by 25 in the third. A fourth step (same day) added the types that need nested blocks the provider schema itself requires: 9 for Azure and 4 for AWS.
- **The match columns are a lower bound.** A name match finds only 51 of those 92 (55%), so the true number of icons with a resource is higher than the table. The rest are real services whose names differ from the resource (an Aurora icon and `aws_rds_cluster`, "Kubernetes services" and `azurerm_kubernetes_cluster`).
- **`exact`** means the icon name equals a resource type; **`family`** means the name starts the resource type (for example Amazon API Gateway and the 39 `aws_api_gateway_*` and `aws_apigatewayv2_*` types). Neither is an approval: a person confirms each before it joins a catalogue (ADR-0029, no invented icon or schema).
- Many icons are not services: AWS "Resource" icons are drawings of one service, and Azure has many classic or portal-only entries. They have no resource of their own and are expected to show `none`.
