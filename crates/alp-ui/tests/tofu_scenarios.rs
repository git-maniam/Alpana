//! The three example architectures of `docs/OPENTOFU.md` §4 (S1–S3), built through the inspector
//! and compared with the goldens in `docs/opentofu/goldens/`. `ALPANA_BLESS=1` rewrites them.
//! Every value is made up; none is a credential.

use alp_ui::editor::Editor;
use alp_ui::inspector::InspectorEdit;
use std::path::PathBuf;

/// `(target, key, value)`; an empty key adds the value as a JSON object of properties.
fn build(source: &str, edits: &[(&str, &str, &str)]) -> Editor {
    let mut ed = Editor::new(source);
    for (target, key, value) in edits {
        ed.apply_inspector_edit(InspectorEdit::Tofu {
            target: (*target).into(),
            key: (!key.is_empty()).then(|| (*key).into()),
            value: (*value).into(),
        })
        .unwrap_or_else(|e| panic!("{target} {key}: {e}"));
    }
    ed
}

fn check(name: &str, ed: &Editor) {
    let generated = ed.engine().tofu_generate().expect("generation");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/opentofu/goldens")
        .join(name);
    let bless = std::env::var_os("ALPANA_BLESS").is_some();
    for (section, text) in alp_sync::SECTIONS.iter().zip(&generated.files) {
        let path = dir.join(format!("{section}.tofu"));
        if bless {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, text).unwrap();
        }
        let expected = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(*text, expected, "{}", path.display());
    }
    let open: Vec<_> = generated
        .summary
        .iter()
        .filter(|s| !(s.missing.is_empty() && s.conflicting.is_empty()))
        .map(|s| (&s.address, &s.missing, &s.conflicting))
        .collect();
    assert!(open.is_empty(), "{open:?}");
    assert!(generated.provider_missing.is_empty());

    let reopened = Editor::new(&ed.save_text());
    assert_eq!(reopened.engine().tofu_generate().unwrap(), generated);
}

#[test]
fn s1_aws_three_tier() {
    let source = "architecture-beta
    group net(aws:virtual-private-cloud-vpc)[Network]
    group front(aws:public-subnet)[Front] in net
    group back(aws:private-subnet)[Back] in net
    service lb(aws:arch-elastic-load-balancing)[LB] in front
    service app(aws:arch-amazon-ec2)[App] in front
    service db(aws:arch-amazon-rds)[DB] in back
    service files(aws:arch-amazon-simple-storage-service)[Files]
    lb:R --> L:app
    app:B --> T:db
    app:R --> L:files
";
    let (lb, app, db) = (
        "aws/aws_lb/lb",
        "aws/aws_instance/app",
        "aws/aws_db_instance/db",
    );
    let web = "aws/link/lb→app#0";
    let sql = "aws/link/app→db#0";
    let read = "aws/link/app→files#0";
    let ed = build(
        source,
        &[
            ("aws/provider", "region", "us-east-1"),
            ("aws/aws_vpc/net", "cidr_block", "10.0.0.0/16"),
            ("aws/aws_subnet/front", "cidr_block", "10.0.1.0/24"),
            ("aws/aws_subnet/front", "availability_zone", "us-east-1a"),
            ("aws/aws_subnet/back", "cidr_block", "10.0.2.0/24"),
            ("aws/aws_subnet/back", "availability_zone", "us-east-1b"),
            (lb, "load_balancer_type", "application"),
            (lb, "@pick:subnets", "aws_subnet.back"),
            (lb, "@pick:@clientcidr", "new variable"),
            (
                db,
                "@pick:aws_db_subnet_group/subnet_ids",
                "aws_subnet.front",
            ),
            (app, "ami", "ami-example"),
            (app, "instance_type", "t3.micro"),
            (db, "engine", "postgres"),
            (db, "instance_class", "db.t3.micro"),
            (db, "allocated_storage", "20"),
            (db, "username", "app"),
            (db, "@secret:password", "set"),
            ("aws/aws_s3_bucket/files", "bucket", "example-files"),
            (web, "@relation", "target"),
            (web, "listener_protocol", "HTTPS"),
            (web, "listener_port", "443"),
            (
                web,
                "certificate_arn",
                "arn:aws:acm:us-east-1:000000000000:certificate/example",
            ),
            (web, "target_protocol", "HTTP"),
            (web, "target_port", "80"),
            (sql, "@relation", "network"),
            (sql, "protocol", "tcp"),
            (sql, "from_port", "5432"),
            (read, "@relation", "iam"),
            (read, "actions", r#"["s3:GetObject"]"#),
            (read, "arn_suffixes", r#"["/*"]"#),
        ],
    );
    check("s1", &ed);
}

#[test]
fn s2_azure_aks_with_key_vault() {
    let source = "architecture-beta
    group rg(azure:10007-icon-service-resource-groups)[RG]
    group net(azure:10061-icon-service-virtual-networks)[Network] in rg
    group sub(azure:02742-icon-service-subnet)[Subnet] in net
    service aks(azure:10023-icon-service-kubernetes-services)[AKS] in sub
    service kv(azure:10245-icon-service-key-vaults)[KV] in rg
    aks:R --> L:kv
";
    let rg = "azure/azurerm_resource_group/rg";
    let net = "azure/azurerm_virtual_network/net";
    let sub = "azure/azurerm_subnet/sub";
    let aks = "azure/azurerm_kubernetes_cluster/aks";
    let kv = "azure/azurerm_key_vault/kv";
    let link = "azure/link/aks→kv#0";
    let ed = build(
        source,
        &[
            (
                "azure/provider",
                "subscription_id",
                "00000000-0000-0000-0000-000000000000",
            ),
            (rg, "name", "example-rg"),
            (rg, "location", "eastus"),
            (net, "name", "example-net"),
            (net, "location", "eastus"),
            (net, "address_space", r#"["10.0.0.0/16"]"#),
            (sub, "name", "example-sub"),
            (sub, "address_prefixes", r#"["10.0.1.0/24"]"#),
            (aks, "", r#"{"dns_prefix":"example"}"#),
            (aks, "name", "example-aks"),
            (aks, "location", "eastus"),
            (aks, "default_node_pool.name", "default"),
            (aks, "default_node_pool.vm_size", "Standard_D2s_v3"),
            (aks, "default_node_pool.node_count", "1"),
            (aks, "node_provisioning_profile.mode", "Manual"),
            (kv, "name", "example-kv"),
            (kv, "location", "eastus"),
            (kv, "sku_name", "standard"),
            (kv, "tenant_id", "00000000-0000-0000-0000-000000000000"),
            (link, "@relation", "iam"),
            (link, "role", "Key Vault Secrets User"),
        ],
    );
    check("s2", &ed);
}

#[test]
fn s3_google_cloud_run_with_cloud_sql() {
    let source = "architecture-beta
    service run(gcp:cloud-run)[Run]
    service db(gcp:cloud-sql)[DB]
    service secret(gcp:secret-manager)[Secret]
    run:R --> L:db
";
    let run = "gcp/google_cloud_run_v2_service/run";
    let db = "gcp/google_sql_database_instance/db";
    let link = "gcp/link/run→db#0";
    let ed = build(
        source,
        &[
            ("gcp/provider", "project", "example-project"),
            ("gcp/provider", "region", "us-central1"),
            (run, "name", "example-run"),
            (run, "location", "us-central1"),
            (
                run,
                "template.containers[0].image",
                "us-docker.pkg.dev/cloudrun/container/hello",
            ),
            (db, "database_version", "POSTGRES_16"),
            (db, "settings.tier", "db-f1-micro"),
            (db, "@secret:root_password", "set"),
            (
                "gcp/google_secret_manager_secret/secret",
                "secret_id",
                "example-secret",
            ),
            (
                "gcp/google_secret_manager_secret/secret",
                "replication.auto.@add",
                "0",
            ),
            (
                "gcp/google_secret_manager_secret/secret",
                "@pick:@secretvalue",
                "db_root_password",
            ),
            (link, "@relation", "iam"),
            (link, "role", "roles/cloudsql.client"),
            (link, "account_id", "example-run"),
        ],
    );
    check("s3", &ed);
}

/// Offline; `tofu validate` needs the providers and stays a manual step.
#[test]
fn goldens_are_tofu_fmt_clean() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/opentofu/goldens");
    let status = std::process::Command::new("tofu")
        .args(["fmt", "-check", "-recursive"])
        .arg(&dir)
        .status();
    match status {
        Ok(status) => assert!(status.success(), "goldens are not tofu fmt clean"),
        Err(e) if std::env::var_os("ALPANA_REQUIRE_TOFU").is_none() => eprintln!("SKIP: {e}"),
        Err(e) => panic!("tofu: {e}"),
    }
}
