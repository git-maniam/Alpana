use alp_ui::{editor::Editor, inspector::InspectorEdit};

#[test]
fn aws_region_edits_generate_and_undo() {
    let mut editor = Editor::new("architecture-beta\n    service vm(aws:arch-amazon-ec2)[VM]\n");
    editor
        .apply_inspector_edit(InspectorEdit::Tofu {
            target: "aws/provider".into(),
            key: Some("region".into()),
            value: "ap-south-1".into(),
        })
        .unwrap();
    let reopened = Editor::new(&editor.save_text());
    let generated = reopened.engine().tofu_generate().unwrap();
    assert!(generated.files[1].contains("ap-south-1"));
    assert!(!generated.provider_missing.contains(&"region".to_owned()));
    editor.dispatch(alp_canvas::CanvasAction::Undo).unwrap();
    assert!(editor.engine().tofu().is_none());
}

#[test]
fn aws_region_field_is_visible() {
    use egui_kittest::{kittest::Queryable, Harness};
    let mut h = Harness::new_ui_state(
        |ui, ed: &mut Editor| ed.ui(ui),
        Editor::new("architecture-beta\n    service vm(aws:arch-amazon-ec2)[VM]\n"),
    );
    h.run();
    h.get_by_label("AWS region");
}

#[test]
fn region_waits_for_layout_storage_and_disappears_on_document_switch() {
    use egui_kittest::{kittest::Queryable, Harness};
    let mut editor = Editor::new("architecture-beta\n    service vm(aws:arch-amazon-ec2)[VM]\n");
    editor.set_store_layout_in_file(false);
    let mut h = Harness::new_ui_state(|ui, ed: &mut Editor| ed.ui(ui), editor);
    h.run();
    assert!(h.query_by_label("AWS region").is_none());
    assert!(!h.state().store_layout_in_file());
    h.get_by_label("Store layout in file").click();
    h.run();
    h.get_by_label("AWS region");
    h.state_mut().open_text("flowchart TD\n A --> B\n");
    h.run();
    assert!(h.query_by_label("AWS region").is_none());
}

fn change(ed: &mut Editor, target: &str, key: Option<&str>, value: &str) {
    ed.apply_inspector_edit(InspectorEdit::Tofu {
        target: target.into(),
        key: key.map(str::to_owned),
        value: value.into(),
    })
    .unwrap();
}

#[test]
fn typed_extras_remain_editable_on_both_tabs_for_each_provider() {
    for (cloud, icon, ty, provider, property, extra, field) in [
        (
            "aws",
            "aws:arch-amazon-ec2",
            "aws_instance",
            "aws",
            r#"{"profile":"engineering"}"#,
            r#"{"monitoring":true,"tags":{"Environment":"dev"}}"#,
            "monitoring",
        ),
        (
            "azure",
            "azure:10021-icon-service-virtual-machine",
            "azurerm_linux_virtual_machine",
            "azurerm",
            r#"{"tenant_id":"example"}"#,
            r#"{"tags":{"Environment":"dev"}}"#,
            "tags",
        ),
        (
            "gcp",
            "gcp:compute-engine",
            "google_compute_instance",
            "google",
            r#"{"zone":"us-east1-b"}"#,
            r#"{"labels":{"environment":"dev"}}"#,
            "labels",
        ),
    ] {
        let src = format!("architecture-beta\n    service vm({icon})[VM]\n");
        let mut ed = Editor::new(&src);
        let target = format!("{cloud}/{ty}/vm");
        if cloud == "azure" {
            change(&mut ed, "azure/choose/vm", Some("@type"), ty);
        }
        change(&mut ed, &format!("{cloud}/provider"), None, property);
        change(&mut ed, &target, None, extra);
        assert_eq!(ed.source(), src);
        let mut reopened = Editor::new(&ed.save_text());
        let g = reopened.engine().tofu_generate().unwrap();
        assert!(g.files[0].contains(&format!("hashicorp/{provider}")));
        assert!(g.files[1].contains(&format!("provider \"{provider}\"")));
        assert!(g.files[1].contains(property.split('"').nth(1).unwrap()));
        assert!(g.provider_ignored.is_empty());
        if cloud == "azure" {
            assert_eq!(g.files[1].matches("features {").count(), 1);
        }
        assert!(g.files[3].contains(&format!("resource \"{ty}\" \"vm\"")));
        assert!(g.files[3].contains("dev"));
        let Some(alp_core::TofuSidecar::V1(data)) = reopened.engine().tofu() else {
            panic!()
        };
        let r = reopened.engine().tofu_resolution().unwrap();
        let form = alp_sync::tofu_form::form(&r, Some(data), Some("vm")).unwrap();
        assert!(form.fields.iter().any(|f| f.name == field && f.editable));
        if cloud == "gcp" {
            change(&mut reopened, &target, Some("boot_disk.source"), "disk1");
            assert!(reopened.engine().tofu_generate().unwrap().files[3].contains("\"disk1\""));
        }
        change(&mut reopened, &target, Some(field), "");
        assert!(
            !reopened.engine().tofu_generate().unwrap().files[3].contains(&format!("{field} ="))
        );
        reopened.dispatch(alp_canvas::CanvasAction::Undo).unwrap();
        assert!(reopened.engine().tofu_generate().unwrap().files[3].contains(field));
    }
}

#[test]
fn invalid_or_sensitive_json_never_partially_updates_a_resource() {
    let mut ed = Editor::new("architecture-beta\n    service vm(aws:arch-amazon-ec2)[VM]\n");
    let target = "aws/aws_instance/vm";
    let before = ed.save_text();
    for text in [
        r#"{"monitoring":true,"bogus":1}"#,
        r#"{"monitoring":"yes"}"#,
        r#"{"arn":"bad"}"#,
        r#"{"password":"bad"}"#,
        r#"{"provisioner":"bad"}"#,
        "{}",
    ] {
        assert!(ed
            .apply_inspector_edit(InspectorEdit::Tofu {
                target: target.into(),
                key: None,
                value: text.into()
            })
            .is_err());
        assert_eq!(ed.save_text(), before);
    }
    change(&mut ed, target, Some("ami"), "${file(\"example\")}");
    assert!(ed.engine().tofu_generate().unwrap().files[3].contains("$${file"));
}

#[test]
fn repeated_interfaces_preserve_their_own_subnets_and_respect_limits() {
    let source = "architecture-beta\n group net(gcp:virtual-private-cloud)[Network]\n group sub(gcp:cloud-network)[Subnet] in net\n service vm(gcp:compute-engine)[VM] in sub\n";
    let mut ed = Editor::new(source);
    let target = "gcp/google_compute_instance/vm";
    let first = "network_interface[0].subnetwork";
    let second = "network_interface[1].subnetwork";
    let r = ed.engine().tofu_resolution().unwrap();
    let form = alp_sync::tofu_form::form(&r, None, Some("vm")).unwrap();
    assert!(form
        .fields
        .iter()
        .any(|f| f.name == first && !f.editable && f.value == "google_compute_subnetwork.sub.id"));
    for (key, value) in [
        (first, "bad"),
        ("network_interface[0].@remove", "1"),
        ("network_interface.@add", "0"),
        ("boot_disk.@add", "1"),
        (second, "bad"),
    ] {
        assert!(ed
            .apply_inspector_edit(InspectorEdit::Tofu {
                target: target.into(),
                key: Some(key.into()),
                value: value.into()
            })
            .is_err());
        assert!(ed.engine().tofu().is_none());
    }
    change(&mut ed, target, Some("network_interface.@add"), "1");
    change(&mut ed, target, Some(second), "secondary");
    let mut reopened = Editor::new(&ed.save_text());
    let main = &reopened.engine().tofu_generate().unwrap().files[3];
    assert_eq!(main.matches("network_interface {").count(), 2);
    assert_eq!(main.matches("google_compute_subnetwork.sub.id").count(), 1);
    assert!(main.contains("\"secondary\""));
    change(
        &mut reopened,
        target,
        Some("network_interface[1].@remove"),
        "2",
    );
    assert_eq!(
        reopened.engine().tofu_generate().unwrap().files[3]
            .matches("network_interface {")
            .count(),
        1
    );
    reopened.dispatch(alp_canvas::CanvasAction::Undo).unwrap();
    assert_eq!(&reopened.engine().tofu_generate().unwrap().files[3], main);
}

#[test]
fn ec2_ebs_disks_are_independent_and_optional() {
    let mut ed = Editor::new("architecture-beta\n service vm(aws:arch-amazon-ec2)[VM]\n");
    let target = "aws/aws_instance/vm";
    for (i, device) in ["/dev/sdb", "/dev/sdc"].iter().enumerate() {
        change(
            &mut ed,
            target,
            Some("ebs_block_device.@add"),
            &i.to_string(),
        );
        change(
            &mut ed,
            target,
            Some(&format!("ebs_block_device[{i}].device_name")),
            device,
        );
    }
    change(&mut ed, target, Some("ebs_block_device[0].@remove"), "2");
    let main = &ed.engine().tofu_generate().unwrap().files[3];
    assert!(main.contains("/dev/sdc") && !main.contains("/dev/sdb"));
    change(&mut ed, target, Some("ebs_block_device[0].@remove"), "1");
    assert!(!ed.engine().tofu_generate().unwrap().files[3].contains("ebs_block_device"));
}

#[test]
fn azure_gateway_enforces_its_two_configuration_limit() {
    let mut ed = Editor::new(
        "architecture-beta\n service gw(azure:10076-icon-service-application-gateways)[GW]\n",
    );
    let target = "azure/azurerm_application_gateway/gw";
    change(&mut ed, target, Some("gateway_ip_configuration.@add"), "1");
    let before = ed.save_text();
    assert!(ed
        .apply_inspector_edit(InspectorEdit::Tofu {
            target: target.into(),
            key: Some("gateway_ip_configuration.@add".into()),
            value: "2".into()
        })
        .is_err());
    assert_eq!(ed.save_text(), before);
}

#[test]
fn ec2_disk_controls_add_and_remove_an_instance() {
    use egui_kittest::{kittest::Queryable, Harness};
    let mut ed = Editor::new("architecture-beta\n service vm(aws:arch-amazon-ec2)[VM]\n");
    ed.select(vec![ed.engine().elements()[0].id]);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1300.0, 1500.0))
        .build_ui_state(|ui, ed: &mut Editor| ed.ui(ui), ed);
    h.run();
    h.get_by_label("Add ebs block device").click();
    h.run();
    assert!(h.state().engine().tofu_generate().unwrap().files[3].contains("ebs_block_device {"));
    h.get_by_label("Remove ebs block device").click();
    h.run();
    h.get_by_role_and_label(egui::Role::Button, "ebs block device 1")
        .click();
    h.run();
    assert!(!h.state().engine().tofu_generate().unwrap().files[3].contains("ebs_block_device {"));
}

#[test]
fn documented_alternatives_are_asked_for_and_conflicts_reported() {
    let mut ed = Editor::new(
        "architecture-beta\n    group net(azure:10061-icon-service-virtual-networks)[Net]\n",
    );
    let target = "azure/azurerm_virtual_network/net";
    let rule = "address_space or ip_address_pool".to_owned();
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(generated.summary[0].missing.contains(&rule));
    assert!(!generated.files[3].contains("ip_address_pool {"));
    change(&mut ed, target, Some("address_space"), r#"["10.0.0.0/16"]"#);
    change(&mut ed, target, Some("ip_address_pool.@add"), "0");
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(generated.summary[0].conflicting.contains(&rule));
    assert!(generated.files[3].contains("TODO: only one of address_space"));
}

#[test]
fn a_dependency_on_a_connection_writes_depends_on_and_refuses_cycles() {
    let mut ed = Editor::new(
        "architecture-beta\n    service a(aws:arch-amazon-ec2)[A]\n    service b(aws:arch-amazon-ec2)[B]\n    a:R --> L:b\n    b:B --> T:a\n",
    );
    let first = "aws/link/a→b#0";
    change(&mut ed, first, Some("@relation"), "dependency");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(main.contains("depends_on = [aws_instance.b]"), "{main}");
    assert!(main.find("\"b\"") < main.find("\"a\""), "{main}");

    // The second connection runs the other way, so depending along it closes a cycle.
    let second = InspectorEdit::Tofu {
        target: "aws/link/b→a#0".into(),
        key: Some("@relation".into()),
        value: "dependency".into(),
    };
    let before = ed.save_text();
    assert!(ed.apply_inspector_edit(second).is_err());
    assert_eq!(ed.save_text(), before);

    change(&mut ed, first, Some("@reverse"), "");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(main.contains("depends_on = [aws_instance.a]"), "{main}");
    ed.step_code_history(true).unwrap();
    assert!(ed.engine().tofu_generate().unwrap().files[3].contains("depends_on = [aws_instance.b]"));

    let reopened = Editor::new(&ed.save_text());
    assert_eq!(
        reopened.engine().tofu_generate().unwrap(),
        ed.engine().tofu_generate().unwrap()
    );
    change(&mut ed, first, Some("@relation"), "");
    assert!(!ed.engine().tofu_generate().unwrap().files[3].contains("depends_on"));
}

#[test]
fn network_and_iam_connections_write_their_companions() {
    let mut ed = Editor::new(
        "architecture-beta\n    group net(aws:virtual-private-cloud-vpc)[Net]\n    service app(aws:arch-amazon-ec2)[App] in net\n    service db(aws:arch-amazon-rds)[DB] in net\n    service files(aws:arch-amazon-simple-storage-service)[Files]\n    app:R --> L:db\n    app:B --> T:files\n",
    );
    let network = "aws/link/app→db#0";
    let iam = "aws/link/app→files#0";
    change(&mut ed, network, Some("@relation"), "network");
    change(&mut ed, iam, Some("@relation"), "iam");
    let generated = ed.engine().tofu_generate().unwrap();
    let missing: Vec<_> = generated.summary.iter().flat_map(|s| &s.missing).collect();
    assert!(
        missing.iter().any(|m| *m == "from_port, to_port"),
        "{missing:?}"
    );
    assert!(
        missing.iter().any(|m| m.starts_with("actions on")),
        "{missing:?}"
    );
    assert!(!generated.files[3].contains("aws_iam_policy"));

    change(&mut ed, network, Some("protocol"), "tcp");
    change(&mut ed, network, Some("from_port"), "5432");
    change(&mut ed, iam, Some("actions"), r#"["s3:GetObject"]"#);
    change(&mut ed, iam, Some("arn_suffixes"), r#"["/*"]"#);
    for (target, key, bad) in [
        (network, "protocol", "icmp"),
        (network, "from_port", "0"),
        (network, "to_port", "80"),
        (iam, "actions", r#"["everything"]"#),
        (iam, "arn_suffixes", r#"["${file(1)}"]"#),
    ] {
        let edit = InspectorEdit::Tofu {
            target: target.into(),
            key: Some(key.into()),
            value: bad.into(),
        };
        assert!(ed.apply_inspector_edit(edit).is_err(), "{key}={bad}");
    }
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    for expected in [
        "resource \"aws_security_group\" \"app_sg\"",
        "resource \"aws_security_group\" \"db_sg\"",
        "resource \"aws_vpc_security_group_ingress_rule\" \"db_from_app\"",
        "resource \"aws_vpc_security_group_egress_rule\" \"app_to_db\"",
        "vpc_security_group_ids = [aws_security_group.app_sg.id]",
        "vpc_security_group_ids = [aws_security_group.db_sg.id]",
        "iam_instance_profile   = aws_iam_instance_profile.app_profile.name",
        "\"ec2.amazonaws.com\"",
        "\"${aws_s3_bucket.files.arn}/*\"",
        "resource \"aws_iam_role_policy_attachment\" \"app_policy\"",
    ] {
        assert!(main.contains(expected), "missing {expected}\n{main}");
    }
    // Removing both relations removes every companion.
    change(&mut ed, network, Some("@relation"), "");
    change(&mut ed, iam, Some("@relation"), "");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(!main.contains("aws_security_group") && !main.contains("aws_iam_"));
}

#[test]
fn secrets_are_only_ever_variables() {
    let mut ed = Editor::new(
        "architecture-beta\n    service db(aws:arch-amazon-rds)[DB]\n    service sql(azure:10130-icon-service-sql-server)[S]\n",
    );
    let target = "aws/aws_db_instance/db";
    change(&mut ed, target, Some("@secret:password"), "set");
    let generated = ed.engine().tofu_generate().unwrap();
    let main = &generated.files[3];
    assert!(
        main.contains("password_wo         = var.db_password") || main.contains("password_wo"),
        "{main}"
    );
    assert!(main.contains("password_wo_version = 1"), "{main}");
    for line in ["variable \"db_password\"", "sensitive", "ephemeral"] {
        assert!(generated.files[2].contains(line), "{}", generated.files[2]);
    }
    let reopened = Editor::new(&ed.save_text());
    assert_eq!(reopened.engine().tofu_generate().unwrap(), generated);

    // A literal from an edited file is reported and never written.
    let mut data = match ed.engine().tofu() {
        Some(alp_core::tofu::TofuSidecar::V1(d)) => (**d).clone(),
        _ => panic!("no data"),
    };
    let args = &mut data.resources.get_mut("db").unwrap().args;
    args.clear();
    args.insert(
        "password".into(),
        alp_core::tofu::TofuValue::String {
            value: "hunter2-literal".into(),
        },
    );
    let mut engine = alp_sync::DocumentEngine::from_registry(
        &ed.save_text(),
        alp_sync::EngineSettings::default(),
    );
    engine.set_tofu(data);
    let generated = engine.tofu_generate().unwrap();
    assert!(generated.files.iter().all(|f| !f.contains("hunter2")));
    assert_eq!(
        generated
            .summary
            .iter()
            .map(|s| s.literal_secrets.len())
            .sum::<usize>(),
        1
    );

    change(&mut ed, target, Some("@secret:password"), "");
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(generated.files[2].is_empty());
    assert!(!generated.files[3].contains("password_wo"));
}

#[test]
fn strict_leaves_out_and_reports_what_opentofu_cannot_hold() {
    let mut ed = Editor::new(
        "architecture-beta\n    group cloud(aws:aws-cloud)[Cloud]\n    group net(aws:virtual-private-cloud-vpc)[Net] in cloud\n    service app(aws:arch-amazon-ec2)[App] in net\n    service other(server)[Other]\n    service db(aws:arch-amazon-rds)[DB] in net\n    app:R --> L:other\n",
    );
    assert!(ed.engine().tofu_diagnostics().is_empty());
    change(&mut ed, "aws/provider", Some("@strict"), "true");
    let r = ed.engine().tofu_resolution().unwrap();
    let keys: Vec<_> = r.excluded.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["cloud", "other", "app→other#0"]);
    let diagnostics = ed.engine().tofu_diagnostics();
    for code in [
        "tofu.unmapped",
        "tofu.unmapped_edge",
        "tofu.missing_argument",
    ] {
        assert!(diagnostics.iter().any(|d| d.code == code), "{code}");
    }
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(main.contains("aws_instance") && !main.contains("other"));

    ed.step_code_history(true).unwrap();
    assert!(ed.engine().tofu_resolution().unwrap().excluded.is_empty());
}

#[test]
fn azure_and_google_grants_use_the_principals_identity() {
    let mut ed = Editor::new(
        "architecture-beta\n    service aks(azure:10023-icon-service-kubernetes-services)[AKS]\n    service kv(azure:10245-icon-service-key-vaults)[KV]\n    aks:R --> L:kv\n",
    );
    let link = "azure/link/aks→kv#0";
    change(&mut ed, link, Some("@relation"), "iam");
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(generated
        .summary
        .iter()
        .any(|s| s.missing.iter().any(|m| m == "role on kv")));
    assert!(!generated.files[3].contains("azurerm_role_assignment"));
    change(&mut ed, link, Some("role"), "Key Vault Secrets User");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    for expected in [
        "resource \"azurerm_role_assignment\" \"aks_kv\"",
        "principal_id         = azurerm_kubernetes_cluster.aks.identity[0].principal_id",
        "scope                = azurerm_key_vault.kv.id",
        "rbac_authorization_enabled = true",
        "type = \"SystemAssigned\"",
    ] {
        assert!(main.contains(expected), "missing {expected}\n{main}");
    }
    assert!(!main.contains("identity or service_principal"), "{main}");

    let mut ed = Editor::new(
        "architecture-beta\n    service run(gcp:cloud-run)[Run]\n    service db(gcp:cloud-sql)[DB]\n    run:R --> L:db\n",
    );
    let link = "gcp/link/run→db#0";
    change(&mut ed, "gcp/provider", Some("project"), "demo-project");
    change(&mut ed, link, Some("@relation"), "iam");
    change(&mut ed, link, Some("role"), "roles/cloudsql.client");
    change(&mut ed, link, Some("account_id"), "run-client");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    for expected in [
        "resource \"google_service_account\" \"run_sa\"",
        "account_id = \"run-client\"",
        "service_account = google_service_account.run_sa.email",
        "member  = google_service_account.run_sa.member",
        "project = \"demo-project\"",
    ] {
        assert!(main.contains(expected), "missing {expected}\n{main}");
    }
    let edit = InspectorEdit::Tofu {
        target: link.into(),
        key: Some("account_id".into()),
        value: "Bad Id".into(),
    };
    assert!(ed.apply_inspector_edit(edit).is_err());
}

#[test]
fn google_grants_never_widen_past_the_target() {
    let mut ed = Editor::new(
        "architecture-beta\n    service run(gcp:cloud-run)[Run]\n    service files(gcp:cloud-storage)[Files]\n    service topic(gcp:pubsub)[Topic]\n    service vm(gcp:memorystore)[Vm]\n    run:R --> L:files\n    run:B --> T:topic\n    run:T --> B:vm\n",
    );
    let link = "gcp/link/run→files#0";
    change(&mut ed, link, Some("@relation"), "iam");
    change(&mut ed, link, Some("role"), "roles/storage.objectViewer");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(main.contains("google_storage_bucket_iam_member"), "{main}");
    assert!(
        main.contains("bucket = google_storage_bucket.files.name"),
        "{main}"
    );
    assert!(!main.contains("google_project_iam_member"), "{main}");
    // A topic takes a grant on itself.
    let topic = "gcp/link/run→topic#0";
    change(&mut ed, topic, Some("@relation"), "iam");
    change(&mut ed, topic, Some("role"), "roles/pubsub.publisher");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(
        main.contains("resource \"google_pubsub_topic_iam_member\""),
        "{main}"
    );
    assert!(
        main.contains("topic  = google_pubsub_topic.topic.name"),
        "{main}"
    );
    assert!(!main.contains("google_project_iam_member"), "{main}");
    // A target without a narrower grant is not offered IAM at all.
    let edit = InspectorEdit::Tofu {
        target: "gcp/link/run→vm#0".into(),
        key: Some("@relation".into()),
        value: "iam".into(),
    };
    assert!(ed.apply_inspector_edit(edit).is_err());
}

#[test]
fn google_grants_reach_a_function_a_service_and_an_instance_on_themselves() {
    let mut ed = Editor::new(
        "architecture-beta\n    service run(gcp:cloud-run)[Run]\n    service fn(gcp:cloud-functions)[Fn]\n    service vm(gcp:compute-engine)[Vm]\n    service other(gcp:compute-engine)[Other]\n    run:R --> L:fn\n    run:B --> T:vm\n    run:T --> B:other\n",
    );
    for (link, role) in [
        ("gcp/link/run→fn#0", "roles/cloudfunctions.invoker"),
        ("gcp/link/run→vm#0", "roles/compute.viewer"),
    ] {
        change(&mut ed, link, Some("@relation"), "iam");
        change(&mut ed, link, Some("role"), role);
    }
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(
        main.contains("resource \"google_cloudfunctions2_function_iam_member\""),
        "{main}"
    );
    assert!(
        main.contains("cloud_function = google_cloudfunctions2_function.fn.name"),
        "{main}"
    );
    assert!(
        main.contains("location") && main.contains("google_cloudfunctions2_function.fn.location"),
        "{main}"
    );
    assert!(
        main.contains("resource \"google_compute_instance_iam_member\""),
        "{main}"
    );
    assert!(
        main.contains("instance_name = google_compute_instance.vm.name"),
        "{main}"
    );
    assert!(main.contains("google_compute_instance.vm.zone"), "{main}");
    assert!(!main.contains("google_project_iam_member"), "{main}");
}

#[test]
fn targets_share_a_listener_and_group_and_leave_with_their_connections() {
    let mut ed = Editor::new(
        "architecture-beta\n    group net(aws:virtual-private-cloud-vpc)[Net]\n    service lb(aws:arch-elastic-load-balancing)[LB] in net\n    service a(aws:arch-amazon-ec2)[A] in net\n    service b(aws:arch-amazon-ec2)[B] in net\n    lb:R --> L:a\n    lb:B --> T:b\n",
    );
    let (a, b) = ("aws/link/lb→a#0", "aws/link/lb→b#0");
    for link in [a, b] {
        change(&mut ed, link, Some("@relation"), "target");
        change(&mut ed, link, Some("listener_protocol"), "HTTPS");
        change(&mut ed, link, Some("listener_port"), "443");
        change(&mut ed, link, Some("target_protocol"), "HTTP");
        change(&mut ed, link, Some("target_port"), "80");
    }
    let count = |main: &str, ty: &str| main.matches(&format!("resource \"{ty}\" ")).count();
    let generated = ed.engine().tofu_generate().unwrap();
    let main = &generated.files[3];
    assert_eq!(count(main, "aws_lb_listener"), 1, "{main}");
    assert_eq!(count(main, "aws_lb_target_group"), 1, "{main}");
    assert_eq!(count(main, "aws_lb_target_group_attachment"), 2, "{main}");
    assert_eq!(
        count(main, "aws_vpc_security_group_ingress_rule"),
        2,
        "{main}"
    );
    assert_eq!(
        count(main, "aws_vpc_security_group_egress_rule"),
        2,
        "{main}"
    );
    assert!(!main.contains("0.0.0.0/0"));
    assert!(generated
        .summary
        .iter()
        .any(|s| s.missing.iter().any(|m| m == "certificate_arn")));
    assert!(generated
        .summary
        .iter()
        .any(|s| s.missing.iter().any(|m| m == "client_cidr")));
    change(&mut ed, a, Some("listener_protocol"), "TCP");
    assert!(ed
        .engine()
        .tofu_generate()
        .unwrap()
        .summary
        .iter()
        .any(|s| !s.conflicting.is_empty()));

    change(&mut ed, a, Some("@relation"), "");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert_eq!(count(&main, "aws_lb_target_group_attachment"), 1, "{main}");
    change(&mut ed, b, Some("@relation"), "");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(!main.contains("aws_lb_listener") && !main.contains("aws_lb_target_group"));
}

const TWO_SUBNETS: &str = "architecture-beta
    group cloud(aws:aws-cloud)[Cloud]
    group net(aws:virtual-private-cloud-vpc)[Net] in cloud
    group a(aws:public-subnet)[A] in net
    group b(aws:private-subnet)[B] in net
    service lb(aws:arch-elastic-load-balancing)[LB] in a
    service db(aws:arch-amazon-rds)[DB] in b
";

fn data_of(ed: &Editor) -> Option<&alp_core::TofuData> {
    match ed.engine().tofu() {
        Some(alp_core::TofuSidecar::V1(d)) => Some(d),
        _ => None,
    }
}

fn form_of(ed: &Editor, key: &str) -> alp_sync::tofu_form::TofuForm {
    let r = ed.engine().tofu_resolution().unwrap();
    alp_sync::tofu_form::form(&r, data_of(ed), Some(key)).unwrap()
}

#[test]
fn a_second_subnet_is_picked_not_typed_and_one_is_reported() {
    let mut ed = Editor::new(TWO_SUBNETS);
    let lb = "aws/aws_lb/lb";
    let missing = |ed: &Editor| {
        ed.engine()
            .tofu_diagnostics()
            .iter()
            .filter(|d| d.code == "tofu.missing_argument")
            .map(|d| d.message.clone())
            .collect::<Vec<_>>()
    };
    change(&mut ed, "aws/provider", Some("region"), "us-east-1");
    // One subnet each: reported.
    let before = missing(&ed);
    assert!(
        before.iter().any(|m| m.contains("subnets (2 needed)")),
        "{before:?}"
    );
    assert!(
        before.iter().any(|m| m.contains("subnet_ids (2 needed)")),
        "{before:?}"
    );
    // The picker offers the other subnet, not the load balancer's own.
    let field = form_of(&ed, "lb")
        .fields
        .into_iter()
        .find(|f| f.name == "subnets")
        .unwrap();
    assert_eq!(field.picks, [("aws_subnet.b".to_owned(), false)]);

    change(&mut ed, lb, Some("@pick:subnets"), "aws_subnet.b");
    change(
        &mut ed,
        "aws/aws_db_instance/db",
        Some("@pick:aws_db_subnet_group/subnet_ids"),
        "aws_subnet.a",
    );
    assert!(
        missing(&ed).iter().all(|m| !m.contains("needed")),
        "{:?}",
        missing(&ed)
    );
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(
        main.contains("subnets = [aws_subnet.a.id, aws_subnet.b.id]"),
        "{main}"
    );
    assert!(
        main.contains("subnet_ids = [aws_subnet.b.id, aws_subnet.a.id]"),
        "{main}"
    );

    // Typing IDs keeps the picked subnet; picking again takes it out.
    change(&mut ed, lb, Some("subnets"), r#"["subnet-x"]"#);
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(
        main.contains(r#"[aws_subnet.a.id, "subnet-x", aws_subnet.b.id]"#),
        "{main}"
    );
    change(&mut ed, lb, Some("@pick:subnets"), "aws_subnet.b");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(main.contains(r#"[aws_subnet.a.id, "subnet-x"]"#), "{main}");

    // Only drawn resources can be picked.
    let r = ed.engine().tofu_resolution().unwrap();
    let data = data_of(&ed).cloned().unwrap();
    assert!(alp_sync::tofu_form::edit(
        &r,
        data,
        "aws/aws_lb/lb",
        Some("@pick:subnets"),
        "aws_subnet.nope"
    )
    .is_err());
}

#[test]
fn a_picked_subnet_that_leaves_the_diagram_is_dropped() {
    let mut ed = Editor::new(TWO_SUBNETS);
    change(
        &mut ed,
        "aws/aws_lb/lb",
        Some("@pick:subnets"),
        "aws_subnet.b",
    );
    let text = ed
        .save_text()
        .replace("    group b(aws:private-subnet)[B] in net\n", "")
        .replace(
            "service db(aws:arch-amazon-rds)[DB] in b",
            "service db(aws:arch-amazon-rds)[DB] in a",
        );
    let reopened = Editor::new(&text);
    let main = reopened.engine().tofu_generate().unwrap().files[3].clone();
    assert!(!main.contains("aws_subnet.b"), "{main}");
}

const BUCKET_EVENTS: &str = "architecture-beta
    service files(aws:arch-amazon-simple-storage-service)[Files]
    service one(aws:arch-aws-lambda)[One]
    service two(aws:arch-aws-lambda)[Two]
    files:R --> L:one
    files:B --> T:two
";

#[test]
fn bucket_events_share_one_notification_and_leave_with_their_connections() {
    let mut ed = Editor::new(BUCKET_EVENTS);
    change(&mut ed, "aws/provider", Some("region"), "us-east-1");
    let (first, second) = ("aws/link/files→one#0", "aws/link/files→two#0");
    let main = |ed: &Editor| ed.engine().tofu_generate().unwrap().files[3].clone();
    change(&mut ed, first, Some("@relation"), "event");
    change(&mut ed, first, Some("events"), r#"["s3:ObjectCreated:*"]"#);
    change(&mut ed, first, Some("filter_suffix"), ".log");
    let text = main(&ed);
    assert_eq!(
        text.matches("aws_s3_bucket_notification").count(),
        1,
        "{text}"
    );
    assert_eq!(text.matches("lambda_function {").count(), 1, "{text}");
    assert!(
        text.contains("source_arn    = aws_s3_bucket.files.arn"),
        "{text}"
    );
    assert!(
        text.contains("depends_on = [aws_lambda_permission.one_from_files]"),
        "{text}"
    );

    change(&mut ed, second, Some("@relation"), "event");
    // The second destination has no events yet: reported, not guessed.
    let reported = ed.engine().tofu_diagnostics();
    assert!(
        reported.iter().any(|d| d.code == "tofu.missing_argument"),
        "{reported:?}"
    );
    change(&mut ed, second, Some("events"), r#"["s3:ObjectRemoved:*"]"#);
    let text = main(&ed);
    assert_eq!(
        text.matches("aws_s3_bucket_notification").count(),
        1,
        "{text}"
    );
    assert_eq!(text.matches("lambda_function {").count(), 2, "{text}");
    assert_eq!(text.matches("aws_lambda_permission\"").count(), 2, "{text}");

    change(&mut ed, first, Some("@relation"), "");
    let text = main(&ed);
    assert_eq!(text.matches("lambda_function {").count(), 1, "{text}");
    change(&mut ed, second, Some("@relation"), "");
    let text = main(&ed);
    assert!(
        !text.contains("aws_s3_bucket_notification") && !text.contains("aws_lambda_permission"),
        "{text}"
    );
    // A bad event name is refused.
    let r = ed.engine().tofu_resolution().unwrap();
    let data = data_of(&ed).cloned().unwrap();
    assert!(alp_sync::tofu_form::edit(&r, data, first, Some("events"), r#"["nope"]"#).is_err());
}

#[test]
fn strict_offers_connectors_that_set_the_relation_of_a_new_connection() {
    use alp_canvas::CanvasAction;
    let mut ed = Editor::new(
        "architecture-beta\n    group cloud(aws:aws-cloud)[Cloud]\n    group net(aws:virtual-private-cloud-vpc)[Net] in cloud\n    service app(aws:arch-amazon-ec2)[App] in net\n    service db(aws:arch-amazon-rds)[DB] in net\n",
    );
    change(&mut ed, "aws/provider", Some("@strict"), "true");
    let id = |ed: &Editor, key: &str| {
        ed.engine()
            .elements()
            .iter()
            .find(|e| e.layout_key == key)
            .unwrap()
            .id
    };
    let (app, db) = (id(&ed, "app"), id(&ed, "db"));
    ed.dispatch(CanvasAction::SetDefaultEdgeFromPalette(
        "tofu-relation:network".into(),
    ))
    .unwrap();
    ed.dispatch(CanvasAction::Connect {
        from: app,
        to: db,
        at: kurbo::Point::ZERO,
    })
    .unwrap();
    let data = data_of(&ed).unwrap();
    let relations: Vec<_> = data.links.values().map(|l| l.relation.as_str()).collect();
    assert_eq!(relations, ["network"]);
    // The connection carries a relation, so Strict does not leave it out.
    let excluded = ed.engine().tofu_resolution().unwrap().excluded;
    assert!(
        excluded.iter().all(|(k, _)| !k.contains('→')),
        "{excluded:?}"
    );
}

#[test]
fn an_encryption_key_fills_the_target_argument_or_writes_the_bucket_resource() {
    let mut ed = Editor::new(
        "architecture-beta\n    service k(aws:arch-aws-key-management-service)[K]\n    service q(aws:arch-amazon-simple-queue-service)[Q]\n    service fn(aws:arch-aws-lambda)[Fn]\n    service files(aws:arch-amazon-simple-storage-service)[Files]\n    k:R --> L:q\n    k:B --> T:files\n    k:L --> R:fn\n",
    );
    change(&mut ed, "aws/provider", Some("region"), "us-east-1");
    for link in ["k→q#0", "k→files#0", "k→fn#0"] {
        change(
            &mut ed,
            &format!("aws/link/{link}"),
            Some("@relation"),
            "encryption",
        );
    }
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(
        main.contains("kms_master_key_id = aws_kms_key.k.id"),
        "{main}"
    );
    assert!(
        main.contains("kms_key_arn = aws_kms_key.k.arn")
            || main.contains("kms_key_arn      = aws_kms_key.k.arn"),
        "{main}"
    );
    assert!(
        main.contains(
            "resource \"aws_s3_bucket_server_side_encryption_configuration\" \"files_encryption\""
        ),
        "{main}"
    );
    assert!(
        main.contains("sse_algorithm     = \"aws:kms\"")
            && main.contains("kms_master_key_id = aws_kms_key.k.arn"),
        "{main}"
    );
    // A database also needs its storage flag.
    let mut db = Editor::new(
        "architecture-beta\n    service k(aws:arch-aws-key-management-service)[K]\n    service db(aws:arch-amazon-rds)[DB]\n    k:R --> L:db\n",
    );
    change(&mut db, "aws/provider", Some("region"), "us-east-1");
    change(&mut db, "aws/link/k→db#0", Some("@relation"), "encryption");
    let main = db.engine().tofu_generate().unwrap().files[3].clone();
    assert!(
        main.contains("kms_key_id")
            && main.contains("storage_encrypted")
            && main.contains("= true"),
        "{main}"
    );
    // Removing the connection removes both the argument and the bucket resource.
    change(&mut ed, "aws/link/k→files#0", Some("@relation"), "");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(!main.contains("server_side_encryption"), "{main}");
}

#[test]
fn google_network_connections_write_a_tagged_firewall_rule() {
    let mut ed = Editor::new(
        "architecture-beta\n    group net(gcp:virtual-private-cloud)[Net]\n    service web(gcp:compute-engine)[Web] in net\n    service app(gcp:compute-engine)[App] in net\n    web:R --> L:app\n",
    );
    let link = "gcp/link/web→app#0";
    change(&mut ed, link, Some("@relation"), "network");
    let main = |ed: &Editor| ed.engine().tofu_generate().unwrap().files[3].clone();
    let text = main(&ed);
    assert!(
        text.contains("# TODO: from_port, to_port") || text.contains("TODO: protocol"),
        "{text}"
    );
    change(&mut ed, link, Some("protocol"), "tcp");
    change(&mut ed, link, Some("from_port"), "5432");
    let text = main(&ed);
    assert!(
        text.contains("source_tags = [\"web\"]") && text.contains("target_tags = [\"app\"]"),
        "{text}"
    );
    assert!(
        text.contains("network") && text.contains("google_compute_network.net.name"),
        "{text}"
    );
    assert!(
        text.contains("ports    = [\"5432\"]") || text.contains("ports = [\"5432\"]"),
        "{text}"
    );
    assert_eq!(text.matches("\n  tags = [").count(), 2, "{text}");
    assert!(!text.contains("aws_security_group"), "{text}");
    change(&mut ed, link, Some("@relation"), "");
    assert!(!main(&ed).contains("google_compute_firewall"));
}

#[test]
fn a_load_balancer_forwards_to_functions_and_groups_and_checks_health() {
    let mut ed = Editor::new(
        "architecture-beta\n    group cloud(aws:aws-cloud)[Cloud]\n    group net(aws:virtual-private-cloud-vpc)[Net] in cloud\n    group a(aws:public-subnet)[A] in net\n    service lb(aws:arch-elastic-load-balancing)[LB] in a\n    service fn(aws:arch-aws-lambda)[Fn]\n    service web(aws:arch-amazon-ec2-auto-scaling)[Web] in a\n    lb:R --> L:fn\n    lb:B --> T:web\n",
    );
    change(&mut ed, "aws/provider", Some("region"), "us-east-1");
    let (to_fn, to_web) = ("aws/link/lb→fn#0", "aws/link/lb→web#0");
    for (link, port) in [(to_fn, "80"), (to_web, "81")] {
        change(&mut ed, link, Some("@relation"), "target");
        change(&mut ed, link, Some("listener_protocol"), "HTTP");
        change(&mut ed, link, Some("listener_port"), port);
    }
    change(&mut ed, to_web, Some("target_protocol"), "HTTP");
    change(&mut ed, to_web, Some("target_port"), "8080");
    change(&mut ed, to_web, Some("health_path"), "/health");
    change(&mut ed, to_web, Some("health_matcher"), "200-299");
    let main = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert_eq!(
        main.matches("resource \"aws_lb_listener\"").count(),
        2,
        "{main}"
    );
    assert!(main.contains("target_type = \"lambda\""), "{main}");
    assert!(
        main.contains("principal     = \"elasticloadbalancing.amazonaws.com\""),
        "{main}"
    );
    assert!(
        main.contains("depends_on = [aws_lambda_permission."),
        "{main}"
    );
    assert!(
        main.contains("target_id        = aws_lambda_function.fn.arn"),
        "{main}"
    );
    assert!(
        main.contains("resource \"aws_autoscaling_attachment\""),
        "{main}"
    );
    assert!(
        main.contains("autoscaling_group_name = aws_autoscaling_group.web.name"),
        "{main}"
    );
    assert!(
        main.contains("health_check {")
            && main.contains("path    = \"/health\"")
            && main.contains("matcher = \"200-299\""),
        "{main}"
    );
    // Neither a function nor a group gets a security group of its own.
    assert_eq!(
        main.matches("resource \"aws_security_group\"").count(),
        1,
        "{main}"
    );
    assert!(
        ed.engine()
            .tofu_diagnostics()
            .iter()
            .all(|d| d.code != "tofu.conflict"),
        "{:?}",
        ed.engine().tofu_diagnostics()
    );
    // A bad health path is refused.
    let r = ed.engine().tofu_resolution().unwrap();
    let data = data_of(&ed).cloned().unwrap();
    assert!(alp_sync::tofu_form::edit(&r, data, to_web, Some("health_path"), "health").is_err());

    let original = ed.engine().tofu_generate().unwrap().files;
    let mut imported = alp_sync::DocumentEngine::from_registry(
        "architecture-beta\n",
        alp_sync::EngineSettings::default(),
    );
    imported.set_preset(Some("aws"));
    let reviewed = alp_sync::tofu_import::review(&imported, &original.join("\n")).unwrap();
    alp_sync::tofu_import::apply(&mut imported, &reviewed, &alp_render::text::ApproxMeasurer)
        .unwrap();
    let roundtrip = imported.tofu_generate().unwrap().files.join("\n");
    assert_eq!(
        roundtrip.matches("resource \"aws_lb_listener\"").count(),
        2,
        "{roundtrip}"
    );
    assert!(roundtrip.contains("port              = 80"), "{roundtrip}");
    assert!(roundtrip.contains("port              = 81"), "{roundtrip}");
}

#[test]
fn multiple_ec2_target_listeners_are_drawn_back() {
    let mut ed = Editor::new("architecture-beta\n    group net(aws:virtual-private-cloud-vpc)[Net]\n    service lb(aws:arch-elastic-load-balancing)[LB] in net\n    service a(aws:arch-amazon-ec2)[A] in net\n    service b(aws:arch-amazon-ec2)[B] in net\n    lb:R --> L:a\n    lb:B --> T:b\n");
    for (target, port) in [("a", "80"), ("b", "81")] {
        let link = format!("aws/link/lb→{target}#0");
        for (key, value) in [
            ("@relation", "target"),
            ("listener_port", port),
            ("listener_protocol", "HTTP"),
            ("target_port", "8080"),
            ("target_protocol", "HTTP"),
        ] {
            change(&mut ed, &link, Some(key), value);
        }
    }
    let files = ed.engine().tofu_generate().unwrap().files;
    let mut imported = alp_sync::DocumentEngine::from_registry(
        "architecture-beta\n",
        alp_sync::EngineSettings::default(),
    );
    imported.set_preset(Some("aws"));
    let reviewed = alp_sync::tofu_import::review(&imported, &files.join("\n")).unwrap();
    alp_sync::tofu_import::apply(&mut imported, &reviewed, &alp_render::text::ApproxMeasurer)
        .unwrap();
    let Some(alp_core::TofuSidecar::V1(data)) = imported.tofu() else {
        panic!("no data")
    };
    assert_eq!(
        data.links
            .values()
            .filter(|l| l.relation == "target")
            .count(),
        2,
        "{:?}",
        reviewed.imported.kept
    );
    let ports: std::collections::BTreeSet<_> = data
        .links
        .values()
        .filter(|l| l.relation == "target")
        .filter_map(|l| match l.args.get("listener_port") {
            Some(alp_core::TofuValue::Number { value }) => Some(value.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ports, ["80", "81"].into_iter().collect());
}

#[test]
fn a_secret_takes_its_value_from_a_shared_or_new_variable() {
    let mut ed = Editor::new(
        "architecture-beta\n    service db(gcp:cloud-sql)[DB]\n    service one(gcp:secret-manager)[One]\n    service two(gcp:secret-manager)[Two]\n",
    );
    change(&mut ed, "gcp/provider", Some("project"), "example-project");
    change(
        &mut ed,
        "gcp/google_sql_database_instance/db",
        Some("@secret:root_password"),
        "set",
    );
    let (one, two) = (
        "gcp/google_secret_manager_secret/one",
        "gcp/google_secret_manager_secret/two",
    );
    let picks = |ed: &Editor, key: &str| {
        form_of(ed, key)
            .fields
            .into_iter()
            .find(|f| f.name == "@secretvalue")
            .unwrap()
            .picks
    };
    assert_eq!(
        picks(&ed, "one"),
        [
            ("db_root_password".to_owned(), false),
            ("new variable".to_owned(), false)
        ]
    );
    change(&mut ed, one, Some("@pick:@secretvalue"), "db_root_password");
    change(&mut ed, two, Some("@pick:@secretvalue"), "new variable");
    let generated = ed.engine().tofu_generate().unwrap();
    let main = &generated.files[3];
    assert_eq!(
        main.matches("secret_data_wo         = var.db_root_password")
            .count(),
        1,
        "{main}"
    );
    assert!(main.contains("var.two_value"), "{main}");
    assert!(
        generated.files[2].contains("variable \"two_value\""),
        "{}",
        generated.files[2]
    );
    // Taking the value away removes the version and a variable nothing else uses.
    change(&mut ed, two, Some("@pick:@secretvalue"), "two_value");
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(!generated.files[3].contains("var.two_value"));
    assert!(!generated.files[2].contains("two_value"));
    // The shared variable stays while the database uses it.
    change(&mut ed, one, Some("@pick:@secretvalue"), "db_root_password");
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(generated.files[2].contains("db_root_password"));
    assert!(!generated.files[3].contains("secret_version"));
    // A variable that is not ephemeral and sensitive is refused.
    let r = ed.engine().tofu_resolution().unwrap();
    let data = data_of(&ed).cloned().unwrap();
    assert!(alp_sync::tofu_form::edit(&r, data, one, Some("@pick:@secretvalue"), "nope").is_err());
}

#[test]
fn bucket_events_reach_a_queue_and_a_topic_through_one_policy_each() {
    let mut ed = Editor::new(
        "architecture-beta
    service files(aws:arch-amazon-simple-storage-service)[Files]
    service jobs(aws:arch-amazon-simple-queue-service)[Jobs]
    service news(aws:arch-amazon-simple-notification-service)[News]
    files:R --> L:jobs
    files:B --> T:news
",
    );
    change(&mut ed, "aws/provider", Some("region"), "us-east-1");
    let (queue, topic) = ("aws/link/files→jobs#0", "aws/link/files→news#0");
    for key in [queue, topic] {
        change(&mut ed, key, Some("@relation"), "event");
        change(&mut ed, key, Some("events"), r#"["s3:ObjectCreated:*"]"#);
    }
    let text = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert_eq!(
        text.matches("aws_s3_bucket_notification\"").count(),
        1,
        "{text}"
    );
    assert!(text.contains("queue {"), "{text}");
    assert!(
        text.contains("queue_arn = aws_sqs_queue.jobs.arn"),
        "{text}"
    );
    assert!(text.contains("topic {"), "{text}");
    assert!(
        text.contains("topic_arn = aws_sns_topic.news.arn"),
        "{text}"
    );
    assert!(
        text.contains("resource \"aws_sqs_queue_policy\" \"jobs_from_s3\""),
        "{text}"
    );
    assert!(
        text.contains("queue_url = aws_sqs_queue.jobs.url"),
        "{text}"
    );
    assert!(
        text.contains("resource \"aws_sns_topic_policy\" \"news_from_s3\""),
        "{text}"
    );
    assert!(
        text.contains("\"aws:SourceArn\" = aws_s3_bucket.files.arn"),
        "{text}"
    );
    assert!(
        text.contains("sqs:SendMessage") && text.contains("sns:Publish"),
        "{text}"
    );
    assert!(!text.contains("aws_lambda_permission"), "{text}");
    assert!(
        text.contains(
            "depends_on = [aws_sns_topic_policy.news_from_s3, aws_sqs_queue_policy.jobs_from_s3]"
        ),
        "{text}"
    );
    change(&mut ed, queue, Some("@relation"), "");
    change(&mut ed, topic, Some("@relation"), "");
    let text = ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(
        !text.contains("_policy\"") && !text.contains("aws_s3_bucket_notification"),
        "{text}"
    );
}

#[test]
fn a_load_balancers_callers_come_from_a_variable_with_no_default() {
    let mut ed = Editor::new(
        "architecture-beta\n    group net(aws:virtual-private-cloud-vpc)[Net]\n    service lb(aws:arch-elastic-load-balancing)[LB] in net\n    service a(aws:arch-amazon-ec2)[A] in net\n    lb:R --> L:a\n",
    );
    let link = "aws/link/lb→a#0";
    change(&mut ed, link, Some("@relation"), "target");
    change(&mut ed, link, Some("listener_protocol"), "HTTP");
    change(&mut ed, link, Some("listener_port"), "80");
    change(&mut ed, link, Some("target_protocol"), "HTTP");
    change(&mut ed, link, Some("target_port"), "80");
    let ingress = |ed: &Editor| {
        ed.engine().tofu_generate().unwrap().files[3]
            .matches("cidr_ipv4")
            .count()
    };
    assert_eq!(ingress(&ed), 0);
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(generated.files[3].contains("TODO: client_cidr"));
    assert!(generated
        .summary
        .iter()
        .any(|s| s.missing.iter().any(|m| m == "client_cidr")));
    let lb = "aws/aws_lb/lb";
    assert!(form_of(&ed, "lb")
        .fields
        .iter()
        .any(|f| f.name == "@clientcidr"));
    change(&mut ed, lb, Some("@pick:@clientcidr"), "new variable");
    let generated = ed.engine().tofu_generate().unwrap();
    let main = &generated.files[3];
    assert_eq!(ingress(&ed), 1, "{main}");
    assert!(main.contains("cidr_ipv4"), "{main}");
    assert!(main.contains("var.lb_client_cidr"), "{main}");
    assert!(!main.contains("0.0.0.0/0") && !main.contains("TODO: client_cidr"));
    let variables = &generated.files[2];
    assert!(
        variables.contains("variable \"lb_client_cidr\""),
        "{variables}"
    );
    assert!(!variables.contains("default"), "{variables}");
    // The saved file reads back to the same files.
    let again = alp_sync::DocumentEngine::from_registry(
        &ed.engine().save_text(),
        alp_sync::EngineSettings::default(),
    );
    assert_eq!(
        again.tofu_generate().unwrap().files,
        ed.engine().tofu_generate().unwrap().files
    );
    // Redrawing from the written text keeps the callers' variable with the balancer.
    {
        let text = ed.engine().tofu_generate().unwrap().files.join("\n");
        let mut fresh = alp_sync::DocumentEngine::from_registry(
            "architecture-beta\n",
            alp_sync::EngineSettings::default(),
        );
        fresh.set_preset(Some("aws"));
        let reviewed = alp_sync::tofu_import::review(&fresh, &text).unwrap();
        alp_sync::tofu_import::apply(&mut fresh, &reviewed, &alp_render::text::ApproxMeasurer)
            .unwrap();
        let main = fresh.tofu_generate().unwrap().files[3].clone();
        assert_eq!(main.matches("cidr_ipv4").count(), 1, "{main}");
        assert!(main.contains("var.lb_client_cidr"), "{main}");
    }
    // Taking it away restores the warning and removes the variable.
    change(&mut ed, lb, Some("@pick:@clientcidr"), "lb_client_cidr");
    let generated = ed.engine().tofu_generate().unwrap();
    assert!(generated.files[3].contains("TODO: client_cidr"));
    assert!(!generated.files[2].contains("lb_client_cidr"));
    // A secret-style variable is refused.
    let r = ed.engine().tofu_resolution().unwrap();
    let data = data_of(&ed).cloned().unwrap();
    assert!(alp_sync::tofu_form::edit(&r, data, lb, Some("@pick:@clientcidr"), "nope").is_err());
}

#[test]
fn a_key_ring_encrypts_google_targets_and_a_key_vault_azure_ones() {
    let mut g = Editor::new(
        "architecture-beta\n    service ring(gcp:key-management-service)[Ring]\n    service db(gcp:cloud-sql)[Db]\n    service files(gcp:cloud-storage)[Files]\n    service news(gcp:pubsub)[News]\n    service data(gcp:bigquery)[Data]\n    service fn(gcp:cloud-functions)[Fn]\n    service cache(gcp:memorystore)[Cache]\n    service docs(gcp:firestore)[Docs]\n    service gke(gcp:google-kubernetes-engine)[Gke]\n    ring:R --> L:db\n    ring:B --> T:files\n    ring:L --> R:news\n    ring:T --> B:data\n    ring:R --> L:fn\n    ring:B --> T:cache\n    ring:L --> R:docs\n    ring:T --> B:gke\n",
    );
    change(&mut g, "gcp/provider", Some("project"), "demo-project");
    for link in [
        "ring→db#0",
        "ring→files#0",
        "ring→news#0",
        "ring→data#0",
        "ring→fn#0",
        "ring→cache#0",
        "ring→docs#0",
        "ring→gke#0",
    ] {
        change(
            &mut g,
            &format!("gcp/link/{link}"),
            Some("@relation"),
            "encryption",
        );
    }
    let main = g.engine().tofu_generate().unwrap().files[3].clone();
    for want in [
        "resource \"google_kms_crypto_key\" \"ring_key\"",
        "key_ring = google_kms_key_ring.ring.id",
        "encryption_key_name = google_kms_crypto_key.ring_key.id",
        "kms_key_name = google_kms_crypto_key.ring_key.id",
        "default_kms_key_name = google_kms_crypto_key.ring_key.id",
        "customer_managed_key = google_kms_crypto_key.ring_key.id",
        "cmek_config {",
        "database_encryption {",
        "state    = \"ENCRYPTED\"",
        "key_name = google_kms_crypto_key.ring_key.id",
        "roles/cloudkms.cryptoKeyEncrypterDecrypter",
    ] {
        assert!(main.contains(want), "{want}\n{main}");
    }
    assert_eq!(
        main.matches("resource \"google_kms_crypto_key\"").count(),
        1
    );

    let mut a = Editor::new(
        "architecture-beta\n    group rg(azure:10007-icon-service-resource-groups)[RG]\n    service vault(azure:10245-icon-service-key-vaults)[Vault] in rg\n    service set(azure:00398-icon-service-disk-encryption-sets)[Set] in rg\n    service store(azure:10086-icon-service-storage-accounts)[Store] in rg\n    vault:R --> L:set\n    vault:B --> T:store\n",
    );
    for link in ["vault→set#0", "vault→store#0"] {
        change(
            &mut a,
            &format!("azure/link/{link}"),
            Some("@relation"),
            "encryption",
        );
    }
    let main = a.engine().tofu_generate().unwrap().files[3].clone();
    for want in [
        "resource \"azurerm_key_vault_key\" \"vault_key\"",
        "key_vault_id = azurerm_key_vault.vault.id",
        "key_vault_key_id = azurerm_key_vault_key.vault_key.id",
        "resource \"azurerm_storage_account_customer_managed_key\" \"store_key\"",
        "storage_account_id = azurerm_storage_account.store.id",
        "identity {",
        "rbac_authorization_enabled = true",
        "role_definition_name = \"Key Vault Crypto Service Encryption User\"",
        "scope                = azurerm_key_vault.vault.id",
    ] {
        assert!(main.contains(want), "{want}\n{main}");
    }
    // One role assignment for each of the two targets, and no comment that still asks for one.
    assert_eq!(
        main.matches("resource \"azurerm_role_assignment\"").count(),
        2,
        "{main}"
    );
    assert!(
        main.contains(
            "principal_id         = azurerm_disk_encryption_set.set.identity[0].principal_id"
        ),
        "{main}"
    );
    assert!(
        main.contains(
            "principal_id         = azurerm_storage_account.store.identity[0].principal_id"
        ),
        "{main}"
    );
    assert!(
        !main.contains("a role assignment or an access policy"),
        "{main}"
    );
    assert!(
        !main.contains("TODO: identity"),
        "the disk encryption set gets its identity from the grant\n{main}"
    );
}

#[test]
fn azure_network_connections_write_interfaces_groups_and_an_inbound_rule() {
    let mut ed = Editor::new(
        "architecture-beta\n    group rg(azure:10007-icon-service-resource-groups)[RG]\n    group vn(azure:10061-icon-service-virtual-networks)[VN] in rg\n    group sn(azure:02742-icon-service-subnet)[Sn] in vn\n    service web(azure:10021-icon-service-virtual-machine)[Web] in sn\n    service app(azure:10021-icon-service-virtual-machine)[App] in sn\n    web:R --> L:app\n",
    );
    for vm in ["web", "app"] {
        change(
            &mut ed,
            &format!("azure/choose/{vm}"),
            Some("@type"),
            "azurerm_linux_virtual_machine",
        );
    }
    let link = "azure/link/web→app#0";
    change(&mut ed, link, Some("@relation"), "network");
    let main = |ed: &Editor| ed.engine().tofu_generate().unwrap().files[3].clone();
    let text = main(&ed);
    assert!(text.contains("# TODO: from_port, to_port"), "{text}");
    change(&mut ed, link, Some("protocol"), "tcp");
    change(&mut ed, link, Some("from_port"), "5432");
    let text = main(&ed);
    for expected in [
        "resource \"azurerm_network_interface\" \"app_nic\"",
        "subnet_id                     = azurerm_subnet.sn.id",
        "network_interface_ids = [azurerm_network_interface.app_nic.id]",
        "resource \"azurerm_application_security_group\" \"web_asg\"",
        "resource \"azurerm_network_security_group\" \"app_nsg\"",
        "resource \"azurerm_network_interface_security_group_association\" \"app_nsg\"",
        "direction                                  = \"Inbound\"",
        "protocol                                   = \"Tcp\"",
        "destination_port_range                     = \"5432\"",
        "source_application_security_group_ids      = [azurerm_application_security_group.web_asg.id]",
        "destination_application_security_group_ids = [azurerm_application_security_group.app_asg.id]",
    ] {
        assert!(text.contains(expected), "missing {expected}\n{text}");
    }
    // Never a range of addresses, and never the whole subnet.
    assert!(
        !text.contains("source_address_prefix")
            && !text.contains("destination_address_prefix")
            && !text.contains("0.0.0.0"),
        "{text}"
    );
    assert_eq!(text.matches("azurerm_network_security_rule\"").count(), 1);
    // The sender gets no network security group: the rule is inbound only.
    assert!(!text.contains("web_nsg"), "{text}");
    change(&mut ed, link, Some("@relation"), "");
    let text = main(&ed);
    assert!(
        !text.contains("azurerm_network_security_rule")
            && !text.contains("azurerm_network_interface\""),
        "{text}"
    );
    // A machine type that takes no interface is not offered the relation.
    let mut ed = Editor::new(
        "architecture-beta\n    service aks(azure:10023-icon-service-kubernetes-services)[AKS]\n    service vm(azure:10021-icon-service-virtual-machine)[Vm]\n    aks:R --> L:vm\n",
    );
    change(
        &mut ed,
        "azure/choose/vm",
        Some("@type"),
        "azurerm_linux_virtual_machine",
    );
    let edit = InspectorEdit::Tofu {
        target: "azure/link/aks→vm#0".into(),
        key: Some("@relation".into()),
        value: "network".into(),
    };
    assert!(ed.apply_inspector_edit(edit).is_err());
}

/// The Azure inbound rule the app writes is read back as the connection that wrote it, and a
/// rule of another shape stays text.
#[test]
fn an_azure_network_rule_reads_back_as_the_connection() {
    let mut ed = Editor::new(
        "architecture-beta\n    group rg(azure:10007-icon-service-resource-groups)[RG]\n    group vn(azure:10061-icon-service-virtual-networks)[VN] in rg\n    group sn(azure:02742-icon-service-subnet)[Sn] in vn\n    service web(azure:10021-icon-service-virtual-machine)[Web] in sn\n    service app(azure:10021-icon-service-virtual-machine)[App] in sn\n    web:R --> L:app\n",
    );
    for vm in ["web", "app"] {
        change(
            &mut ed,
            &format!("azure/choose/{vm}"),
            Some("@type"),
            "azurerm_linux_virtual_machine",
        );
    }
    let link = "azure/link/web→app#0";
    change(&mut ed, link, Some("@relation"), "network");
    change(&mut ed, link, Some("protocol"), "tcp");
    change(&mut ed, link, Some("from_port"), "5432");
    let written = ed.engine().tofu_generate().unwrap().files;
    let redraw = |text: &str| {
        let mut fresh = alp_sync::DocumentEngine::from_registry(
            "architecture-beta\n",
            alp_sync::EngineSettings::default(),
        );
        fresh.set_preset(Some("azure"));
        let reviewed = alp_sync::tofu_import::review(&fresh, text).unwrap();
        alp_sync::tofu_import::apply(&mut fresh, &reviewed, &alp_render::text::ApproxMeasurer)
            .unwrap();
        fresh
    };
    let fresh = redraw(&written.join("\n"));
    // Same bytes, one connection, and the rule is written once.
    let blocks = |files: &[String]| {
        let mut all: Vec<String> = files
            .iter()
            .flat_map(|f| f.split("\n\n").map(str::to_owned))
            .collect();
        all.sort();
        all
    };
    assert_eq!(
        blocks(&fresh.tofu_generate().unwrap().files),
        blocks(&written)
    );
    let Some(alp_core::TofuSidecar::V1(data)) = fresh.tofu() else {
        panic!("no data")
    };
    let networks = data
        .links
        .values()
        .filter(|l| l.relation == "network")
        .count();
    assert_eq!(networks, 1, "{:?}", data.links);
    let main = &fresh.tofu_generate().unwrap().files[3];
    assert_eq!(main.matches("azurerm_network_security_rule\"").count(), 1);
    // Another source group makes it text, with nothing written twice.
    let other = written.join("\n").replace(
        "[azurerm_application_security_group.web_asg.id]\n  source_port_range",
        "[azurerm_application_security_group.web_asg.id, azurerm_application_security_group.app_asg.id]\n  source_port_range",
    );
    if other != written.join("\n") {
        let fresh = redraw(&other);
        let main = &fresh.tofu_generate().unwrap().files[3];
        assert_eq!(main.matches("azurerm_network_security_rule\"").count(), 1);
    }
}

/// A load balancer takes private addresses as IP targets through its own form: a listener, a
/// target group of type `ip` and one attachment per address; nothing public is registered.
#[test]
fn a_load_balancer_registers_private_ip_targets_without_a_node() {
    let mut ed = Editor::new(
        "architecture-beta\n    group net(aws:virtual-private-cloud-vpc)[Net]\n    service lb(aws:arch-elastic-load-balancing)[LB] in net\n",
    );
    let lb = "aws/aws_lb/lb";
    let main = |ed: &Editor| ed.engine().tofu_generate().unwrap().files[3].clone();
    assert!(!main(&ed).contains("target_type"), "{}", main(&ed));
    assert!(form_of(&ed, "lb")
        .fields
        .iter()
        .any(|f| f.name == "@ip_targets" && f.editable));
    // Public, malformed and out-of-range values are refused and change nothing.
    for (key, bad) in [
        ("@ip_targets", "8.8.8.8"),
        ("@ip_targets", "10.0.1.300"),
        ("@ip_listener_port", "0"),
        ("@ip_listener_port", "http"),
        ("@ip_listener_protocol", "ftp"),
        ("@ip_certificate", "not an arn"),
        ("@ip_availability_zone", "us-east-1a"),
    ] {
        let refused = ed.apply_inspector_edit(InspectorEdit::Tofu {
            target: lb.into(),
            key: Some(key.into()),
            value: bad.into(),
        });
        assert!(refused.is_err(), "{key} {bad}");
    }
    assert!(!main(&ed).contains("target_type"));
    change(&mut ed, lb, Some("@ip_targets"), "10.0.1.10, 10.0.1.11");
    let text = main(&ed);
    // Until the ports and protocols are given, the missing ones are said, never guessed.
    for todo in [
        "TODO: ip_listener_port",
        "TODO: ip_listener_protocol",
        "TODO: ip_target_port",
        "TODO: ip_target_protocol",
    ] {
        assert!(text.contains(todo), "{todo}\n{text}");
    }
    change(&mut ed, lb, Some("@ip_listener_port"), "80");
    change(&mut ed, lb, Some("@ip_listener_protocol"), "HTTP");
    change(&mut ed, lb, Some("@ip_target_port"), "8080");
    change(&mut ed, lb, Some("@ip_target_protocol"), "HTTP");
    change(&mut ed, lb, Some("@pick:@clientcidr"), "new variable");
    let text = main(&ed);
    assert!(!text.contains("TODO: ip_"), "{text}");
    for expected in [
        "target_type = \"ip\"",
        "target_id        = \"10.0.1.10\"",
        "target_id        = \"10.0.1.11\"",
        "port              = 80",
        "protocol          = \"HTTP\"",
        "resource \"aws_security_group\" \"lb_sg\"",
        "var.lb_client_cidr",
    ] {
        assert!(text.contains(expected), "missing {expected}\n{text}");
    }
    assert_eq!(text.matches("aws_lb_target_group_attachment\"").count(), 2);
    assert_eq!(text.matches("resource \"aws_lb_listener\"").count(), 1);
    assert_eq!(text.matches("cidr_ipv4").count(), 1, "{text}");
    assert!(!text.contains("0.0.0.0/0"), "{text}");
    assert!(!text.contains("availability_zone"), "{text}");
    change(&mut ed, lb, Some("@ip_availability_zone"), "all");
    assert_eq!(main(&ed).matches("availability_zone = \"all\"").count(), 2);
    // Redrawing the written text keeps the addresses with the balancer: same blocks, no node.
    let files = ed.engine().tofu_generate().unwrap().files;
    let mut fresh = alp_sync::DocumentEngine::from_registry(
        "architecture-beta\n",
        alp_sync::EngineSettings::default(),
    );
    fresh.set_preset(Some("aws"));
    let reviewed = alp_sync::tofu_import::review(&fresh, &files.join("\n")).unwrap();
    alp_sync::tofu_import::apply(&mut fresh, &reviewed, &alp_render::text::ApproxMeasurer).unwrap();
    let blocks = |files: &[String]| {
        let mut all: Vec<String> = files
            .iter()
            .flat_map(|f| f.split("\n\n").map(str::to_owned))
            .collect();
        all.sort();
        all
    };
    assert_eq!(
        blocks(&fresh.tofu_generate().unwrap().files),
        blocks(&files)
    );
    // A mixed per-target choice cannot fit the shared field and must remain in the output.
    let mixed = files.join("\n").replacen(
        "availability_zone = \"all\"",
        "availability_zone = \"us-east-1a\"",
        1,
    );
    let mut mixed_engine = alp_sync::DocumentEngine::from_registry(
        "architecture-beta\n",
        alp_sync::EngineSettings::default(),
    );
    mixed_engine.set_preset(Some("aws"));
    let reviewed = alp_sync::tofu_import::review(&mixed_engine, &mixed).unwrap();
    alp_sync::tofu_import::apply(
        &mut mixed_engine,
        &reviewed,
        &alp_render::text::ApproxMeasurer,
    )
    .unwrap();
    let mixed_output = mixed_engine.tofu_generate().unwrap().files.join("\n");
    assert!(
        mixed_output.contains("availability_zone = \"us-east-1a\""),
        "{mixed_output}"
    );
    assert!(
        mixed_output.contains("availability_zone = \"all\""),
        "{mixed_output}"
    );
    let Some(alp_core::TofuSidecar::V1(data)) = fresh.tofu() else {
        panic!("no data")
    };
    let held = data
        .resources
        .values()
        .find(|r| r.resource_type == "aws_lb")
        .map(|r| r.companions.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    assert!(
        held.iter().any(|c| c == "aws_lb_target_group_attachment"),
        "{held:?}"
    );
    // Taking the addresses away removes everything they wrote.
    change(&mut ed, lb, Some("@ip_targets"), "");
    let text = main(&ed);
    assert!(
        !text.contains("target_type") && !text.contains("aws_lb_listener"),
        "{text}"
    );
}

/// Imports the text and returns the redrawn diagram's source (a probe for what survives).
fn redrawn(files: &[String]) -> String {
    let mut imported = alp_sync::DocumentEngine::from_registry(
        "architecture-beta\n",
        alp_sync::EngineSettings::default(),
    );
    imported.set_preset(Some("aws"));
    let reviewed = alp_sync::tofu_import::review(&imported, &files.join("\n")).unwrap();
    alp_sync::tofu_import::apply(&mut imported, &reviewed, &alp_render::text::ApproxMeasurer)
        .unwrap();
    imported.save_text()
}

/// The diagram of a load balancer that forwards to a function and to a scaling group.
fn forwarding_files() -> Vec<String> {
    let mut ed = Editor::new(
        "architecture-beta\n    group cloud(aws:aws-cloud)[Cloud]\n    group net(aws:virtual-private-cloud-vpc)[Net] in cloud\n    group a(aws:public-subnet)[A] in net\n    service lb(aws:arch-elastic-load-balancing)[LB] in a\n    service fn(aws:arch-aws-lambda)[Fn]\n    service web(aws:arch-amazon-ec2-auto-scaling)[Web] in a\n    lb:R --> L:fn\n    lb:B --> T:web\n",
    );
    change(&mut ed, "aws/provider", Some("region"), "us-east-1");
    for (link, port) in [("aws/link/lb→fn#0", "80"), ("aws/link/lb→web#0", "81")] {
        change(&mut ed, link, Some("@relation"), "target");
        change(&mut ed, link, Some("listener_protocol"), "HTTP");
        change(&mut ed, link, Some("listener_port"), port);
    }
    ed.engine().tofu_generate().unwrap().files.to_vec()
}

#[test]
fn redraw_draws_a_function_and_a_scaling_group_behind_a_load_balancer() {
    let files = forwarding_files();
    let source = redrawn(&files);
    let edges = source.lines().filter(|l| l.contains(" -- ")).count();
    assert_eq!(edges, 2, "{source}");
    // The same text comes back, so nothing was lost or invented.
    let mut again =
        alp_sync::DocumentEngine::from_registry(&source, alp_sync::EngineSettings::default());
    again.set_preset(Some("aws"));
    let main = |f: &[String]| f[3].clone();
    let original = main(&files);
    let back = main(&again.tofu_generate().unwrap().files);
    for needle in [
        "target_type = \"lambda\"",
        "target_id        = aws_lambda_function.fn.arn",
        "resource \"aws_autoscaling_attachment\"",
        "autoscaling_group_name = aws_autoscaling_group.web.name",
    ] {
        assert!(original.contains(needle), "{original}");
        assert!(back.contains(needle), "{back}");
    }
}

#[test]
fn a_changed_scaling_attachment_stays_text_and_draws_no_link() {
    let mut files = forwarding_files();
    // Not something the generator writes, so it must be kept as written, not drawn as a link.
    files[3] = files[3].replace(
        "autoscaling_group_name = aws_autoscaling_group.web.name",
        "autoscaling_group_name = aws_autoscaling_group.web.name\n  # kept by hand\n  lb_target_group_arn_extra = \"x\"",
    );
    let source = redrawn(&files);
    let edges = source.lines().filter(|l| l.contains(" -- ")).count();
    assert_eq!(edges, 1, "{source}");
}
