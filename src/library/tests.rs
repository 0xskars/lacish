use super::*;
use tempfile::tempdir;

fn entry(script: &Path, cwd: &Path, name: &str) -> Entry {
    Entry {
        name: name.into(),
        script: script.to_str().unwrap().into(),
        cwd: cwd.to_str().unwrap().into(),
        interpreter: "sh".into(),
        description: "Inspect working tree".into(),
        tags: "git,review".into(),
        project: String::new(),
        project_color: String::new(),
        notes: String::new(),
        args: vec![],
    }
}

#[test]
fn fuzzy_terms_match_across_fields_and_rank_by_relevance() {
    let entries = [
        entry(
            Path::new("/tools/run"),
            Path::new("/main"),
            "Check other directories for extensions",
        ),
        entry(
            Path::new("/tools/usage"),
            Path::new("/sandbox"),
            "Codex quota report",
        ),
    ];
    assert_eq!(search(&entries, "CODEX")[0], 1);
    for query in [
        "quota",
        "wrktr sndbx",
        "review usage",
        "tl/usg",
        "GIT codex quota",
    ] {
        assert_eq!(search(&entries, query), [1], "{query}");
    }
    assert!(search(&entries, "codex xyz").is_empty());
    assert_eq!(search(&entries, "  "), [0, 1]);
}

#[cfg(unix)]
#[test]
fn persisted_references_read_distinct_relative_files_and_live_script_edits() -> Result<()> {
    let tmp = tempdir()?;
    let script = tmp.path().join("report's file.sh");
    fs::write(&script, "exit 99")?;
    let store = Store(tmp.path().join("library"));
    let initial_dir = env::current_dir()?;
    let args = [
        "--target",
        "debug build",
        "a'b",
        "",
        "$(echo expanded); *",
        "#tag",
    ];
    for name in ["main checkout", "feature branch"] {
        let dir = tmp.path().join(name);
        fs::create_dir(&dir)?;
        fs::write(dir.join("config.toml"), format!("{name}\n"))?;
        let mut saved = entry(&script, &dir, name).prepare()?;
        saved.args = args.map(str::to_string).to_vec();
        store.update(None, |list| saved.save(list, None))?;
    }
    fs::write(&script, "cat ./config.toml; printf '%s\\n' \"$@\"")?;
    let entries = store.read()?;
    assert_eq!(entries.len(), 2);
    for (saved, name) in entries.iter().zip(["main checkout", "feature branch"]) {
        let shown = shell_words::split(&saved.preview())?;
        assert_eq!(shown, saved.argv().collect::<Vec<_>>());
        let out = saved.command()?.output()?;
        assert!(out.status.success());
        assert_eq!(
            String::from_utf8(out.stdout)?,
            format!("{name}\n{}\n", args.join("\n"))
        );
    }
    assert_eq!(env::current_dir()?, initial_dir);
    Ok(())
}

#[test]
fn broken_references_block_even_an_interpreter_that_ignores_the_script() -> Result<()> {
    let tmp = tempdir()?;
    let script = tmp.path().join("script");
    let cwd = tmp.path().join("project");
    fs::create_dir(&cwd)?;
    fs::write(&script, "")?;
    let mut saved = entry(&script, &cwd, "Check").prepare()?;
    saved.interpreter.clear();
    fs::remove_dir(&cwd)?;
    assert!(
        saved
            .command()
            .unwrap_err()
            .to_string()
            .contains("Working directory")
    );
    fs::create_dir(&cwd)?;
    fs::remove_file(&script)?;
    assert!(saved.command().unwrap_err().to_string().contains("Script"));
    fs::create_dir(&script)?;
    assert!(saved.command().is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn direct_executable_with_spaces_and_nonzero_exit() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempdir()?;
    let script = tmp.path().join("my report");
    fs::write(&script, "#!/bin/sh\nprintf '%s' \"$1\"; exit 7\n")?;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700))?;
    let mut saved = entry(&script, tmp.path(), "direct");
    saved.interpreter.clear();
    saved.args.push("literal input".into());
    let out = saved.prepare()?.command()?.output()?;
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(out.stdout, b"literal input");
    Ok(())
}

#[test]
fn stale_edits_and_corrupt_metadata_cannot_overwrite_the_library() -> Result<()> {
    let tmp = tempdir()?;
    let store = Store(tmp.path().into());
    let script = tmp.path().join("x");
    fs::write(&script, "")?;
    let old = store.read()?;
    let first = entry(&script, tmp.path(), "one").prepare()?;
    let (saved, _) = store.update(None, |list| first.save(list, None))?;
    let clear = |list: &mut Vec<Entry>| {
        list.clear();
        Ok(())
    };
    assert!(store.update(Some(&old), clear).is_err());
    assert_eq!(store.read()?, saved);
    let path = tmp.path().join("entries.json");
    fs::write(&path, "not JSON")?;
    assert!(store.update(None, clear).is_err());
    assert_eq!(fs::read_to_string(path)?, "not JSON");
    let bad = entry(Path::new("relative"), tmp.path(), "untrusted");
    fs::write(tmp.path().join("entries.json"), serde_json::to_vec(&[bad])?)?;
    assert!(store.read().is_err());
    Ok(())
}

#[test]
fn old_records_gain_searchable_metadata_without_changing_execution() -> Result<()> {
    let tmp = tempdir()?;
    let store = Store(tmp.path().join("library"));
    fs::create_dir(&store.0)?;
    let script = tmp.path().join("report.sh");
    fs::write(
        &script,
        "cat config.toml; printf ' argc=%s first=%s' \"$#\" \"$1\"",
    )?;
    let mut records = Vec::new();
    for branch in ["west", "east"] {
        let cwd = tmp.path().join(branch).join("api");
        fs::create_dir_all(&cwd)?;
        fs::write(cwd.join("config.toml"), branch)?;
        records.push(
            serde_json::json!({"name":"Report","interpreter":"sh","script":script,
            "cwd":cwd,"tags":"legacy,ci:nightly","description":"","args":["debug build"]}),
        );
    }
    fs::write(store.0.join("entries.json"), serde_json::to_vec(&records)?)?;
    let mut entries = store.read()?;
    assert_eq!(search(&entries, "ci:nightly"), [0, 1]);
    let before = entries[1].preview();
    entries[1].project = "Compiler".into();
    entries[1].project_color = "lilac".into();
    entries[1].tags = "build:mint,nightly:rose".into();
    entries[1].notes = "Run tests\nbefore tagging".into();
    store.update(None, |rows| {
        *rows = entries;
        Ok(())
    })?;
    let entries = store.read()?;
    assert_eq!(entries[1].project_color, "lilac");
    assert_eq!(entries[1].notes, "Run tests\nbefore tagging");
    assert_eq!(
        labels(&entries[1].tags).collect::<Vec<_>>(),
        [("build", Some("mint")), ("nightly", Some("rose"))]
    );
    assert_eq!(search(&entries, "cmplr nightly tagging"), [1]);
    assert_eq!(entries[1].preview(), before);
    #[cfg(unix)]
    for (e, expected) in entries.iter().zip(["west", "east"]) {
        let out = e.command()?.output()?;
        assert_eq!(
            String::from_utf8(out.stdout)?,
            format!("{expected} argc=1 first=debug build")
        );
    }
    Ok(())
}

#[test]
fn project_edits_are_scoped_to_cwd_and_moving_inherits_destination() -> Result<()> {
    let make = |folder: &str, name: &str| entry(Path::new("/tool"), Path::new(folder), name);
    let mut rows = Vec::new();
    let mut a = make("/a/shared", "Report");
    a.project = "North".into();
    a.project_color = "rose".into();
    a.save(&mut rows, None)?;
    make("/a/shared", "Export").save(&mut rows, None)?;
    make("/b/shared", "Report").save(&mut rows, None)?;
    assert_eq!(rows[1].project, "North");
    let mut b = make("/b/shared", "Report");
    b.project = "South".into();
    b.project_color = "mint".into();
    b.save(&mut rows, Some(2))?;
    let mut rename = make("/a/shared", "Report");
    rename.project = "West".into();
    rename.project_color = "sky".into();
    rename.save(&mut rows, Some(0))?;
    assert_eq!(rows[1].project, "West");
    assert_eq!(rows[1].project_color, "sky");
    let mut moved = make("/b/shared", "Export");
    moved.project = "West".into();
    moved.project_color = "sky".into();
    moved.save(&mut rows, Some(1))?;
    assert_eq!(rows[1].project, "South");
    assert_eq!(rows[2].project_color, "mint");
    assert_eq!(rows[0].project, "West");
    let before = rows.clone();
    assert!(
        make("/b/shared", "Report")
            .save(&mut rows, Some(1))
            .is_err()
    );
    assert_eq!(rows, before);
    Ok(())
}

#[test]
fn ids_are_stable_for_metadata_and_change_with_execution_identity() -> Result<()> {
    let tmp = tempdir()?;
    let script = tmp.path().join("分析.sh");
    let cwd = tmp.path().join("项目");
    fs::create_dir(&cwd)?;
    fs::write(&script, "")?;

    let store = Store(tmp.path().join("library"));
    let mut saved = entry(&script, &cwd, "月次報告").prepare()?;
    saved.args = vec!["--期間".into(), "六月".into()];
    let id = saved.id();
    assert_eq!(id.len(), 32);
    assert!(
        id.bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );

    let record = saved.record();
    assert_eq!(record["id"].as_str(), Some(id.as_str()));
    assert_eq!(record["name"], "月次報告");
    let command = saved.preview();
    assert_eq!(record["command"].as_str(), Some(command.as_str()));
    assert!(record.get("args").is_some());
    assert!(record.get("entry").is_none());

    store.update(None, |entries| saved.clone().save(entries, None))?;
    assert_eq!(store.get(&id)?, saved);
    assert_eq!(store.note(&id, "初回", false)?.id(), id);
    let updated = store.note(&id, "追記", true)?;
    assert_eq!(updated.notes, "初回\n追記");
    assert_eq!(updated.id(), id);

    let mut changed = saved.clone();
    changed.name.push('!');
    assert_ne!(changed.id(), id);
    changed = saved.clone();
    changed.cwd.push_str("-other");
    assert_ne!(changed.id(), id);
    changed = saved.clone();
    changed.script.push_str("-other");
    assert_ne!(changed.id(), id);
    changed = saved.clone();
    changed.interpreter.push_str("-other");
    assert_ne!(changed.id(), id);
    changed = saved.clone();
    changed.args.push("別の引数".into());
    assert_ne!(changed.id(), id);

    assert!(store.note(&id, "not\0plain", false).is_err());
    assert_eq!(store.get(&id)?.notes, "初回\n追記");
    assert!(store.get(&"0".repeat(32)).is_err());
    Ok(())
}

#[test]
fn save_deduplicates_only_exact_execution_identity() -> Result<()> {
    let script = Path::new("/tool");
    let mut entries = Vec::new();
    let base = entry(script, Path::new("/one"), "same");
    base.clone().save(&mut entries, None)?;
    assert_eq!(base.save(&mut entries, None)?, 0);

    let other = entry(script, Path::new("/two"), "same");
    other.save(&mut entries, None)?;
    let other_name = entry(script, Path::new("/one"), "different");
    other_name.save(&mut entries, None)?;
    let mut other_args = entry(script, Path::new("/one"), "same");
    other_args.args.push("literal".into());
    other_args.save(&mut entries, None)?;

    assert_eq!(entries.len(), 4);
    assert!(entries.iter().any(|item| item.cwd == "/two"));
    assert!(entries.iter().any(|item| item.name == "different"));
    assert!(
        entries
            .iter()
            .any(|item| item.args.first().is_some_and(|arg| arg == "literal"))
    );
    Ok(())
}

#[test]
fn duplicate_persistence_fails_without_replacing_the_library() -> Result<()> {
    let tmp = tempdir()?;
    let store = Store(tmp.path().into());
    let script = tmp.path().join("script");
    fs::write(&script, "")?;
    let saved = entry(&script, tmp.path(), "same").prepare()?;
    store.update(None, |entries| saved.clone().save(entries, None))?;
    let path = tmp.path().join("entries.json");
    let before = fs::read(&path)?;

    let result = store.update(None, |entries| {
        entries.push(saved);
        Ok(())
    });
    assert!(result.is_err());
    assert_eq!(fs::read(path)?, before);
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_paths_and_registry_are_writable() -> Result<()> {
    let tmp = tempdir()?;
    let script = tmp.path().join("report.ps1");
    let cwd = tmp.path().join("项目");
    fs::create_dir(&cwd)?;
    fs::write(&script, "Write-Output 'ok'")?;

    let interpreter = env::current_exe()?;
    let mut saved = entry(&script, &cwd, "Windows report");
    saved.interpreter = interpreter.to_string_lossy().into_owned();
    let saved = saved.prepare()?;
    assert!(Path::new(&saved.script).is_absolute());
    assert!(Path::new(&saved.cwd).is_absolute());
    assert!(Path::new(&saved.interpreter).is_absolute());

    let store = Store(tmp.path().join("lacish"));
    store.update(None, |entries| saved.clone().save(entries, None))?;
    assert_eq!(store.get(&saved.id())?, saved);
    assert_eq!(store.note(&saved.id(), "written", false)?.notes, "written");
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .open(store.0.join("library.lock"))?;
    drop(lock);
    Ok(())
}
