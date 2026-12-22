use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn home() -> TempDir {
    tempfile::tempdir().unwrap()
}

fn invoke(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lacish"))
        .args(args)
        .env("LACISH_HOME", home)
        .output()
        .unwrap()
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn add(home: &Path, script: &Path, name: &str, cwd: &Path, extra: &[&str]) -> Value {
    let mut args = vec![
        "add",
        script.to_str().unwrap(),
        "--name",
        name,
        "--cwd",
        cwd.to_str().unwrap(),
        "--json",
    ];
    args.extend_from_slice(extra);
    serde_json::from_str(&success(invoke(home, &args))).unwrap()
}

fn python_script(dir: &Path) -> std::path::PathBuf {
    let script = dir.join("worker.py");
    fs::write(&script, "import json, os, sys\nprint(json.dumps({'cwd': os.getcwd(), 'args': sys.argv[1:]}), flush=True)\nsys.exit(int(sys.argv[1]) if len(sys.argv) > 1 and sys.argv[1].isdigit() else 0)\n").unwrap();
    script
}

#[cfg(windows)]
const PYTHON: &str = "python";
#[cfg(not(windows))]
const PYTHON: &str = "python3";

#[test]
fn lifecycle_keeps_execution_identity_and_runs_original_with_args() {
    let home = home();
    let project = tempfile::tempdir().unwrap();
    let script = python_script(project.path());
    let added = add(
        home.path(),
        &script,
        "worker",
        project.path(),
        &["--interpreter", PYTHON, "--", "hello world"],
    );
    let id = added["id"].as_str().unwrap().to_owned();
    let duplicate = add(
        home.path(),
        &script,
        "worker",
        project.path(),
        &["--interpreter", PYTHON, "--", "hello world"],
    );
    assert_eq!(duplicate["id"], id);
    let list: Value =
        serde_json::from_str(&success(invoke(home.path(), &["list", "--json"]))).unwrap();

    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(
        Path::new(added["cwd"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        project.path().canonicalize().unwrap()
    );
    assert_eq!(added["args"], json!(["hello world"]));

    let dry: Value = serde_json::from_str(&success(invoke(
        home.path(),
        &["run", &id, "--dry-run", "--json"],
    )))
    .unwrap();
    assert_eq!(dry["id"], id);
    assert!(dry["command"].as_str().unwrap().contains("hello world"));

    let noted: Value = serde_json::from_str(&success(invoke(
        home.path(),
        &["note", &id, "remember this", "--json"],
    )))
    .unwrap();
    assert_eq!(noted["id"], id);
    assert_eq!(noted["notes"], "remember this");
    let appended: Value = serde_json::from_str(&success(invoke(
        home.path(),
        &["note", &id, "then this", "--append", "--json"],
    )))
    .unwrap();
    assert_eq!(appended["notes"], "remember this\nthen this");

    let run = invoke(home.path(), &["run", &id]);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let result: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(
        Path::new(result["cwd"].as_str().unwrap())
            .canonicalize()
            .unwrap(),
        project.path().canonicalize().unwrap()
    );
    assert_eq!(result["args"], json!(["hello world"]));

    let shown: Value =
        serde_json::from_str(&success(invoke(home.path(), &["show", &id, "--json"]))).unwrap();
    assert_eq!(shown["id"], id);
    assert_eq!(shown["notes"], "remember this\nthen this");
    let list: Value =
        serde_json::from_str(&success(invoke(home.path(), &["list", "--json"]))).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    let found: Value = serde_json::from_str(&success(invoke(
        home.path(),
        &["search", "worker", "--json"],
    )))
    .unwrap();
    assert_eq!(found[0]["id"], id);
}

#[test]
fn conflicting_add_cannot_overwrite_inherited_project_or_concurrent_notes() {
    let home = home();
    let project = tempfile::tempdir().unwrap();
    let cwd = project.path();
    let script = python_script(cwd);
    add(home.path(), &script, "first", cwd, &["--project", "North"]);
    let entry = add(home.path(), &script, "second", cwd, &[]);
    assert_eq!(entry["project"], "North");
    assert_eq!(add(home.path(), &script, "second", cwd, &[]), entry);
    let id = entry["id"].as_str().unwrap();
    std::thread::scope(|scope| {
        for text in ["alpha", "beta", "gamma"] {
            let home = home.path();
            scope.spawn(move || {
                success(invoke(home, &["note", id, text, "--append"]));
            });
        }
    });
    let conflict = invoke(
        home.path(),
        &[
            "add",
            script.to_str().unwrap(),
            "-n",
            "second",
            "--cwd",
            cwd.to_str().unwrap(),
            "--project",
            "South",
            "--notes",
            "stale",
        ],
    );
    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("different metadata"));
    let entries: Vec<Value> =
        serde_json::from_slice(&invoke(home.path(), &["list", "--json"]).stdout).unwrap();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|e| e["project"] == "North"));
    let mut notes: Vec<_> = entries[1]["notes"].as_str().unwrap().lines().collect();
    notes.sort_unstable();
    assert_eq!(notes, ["alpha", "beta", "gamma"]);
    assert!(!invoke(home.path(), &["run", &id[..8]]).status.success());
}

#[test]
fn same_names_in_different_directories_are_distinct_and_errors_are_nonzero() {
    let home = home();
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let one = python_script(first.path());
    let two = python_script(second.path());
    let a = add(
        home.path(),
        &one,
        "same",
        first.path(),
        &["--interpreter", PYTHON],
    );
    let b = add(
        home.path(),
        &two,
        "same",
        second.path(),
        &["--interpreter", PYTHON],
    );
    let id_a = a["id"].as_str().unwrap();
    let id_b = b["id"].as_str().unwrap();
    assert_ne!(id_a, id_b);

    let bad_id = invoke(home.path(), &["show", "not-an-id"]);
    assert!(!bad_id.status.success());
    assert!(!bad_id.stderr.is_empty());
    assert!(!invoke(home.path(), &["run", "not-an-id"]).status.success());
    let missing = invoke(
        home.path(),
        &[
            "add",
            first.path().join("missing.py").to_str().unwrap(),
            "--name",
            "missing",
        ],
    );
    assert!(!missing.status.success());
    let invalid_option = invoke(home.path(), &["run", id_a, "--json"]);
    assert!(!invalid_option.status.success());
}

#[test]
fn same_script_runs_from_each_saved_working_directory() {
    let home = home();
    let project_a = tempfile::tempdir().unwrap();
    let project_b = tempfile::tempdir().unwrap();
    let script = python_script(project_a.path());
    let first = add(
        home.path(),
        &script,
        "shared",
        project_a.path(),
        &["--interpreter", PYTHON],
    );
    let second = add(
        home.path(),
        &script,
        "shared",
        project_b.path(),
        &["--interpreter", PYTHON],
    );
    let first_id = first["id"].as_str().unwrap();
    let second_id = second["id"].as_str().unwrap();
    assert_ne!(first_id, second_id);

    for (id, cwd) in [(first_id, project_a.path()), (second_id, project_b.path())] {
        let output = invoke(home.path(), &["run", id]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            Path::new(result["cwd"].as_str().unwrap())
                .canonicalize()
                .unwrap(),
            cwd.canonicalize().unwrap()
        );
    }
}

#[test]
fn child_exit_status_is_forwarded() {
    let home = home();
    let project = tempfile::tempdir().unwrap();
    let script = python_script(project.path());
    let added = add(
        home.path(),
        &script,
        "exit",
        project.path(),
        &["--interpreter", PYTHON, "--", "7"],
    );
    let id = added["id"].as_str().unwrap();
    let output = invoke(home.path(), &["run", id]);
    assert_eq!(output.status.code(), Some(7));
}

#[test]
fn headless_bare_command_does_not_open_ui() {
    let home = home();
    let output = invoke(home.path(), &[]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("interactive terminal"));
}
