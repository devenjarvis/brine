//! Runs the built `exemplar` binary on throwaway projects.

use std::fs;
use std::process::Command;

fn run(name: &str, spec: Option<&str>, args: &[&str]) -> (i32, String) {
    let root = std::env::temp_dir().join(format!("exemplar-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("specs")).unwrap();
    fs::write(root.join("exemplar.toml"), "[[layer]]\nname = \"api\"\ntests = [\"t/*.ts\"]\n").unwrap();
    if let Some(s) = spec {
        fs::write(root.join("specs/a.feature"), s).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_exemplar")).arg("--root").arg(&root).args(args).output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap(), text)
}

#[test]
fn gate_fails_with_no_specs() {
    let (code, out) = run("nospecs", None, &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no examples") && out.contains("specs/**/*.feature"), "{out}");
}

#[test]
fn gate_fails_on_lint_error_and_shows_it() {
    // An example with no layer tag: lint error, and no gate row for it.
    let spec = "Feature: A\n  Prefix: AAA\n\n  Rule: R1 Things add up\n    @AAA-ONE-001\n    Example: One\n      Given 1\n      Then 1\n";
    let (code, out) = run("lint", Some(spec), &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("a.feature"), "{out}");
    let (code, json) = run("lintjson", Some(spec), &["gate", "--json"]);
    assert_eq!(code, 1);
    assert!(json.contains("\"lint\"") && json.contains("\"error\""), "{json}");
}

#[test]
fn bad_config_is_an_error() {
    let root = std::env::temp_dir().join(format!("exemplar-cli-cfg-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("exemplar.toml"), "require_seals = true\n").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_exemplar")).arg("--root").arg(&root).arg("gate").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("require_seals"));
}

#[test]
fn run_gives_each_run_a_fresh_directory_and_records_the_latest() {
    let root = std::env::temp_dir().join(format!("exemplar-cli-run-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("exemplar.toml"), "").unwrap();
    let run = |script: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_exemplar"))
            .arg("--root")
            .arg(&root)
            .args(["run", "--", "sh", "-c", script])
            .env_remove("EXEMPLAR_RESULTS_DIR")
            .env_remove("EXEMPLAR_RUN_ID")
            .output()
            .unwrap();
        let latest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(root.join(".exemplar/results/latest.json")).unwrap()).unwrap();
        (out.status.code().unwrap(), latest, String::from_utf8_lossy(&out.stdout).into_owned())
    };
    // The child sees the run's directory and ID; a failing command still records the run (seal needs red runs).
    let (code, latest, stdout) = run("echo \"$EXEMPLAR_RESULTS_DIR|$EXEMPLAR_RUN_ID\"; echo '{}' > \"$EXEMPLAR_RESULTS_DIR/x.jsonl\"; exit 3");
    assert_eq!(code, 3);
    let id = latest["run"].as_str().unwrap().to_string();
    assert_eq!(latest["dir"], format!("runs/{id}"));
    assert_eq!(latest["exit_code"], 3);
    assert_eq!(latest["command"][0], "sh");
    let (dir, env_id) = stdout.trim().split_once('|').unwrap();
    assert_eq!(env_id, id);
    assert!(std::path::Path::new(dir).is_absolute() && dir.ends_with(&format!(".exemplar/results/runs/{id}")), "{dir}");
    assert!(root.join(".exemplar/results/runs").join(&id).join("x.jsonl").is_file());

    // The next run starts empty, and only a few old runs are kept.
    for _ in 0..6 {
        let (code, latest, _) = run("ls \"$EXEMPLAR_RESULTS_DIR\" | wc -l | grep -qx 0");
        assert_eq!(code, 0);
        assert_ne!(latest["run"].as_str().unwrap(), id);
    }
    assert_eq!(fs::read_dir(root.join(".exemplar/results/runs")).unwrap().count(), 5);
    assert!(!root.join(".exemplar/results/runs").join(&id).exists());
}

#[test]
fn gate_checks_the_latest_runs_exit_code_and_tree() {
    let root = std::env::temp_dir().join(format!("exemplar-cli-runtree-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("exemplar.toml"), "").unwrap();
    fs::write(root.join("lib.txt"), "good").unwrap();
    let exemplar = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_exemplar"))
            .arg("--root")
            .arg(&root)
            .args(args)
            .env_remove("EXEMPLAR_RESULTS_DIR")
            .env_remove("EXEMPLAR_RUN_ID")
            .output()
            .unwrap();
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    };
    // (The gate fails here anyway, with no specs: these are its run checks.)
    exemplar(&["run", "--", "sh", "-c", "exit 101"]);
    let out = exemplar(&["gate"]);
    assert!(out.contains("exited with code 101"), "{out}");

    exemplar(&["run", "--", "true"]);
    let latest: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join(".exemplar/results/latest.json")).unwrap()).unwrap();
    assert_eq!(latest["version"], 2);
    assert_eq!(latest["tree"]["source"], "files");
    assert_eq!(latest["tree"]["files"], 2);
    assert_eq!(latest["tree"]["sha256"].as_str().unwrap().len(), 64);
    let run_dir = root.join(".exemplar/results").join(latest["dir"].as_str().unwrap());
    assert!(run_dir.join("tree.json").is_file());
    let out = exemplar(&["gate"]);
    assert!(!out.contains("exited with code") && !out.contains("tree changed"), "{out}");

    // Change the implementation after the run, and gate without running again.
    fs::write(root.join("lib.txt"), "buggy").unwrap();
    let out = exemplar(&["gate"]);
    assert!(out.contains("the tree changed since the latest run") && out.contains(": lib.txt;"), "{out}");

    // A command that changes the tree while it runs is warned about.
    let lib = root.join("lib.txt");
    let out = exemplar(&["run", "--", "sh", "-c", &format!("echo x > '{}'", lib.display())]);
    assert!(out.contains("1 file(s) changed while the tests ran (lib.txt)"), "{out}");
}
