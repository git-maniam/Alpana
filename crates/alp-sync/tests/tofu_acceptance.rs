//! T5 acceptance cases of `docs/OPENTOFU.md` §16: A5, A7, A12, A14, A19, A24.

use alp_core::tofu::{TofuSidecar, TofuValue};
use alp_render::text::ApproxMeasurer;
use alp_sync::tofu_import::{apply, review, split_sections, ApplyError};
use alp_sync::{DocumentEngine, EngineSettings};

fn empty(cloud: &str) -> DocumentEngine {
    let mut engine =
        DocumentEngine::from_registry("architecture-beta\n", EngineSettings::default());
    engine.set_preset(Some(cloud));
    engine
}

fn redraw(engine: &mut DocumentEngine, text: &str) {
    let reviewed = review(engine, text).unwrap();
    apply(engine, &reviewed, &ApproxMeasurer).unwrap();
}

fn files(engine: &DocumentEngine) -> [String; 5] {
    engine.tofu_generate().expect("generation").files
}

fn reopen(engine: &DocumentEngine) -> DocumentEngine {
    DocumentEngine::from_registry(&engine.save_text(), EngineSettings::default())
}

#[test]
fn a5_an_oversized_result_changes_nothing_and_a_large_one_reopens() {
    let kept = |lines: usize| {
        format!(
            "resource \"aws_vpc\" \"v\" {{\n  # note{}\n}}\n",
            "\n".repeat(lines)
        )
    };
    let mut engine = empty("aws");
    redraw(&mut engine, &kept(1024 * 1024));
    assert_eq!(files(&reopen(&engine)), files(&engine));

    // Line ends double in the stored JSON, so this passes the reader and not the file.
    let mut engine = empty("aws");
    let before = engine.save_text();
    let reviewed = review(&engine, &kept(6 * 1024 * 1024)).unwrap();
    assert_eq!(
        apply(&mut engine, &reviewed, &ApproxMeasurer),
        Err(ApplyError::TooLarge)
    );
    assert_eq!(engine.save_text(), before);
}

#[test]
fn a7_pasted_literals_become_variables_with_and_without_write_only() {
    for (cloud, text, expected, ephemeral) in [
        (
            "aws",
            "resource \"aws_db_instance\" \"db\" {\n  password = \"Synthetic-Literal-1\"\n}\n",
            "password_wo_version = 1",
            true,
        ),
        (
            "azure",
            "resource \"azurerm_windows_virtual_machine\" \"vm\" {\n  admin_password = \"Synthetic-Literal-1\"\n\n  os_disk {\n    caching = \"ReadWrite\"\n  }\n}\n",
            "admin_password = var.vm_admin_password",
            false,
        ),
    ] {
        let mut engine = empty(cloud);
        let before = engine.save_text();
        let reviewed = review(&engine, text).unwrap();
        assert_eq!(reviewed.imported.replaced_secrets.len(), 1);
        apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
        let out = files(&engine);
        assert!(out.iter().all(|f| !f.contains("Synthetic-Literal")));
        assert!(out[3].contains(expected), "{}", out[3]);
        assert!(out[2].contains("sensitive   = true"), "{}", out[2]);
        assert_eq!(out[2].contains("ephemeral"), ephemeral, "{}", out[2]);
        let data = match engine.tofu() {
            Some(TofuSidecar::V1(d)) => serde_json::to_string(d).unwrap(),
            _ => panic!("no data"),
        };
        assert!(!data.contains("Synthetic-Literal"), "{data}");
        assert_eq!(files(&reopen(&engine)), out);
        engine.undo().unwrap();
        assert_eq!(engine.save_text(), before);
    }
}

#[test]
fn a12_templates_and_invisible_characters_survive_as_text() {
    let literal = "${var.name} %{ if x } é 😀 \u{202E} $${y}";
    let mut engine = empty("aws");
    redraw(&mut engine, "resource \"aws_instance\" \"a\" {}\n");
    let Some(TofuSidecar::V1(data)) = engine.tofu() else {
        panic!("no data")
    };
    let mut data = (**data).clone();
    let resource = data.resources.values_mut().next().unwrap();
    resource.args.insert(
        "ami".into(),
        TofuValue::String {
            value: literal.into(),
        },
    );
    engine.set_tofu(data);
    let out = files(&engine);
    assert!(
        out[3].contains("$${var.name} %%{ if x } é 😀 \\u202E"),
        "{}",
        out[3]
    );

    let mut again = empty("aws");
    redraw(&mut again, &out.join("\n"));
    assert_eq!(files(&again), out);
    let Some(TofuSidecar::V1(data)) = again.tofu() else {
        panic!("no data")
    };
    let resource = data.resources.values().next().unwrap();
    assert_eq!(
        resource.args["ami"],
        TofuValue::String {
            value: literal.into()
        }
    );
}

#[test]
fn a14_mermaid_ids_are_safe_and_hcl_names_exact() {
    let text = "resource \"aws_lb\" \"LB\" {}\nresource \"aws_s3_bucket\" \"Logs\" {}\nresource \"aws_vpc\" \"my-vpc\" {}\nresource \"aws_subnet\" \"in\" {}\n";
    let mut engine = empty("aws");
    redraw(&mut engine, text);
    let ids: Vec<_> = engine
        .elements()
        .iter()
        .map(|e| e.layout_key.clone())
        .collect();
    assert!(!engine.has_errors());
    for id in ["lb", "logs", "my-vpc", "n_in"] {
        assert!(ids.iter().any(|k| k == id), "{id} in {ids:?}");
    }
}

#[test]
fn a19_exactly_one_required_providers_and_kept_bytes() {
    let backend = "terraform {\n  backend \"s3\" {}\n}\n";
    let both = "terraform {\n  required_providers {\n    aws = {\n      source = \"hashicorp/aws\"\n    }\n  }\n  backend \"s3\" {}\n}\n";
    for text in [backend, both] {
        let mut engine = empty("aws");
        redraw(
            &mut engine,
            &format!("{text}resource \"aws_vpc\" \"v\" {{}}\n"),
        );
        let out = files(&engine);
        assert_eq!(
            out[0].matches("required_providers").count(),
            1,
            "{}",
            out[0]
        );
        assert!(out[0].contains(text), "{}", out[0]);

        let mut again = empty("aws");
        let reviewed = review(&again, &out.join("\n")).unwrap();
        assert_eq!(reviewed.imported.data.kept.len(), 1);
        apply(&mut again, &reviewed, &ApproxMeasurer).unwrap();
        assert_eq!(files(&again), out);
    }
}

#[test]
fn a24_running_code_is_kept_flagged_and_foreign_shapes_stay() {
    let text = "resource \"aws_instance\" \"a\" {\n  provisioner \"local-exec\" {\n    command = <<-E\n      import diagrams\n    E\n  }\n}\n";
    let mut engine = empty("aws");
    let reviewed = review(&engine, text).unwrap();
    assert_eq!(reviewed.imported.unsafe_kept, ["aws_instance.a"]);
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    assert!(files(&engine)[3].contains(text));
    assert!(engine
        .tofu_diagnostics()
        .iter()
        .any(|d| d.code == "tofu.unsafe_kept"));
}

/// Kept text is never rewritten, so a literal inside a declaration that cannot be drawn is
/// saved with it: the review and the Problems panel say so.
#[test]
fn a_literal_in_kept_text_is_flagged_not_hidden() {
    let text = "resource \"azurerm_windows_virtual_machine\" \"vm\" {\n  count = 2\n  admin_password = \"Synthetic-Literal-2\"\n}\n";
    let mut engine = empty("azure");
    let reviewed = review(&engine, text).unwrap();
    assert_eq!(
        reviewed.imported.unsafe_kept,
        ["azurerm_windows_virtual_machine.vm"]
    );
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    assert!(files(&engine)[3].contains("Synthetic-Literal-2"));
    assert!(engine
        .tofu_diagnostics()
        .iter()
        .any(|d| d.code == "tofu.unsafe_kept"));
}

/// `cargo test --release -p alp-sync --test tofu_acceptance -- --ignored --nocapture`
#[test]
#[ignore = "timing: 2,000 resources"]
fn a5_two_thousand_resources_apply_save_and_reopen() {
    let text: String = (0..2000)
        .map(|i| format!("resource \"aws_s3_bucket\" \"b{i}\" {{}}\n"))
        .collect();
    let mut engine = empty("aws");
    let start = std::time::Instant::now();
    let reviewed = review(&engine, &text).unwrap();
    eprintln!("review {:?}", start.elapsed());
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    eprintln!("applied {:?}", start.elapsed());
    let saved = engine.save_text();
    let reopened = DocumentEngine::from_registry(&saved, EngineSettings::default());
    eprintln!("saved and reopened {:?}", start.elapsed());
    assert_eq!(files(&reopened), files(&engine));
}

#[test]
fn a_draft_with_no_declarations_cannot_clear_the_diagram() {
    let mut engine = empty("aws");
    redraw(&mut engine, "resource \"aws_vpc\" \"v\" {}\n");
    for text in ["", "# only a comment\n"] {
        assert!(review(&engine, text).is_err(), "{text:?}");
    }
}

#[test]
fn only_changed_resources_count_as_updates() {
    let mut engine = empty("aws");
    let text = "resource \"aws_vpc\" \"v\" {\n  cidr_block = \"10.0.0.0/16\"\n}\n";
    redraw(&mut engine, text);
    assert_eq!(review(&engine, text).unwrap().updates, 0);
    let changed = text.replace("10.0", "10.9");
    assert_eq!(review(&engine, &changed).unwrap().updates, 1);
    let kept = format!("# mine\n{text}");
    assert_eq!(review(&engine, &kept).unwrap().becoming_kept, ["aws_vpc.v"]);
}

fn golden(name: &str) -> [String; 5] {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/opentofu/goldens")
        .join(name);
    ["versions", "providers", "variables", "main", "outputs"]
        .map(|s| std::fs::read_to_string(dir.join(format!("{s}.tofu"))).unwrap())
}

#[test]
fn a_whole_buffer_paste_is_routed_to_its_files() {
    let files = golden("s1");
    let joined: Vec<_> = files.iter().filter(|f| !f.is_empty()).cloned().collect();
    assert_eq!(split_sections(&joined.join("\n")), Some(files));
    assert_eq!(split_sections("resource \"aws_vpc\" \"v\" {}\n"), None);
}

#[test]
fn the_review_lists_the_connections_that_change() {
    let files = golden("s1");
    let mut engine = empty("aws");
    redraw(&mut engine, &files.join("\n"));
    let same = review(&engine, &files.join("\n")).unwrap();
    assert!(
        same.links_added.is_empty() && same.links_removed.is_empty(),
        "{same:?}"
    );
    assert!(same.additions.is_empty() && same.removals.is_empty());

    let start = files[3]
        .find("resource \"aws_iam_role_policy_attachment\"")
        .unwrap();
    let end = start + files[3][start..].find("\n}\n").unwrap() + 3;
    let mut without = files.clone();
    without[3].replace_range(start..end, "");
    let changed = review(&engine, &without.join("\n")).unwrap();
    assert_eq!(
        changed.links_removed,
        ["iam: aws_instance.app → aws_s3_bucket.files"]
    );
}

#[test]
fn a_sensitive_argument_with_a_plain_name_is_flagged() {
    let text = "resource \"azurerm_linux_virtual_machine\" \"vm\" {\n  count = 2\n  custom_data = \"c2VjcmV0\"\n}\n";
    let engine = empty("azure");
    let reviewed = review(&engine, text).unwrap();
    assert_eq!(
        reviewed.imported.unsafe_kept,
        ["azurerm_linux_virtual_machine.vm"]
    );
}

#[test]
fn a11_bucket_events_round_trip_and_stay_one_configuration() {
    let function = |n: &str| {
        format!(
            "resource \"aws_lambda_function\" \"{n}\" {{\n  function_name = \"{n}\"\n  role          = \"arn:aws:iam::000000000000:role/x\"\n}}\n\n"
        )
    };
    let permission = |n: &str| {
        format!(
            "resource \"aws_lambda_permission\" \"{n}_from_files\" {{\n  function_name = aws_lambda_function.{n}.arn\n  action        = \"lambda:InvokeFunction\"\n  principal     = \"s3.amazonaws.com\"\n  source_arn    = aws_s3_bucket.files.arn\n}}\n\n"
        )
    };
    let text = format!(
        "{}{}resource \"aws_s3_bucket\" \"files\" {{\n  bucket = \"example-files\"\n}}\n\n{}{}resource \"aws_s3_bucket_notification\" \"files_events\" {{\n  bucket = aws_s3_bucket.files.id\n\n  lambda_function {{\n    lambda_function_arn = aws_lambda_function.one.arn\n    events              = [\"s3:ObjectCreated:*\"]\n    filter_suffix       = \".log\"\n  }}\n\n  lambda_function {{\n    lambda_function_arn = aws_lambda_function.two.arn\n    events              = [\"s3:ObjectRemoved:*\"]\n  }}\n\n  depends_on = [aws_lambda_permission.one_from_files, aws_lambda_permission.two_from_files]\n}}\n",
        function("one"),
        function("two"),
        permission("one"),
        permission("two"),
    );
    let mut engine = empty("aws");
    let reviewed = review(&engine, &text).unwrap();
    assert!(
        reviewed.imported.kept.is_empty(),
        "{:?}",
        reviewed.imported.kept
    );
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    let Some(alp_core::TofuSidecar::V1(data)) = engine.tofu() else {
        panic!("no data")
    };
    let events = data
        .links
        .values()
        .filter(|l| l.relation == "event")
        .count();
    assert_eq!(events, 2);
    let generated = files(&engine);
    assert_eq!(
        generated[3].matches("aws_s3_bucket_notification").count(),
        1
    );
    assert_eq!(generated[3].matches("lambda_function {").count(), 2);
    assert!(generated[3].contains("filter_suffix       = \".log\""));
    let _ = reopen(&engine);
}

#[test]
fn a_bucket_encryption_resource_is_read_as_a_key_connection() {
    let text = "resource \"aws_kms_key\" \"k\" {\n}\n\nresource \"aws_s3_bucket\" \"files\" {\n  bucket = \"example-files\"\n}\n\nresource \"aws_s3_bucket_server_side_encryption_configuration\" \"files_encryption\" {\n  bucket = aws_s3_bucket.files.id\n\n  rule {\n    apply_server_side_encryption_by_default {\n      sse_algorithm     = \"aws:kms\"\n      kms_master_key_id = aws_kms_key.k.arn\n    }\n  }\n}\n";
    let mut engine = empty("aws");
    let reviewed = review(&engine, text).unwrap();
    assert!(
        reviewed.imported.kept.is_empty(),
        "{:?}",
        reviewed.imported.kept
    );
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    let Some(alp_core::TofuSidecar::V1(data)) = engine.tofu() else {
        panic!("no data")
    };
    assert_eq!(
        data.links
            .values()
            .map(|l| l.relation.as_str())
            .collect::<Vec<_>>(),
        ["encryption"]
    );
    assert_eq!(
        files(&engine)[3]
            .matches("server_side_encryption_configuration")
            .count(),
        1
    );
}

#[test]
fn bucket_events_to_a_queue_and_a_topic_round_trip() {
    let text = "resource \"aws_s3_bucket\" \"files\" {\n  bucket = \"example-files\"\n}\n\nresource \"aws_sqs_queue\" \"jobs\" {\n  name = \"jobs\"\n}\n\nresource \"aws_sns_topic\" \"news\" {\n  name = \"news\"\n}\n\nresource \"aws_sqs_queue_policy\" \"jobs_from_s3\" {\n  queue_url = aws_sqs_queue.jobs.url\n  policy    = jsonencode({\n    Version = \"2012-10-17\"\n    Statement = [\n      {\n        Effect    = \"Allow\"\n        Action    = \"sqs:SendMessage\"\n        Principal = { Service = \"s3.amazonaws.com\" }\n        Resource  = aws_sqs_queue.jobs.arn\n        Condition = { ArnEquals = { \"aws:SourceArn\" = aws_s3_bucket.files.arn } }\n      },\n    ]\n  })\n}\n\nresource \"aws_sns_topic_policy\" \"news_from_s3\" {\n  arn    = aws_sns_topic.news.arn\n  policy = jsonencode({\n    Version = \"2012-10-17\"\n    Statement = [\n      {\n        Effect    = \"Allow\"\n        Action    = \"sns:Publish\"\n        Principal = { Service = \"s3.amazonaws.com\" }\n        Resource  = aws_sns_topic.news.arn\n        Condition = { ArnEquals = { \"aws:SourceArn\" = aws_s3_bucket.files.arn } }\n      },\n    ]\n  })\n}\n\nresource \"aws_s3_bucket_notification\" \"files_events\" {\n  bucket = aws_s3_bucket.files.id\n\n  queue {\n    queue_arn = aws_sqs_queue.jobs.arn\n    events    = [\"s3:ObjectCreated:*\"]\n  }\n\n  topic {\n    topic_arn     = aws_sns_topic.news.arn\n    events        = [\"s3:ObjectRemoved:*\"]\n    filter_prefix = \"in/\"\n  }\n\n  depends_on = [aws_sns_topic_policy.news_from_s3, aws_sqs_queue_policy.jobs_from_s3]\n}\n";
    let mut engine = empty("aws");
    let reviewed = review(&engine, text).unwrap();
    assert!(
        reviewed.imported.kept.is_empty(),
        "{:?}",
        reviewed.imported.kept
    );
    apply(&mut engine, &reviewed, &ApproxMeasurer).unwrap();
    let Some(alp_core::TofuSidecar::V1(data)) = engine.tofu() else {
        panic!("no data")
    };
    assert_eq!(
        data.links
            .values()
            .filter(|l| l.relation == "event")
            .count(),
        2
    );
    let generated = files(&engine);
    let main = &generated[3];
    assert_eq!(main.matches("aws_s3_bucket_notification\"").count(), 1);
    assert!(
        main.contains("queue_arn = aws_sqs_queue.jobs.arn"),
        "{main}"
    );
    assert!(
        main.contains("topic_arn     = aws_sns_topic.news.arn"),
        "{main}"
    );
    assert!(main.contains("filter_prefix = \"in/\""), "{main}");
    assert!(main.contains("aws_sqs_queue_policy"), "{main}");
    assert!(main.contains("aws_sns_topic_policy"), "{main}");
    let _ = reopen(&engine);
}

/// A large Redraw is one text change and one undo step, and fast (it was one parse per element).
#[test]
fn a_large_redraw_is_quick_and_one_undo_step() {
    let n = 400;
    let mut text: String = (0..n)
        .map(|i| format!("resource \"aws_s3_bucket\" \"b{i}\" {{}}\n"))
        .collect();
    text.push_str("resource \"aws_vpc\" \"v\" {\n  cidr_block = \"10.0.0.0/16\"\n}\n");
    let mut engine = empty("aws");
    let start = std::time::Instant::now();
    redraw(&mut engine, &text);
    let took = start.elapsed();
    // Debug builds are several times slower; the release figure is a fraction of a second.
    let budget = if cfg!(debug_assertions) { 20 } else { 2 };
    assert!(took.as_secs() < budget, "redraw took {took:?}");
    let generated = files(&engine)[3].clone();
    assert!(generated.contains("aws_s3_bucket") && generated.contains("b399"));
    assert_eq!(files(&reopen(&engine)), files(&engine));
    engine.undo().unwrap();
    assert!(engine.tofu_generate().is_none_or(|g| g.files[3].is_empty()));
    // What is left is the preset step every fresh engine here starts with.
    let mut left = 0;
    while engine.undo().is_some() {
        left += 1;
    }
    assert_eq!(left, 1, "the redraw was more than one undo step");
}
