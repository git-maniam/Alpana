//! CR-010 T6: the five-file OpenTofu export (spec A8, §13).

use std::fs;
use std::io;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use alp_export::tofu::{self, ExportError, FormatError, FILE_NAMES};

fn temp(tag: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let p = std::env::temp_dir().join(format!(
        "alpana-t6-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn files(tag: &str) -> [String; 5] {
    [
        format!("terraform {{}}\n# {tag}\n"),
        "provider \"aws\" {}\n".into(),
        String::new(),
        format!("resource \"aws_vpc\" \"{tag}\" {{}}\n"),
        String::new(),
    ]
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    v.sort();
    v
}

#[test]
fn writes_five_files_with_exact_bytes_and_reexport_is_identical() {
    let dir = temp("bytes");
    let f = files("a");
    tofu::write(&dir, &f).unwrap();
    for (name, text) in FILE_NAMES.iter().zip(&f) {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), *text);
    }
    assert_eq!(fs::metadata(dir.join("outputs.tofu")).unwrap().len(), 0);
    tofu::write(&dir, &f).unwrap();
    for (name, text) in FILE_NAMES.iter().zip(&f) {
        assert_eq!(fs::read(dir.join(name)).unwrap(), text.as_bytes());
    }
    assert_eq!(names(&dir).len(), 5, "no staging or backup files left");
}

#[test]
fn unrelated_files_are_preserved() {
    let dir = temp("other");
    fs::write(dir.join("notes.md"), "keep").unwrap();
    fs::write(dir.join("extra.tf"), "# mine\n").unwrap();
    tofu::write(&dir, &files("b")).unwrap();
    assert_eq!(fs::read_to_string(dir.join("notes.md")).unwrap(), "keep");
    assert_eq!(
        fs::read_to_string(dir.join("extra.tf")).unwrap(),
        "# mine\n"
    );
}

#[test]
fn failed_second_replacement_restores_old_files() {
    let dir = temp("rollback");
    let old = files("old");
    tofu::write(&dir, &old).unwrap();
    let new = files("new");
    let calls = std::cell::Cell::new(0);
    let err = tofu::write_with(&dir, &new, &|from, to| {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "boom"))
        } else {
            fs::rename(from, to)
        }
    })
    .unwrap_err();
    assert!(matches!(
        err,
        ExportError::Io {
            action: "replace",
            ..
        }
    ));
    for (name, text) in FILE_NAMES.iter().zip(&old) {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), *text, "{name}");
    }
    assert_eq!(names(&dir).len(), 5, "staging and backups are removed");
}

#[test]
fn failed_replacement_in_an_empty_folder_leaves_nothing() {
    let dir = temp("rollback-new");
    let calls = std::cell::Cell::new(0);
    tofu::write_with(&dir, &files("n"), &|from, to| {
        calls.set(calls.get() + 1);
        if calls.get() == 3 {
            Err(io::Error::other("boom"))
        } else {
            fs::rename(from, to)
        }
    })
    .unwrap_err();
    assert!(names(&dir).is_empty(), "{:?}", names(&dir));
}

#[test]
fn symlink_target_is_refused() {
    let dir = temp("symlink");
    let elsewhere = temp("symlink-target");
    fs::write(elsewhere.join("real"), "x").unwrap();
    symlink(elsewhere.join("real"), dir.join("main.tofu")).unwrap();
    let f = files("s");
    assert!(matches!(tofu::plan(&dir, &f), Err(ExportError::Symlink(_))));
    assert!(matches!(
        tofu::write(&dir, &f),
        Err(ExportError::Symlink(_))
    ));
    assert_eq!(fs::read_to_string(elsewhere.join("real")).unwrap(), "x");
    assert_eq!(names(&dir), ["main.tofu"]);
}

#[test]
fn a_symlinked_parent_folder_is_allowed() {
    let real = temp("parent-real");
    let link = temp("parent-link").join("l");
    symlink(&real, &link).unwrap();
    tofu::write(&link, &files("p")).unwrap();
    assert!(real.join("main.tofu").is_file());
}

#[test]
fn plan_lists_overwrites_shadows_and_overrides() {
    let dir = temp("plan");
    fs::write(dir.join("main.tofu"), "old").unwrap();
    fs::write(dir.join("variables.tf"), "variable \"x\" {}\n").unwrap();
    fs::write(dir.join("outputs.tf"), "").unwrap();
    fs::write(dir.join("main_override.tf"), "").unwrap();
    fs::write(dir.join("readme.md"), "").unwrap();
    let plan = tofu::plan(&dir, &files("p")).unwrap();
    assert_eq!(plan.overwrite, [dir.join("main.tofu")]);
    assert!(plan.needs_confirmation());
    assert_eq!(plan.overrides, ["main_override.tf"]);
    let shadow = |t: &str| plan.shadows.iter().find(|s| s.target == t).unwrap();
    assert_eq!(shadow("variables.tofu").existing, "variables.tf");
    assert!(shadow("variables.tofu").target_is_empty);
    assert!(shadow("outputs.tofu").target_is_empty);
    assert_eq!(plan.shadows.len(), 2);
    assert!(!plan.existing_config.contains(&"readme.md".to_string()));

    let empty = temp("plan-empty");
    let plan = tofu::plan(&empty, &files("p")).unwrap();
    assert!(!plan.needs_confirmation() && plan.overwrite.is_empty());
    assert!(matches!(
        tofu::plan(&empty.join("missing"), &files("p")),
        Err(ExportError::NotADirectory(_))
    ));
}

#[test]
fn formatter_absent_failing_hanging_and_working() {
    let dir = temp("fmt");
    let f = files("f");

    assert_eq!(
        tofu::format(&f, Some(&dir.join("nope"))).unwrap_err(),
        FormatError::NotFound
    );

    let failing = script(&dir, "fail", "cat >/dev/null; echo secret-value; exit 3");
    let err = tofu::format(&f, Some(&failing)).unwrap_err();
    assert_eq!(err, FormatError::Failed(Some(3)));
    assert!(!err.to_string().contains("secret"));

    let hanging = script(&dir, "hang", "exec sleep 30");
    let start = std::time::Instant::now();
    assert_eq!(
        tofu::format(&f, Some(&hanging)).unwrap_err(),
        FormatError::TimedOut
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(8));

    let flood = script(&dir, "flood", "exec yes");
    assert_eq!(
        tofu::format(&f, Some(&flood)).unwrap_err(),
        FormatError::TooLarge
    );

    // Sees a cleared environment, receives `fmt -`, echoes stdin uppercased.
    let ok = script(
        &dir,
        "ok",
        "[ \"$1 $2\" = \"fmt -\" ] || exit 9\n[ -z \"$HOME\" ] || exit 8\n[ -z \"$TF_CLI_ARGS\" ] || exit 7\ntr a-z A-Z",
    );
    std::env::set_var("TF_CLI_ARGS", "-x");
    let out = tofu::format(&f, Some(&ok)).unwrap();
    std::env::remove_var("TF_CLI_ARGS");
    assert_eq!(out[3], f[3].to_uppercase());
    assert!(
        out[2].is_empty() && out[4].is_empty(),
        "empty files skip the formatter"
    );
}

#[test]
fn a_cancelled_formatter_stops_at_once() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let dir = temp("fmt-cancel");
    let f = files("c");
    let hanging = script(&dir, "hang", "exec sleep 30");
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    let setter = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(150));
        flag.store(true, Ordering::Relaxed);
    });
    let start = std::time::Instant::now();
    assert_eq!(
        tofu::format_cancellable(&f, Some(&hanging), &cancel).unwrap_err(),
        FormatError::Cancelled
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
    setter.join().unwrap();
}

#[test]
fn a_failed_formatter_leaves_the_draft_and_old_files() {
    let dir = temp("fmt-keep");
    let old = files("old");
    tofu::write(&dir, &old).unwrap();
    let bin = script(&dir, "fail", "exit 1");
    let new = files("new");
    assert!(tofu::format(&new, Some(&bin)).is_err());
    for (name, text) in FILE_NAMES.iter().zip(&old) {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), *text);
    }
}

#[test]
fn added_files_are_written_beside_the_five_and_unsafe_names_are_skipped() {
    let root = temp("added");
    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let dir = &out;
    let files = vec![
        (
            "terraform.tfvars".to_owned(),
            "prefix = \"demo\"\n".to_owned(),
        ),
        ("../escape.tf".to_owned(), "x".to_owned()),
        ("main.tofu".to_owned(), "clobber".to_owned()),
    ];
    assert!(tofu::plan_added(dir, &files).unwrap().is_empty());
    tofu::write_added(dir, &files).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("terraform.tfvars")).unwrap(),
        "prefix = \"demo\"\n"
    );
    assert!(!dir.join("main.tofu").exists());
    assert!(!root.join("escape.tf").exists());
    // A second export reports the file it would replace, and leaves no staged leftovers.
    assert_eq!(tofu::plan_added(dir, &files).unwrap().len(), 1);
    tofu::write_added(dir, &files).unwrap();
    let names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["terraform.tfvars"]);
}
