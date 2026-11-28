//! Runs the built `exemplar` binary on throwaway projects.

use std::fs;
use std::process::Command;

fn run(name: &str, spec: Option<&str>, args: &[&str]) -> (i32, String) {
    run_with(name, "", spec, args)
}

fn run_with(name: &str, config: &str, spec: Option<&str>, args: &[&str]) -> (i32, String) {
    let root = std::env::temp_dir().join(format!("exemplar-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("specs")).unwrap();
    fs::write(root.join("exemplar.toml"), format!("{config}[[layer]]\nname = \"api\"\ntests = [\"t/*.ts\"]\n")).unwrap();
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
fn untyped_outcome_warns_unless_required() {
    let spec = "Feature: A\n  Prefix: AAA\n\n  Rule: R1 A booking waits\n    @AAA-ONE-001 @api\n    Example: One\n      Given 1 booking\n      Then the booking is pending\n";
    let (code, out) = run("untyped", Some(spec), &["lint"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("warning W002") && out.contains("`the booking is \"pending\"`"), "{out}");
    let (code, out) = run_with("untypedreq", "require_typed_outcomes = true\n", Some(spec), &["lint"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("error E014"), "{out}");
    let (code, out) = run_with("untypedgate", "require_typed_outcomes = true\n", Some(spec), &["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("E014"), "{out}");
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

// ---- Seal integrity: each attack fails the gate, the tester's way through passes ----

const SEAL_CONFIG: &str = "require_seal = true\nrequire_red = true\n\n[[layer]]\nname = \"api\"\ntests = [\"t/*.ts\"]\n\n[results]\njunit = [\"reports/*.xml\"]\n";

const SEAL_SPEC: &str = "Feature: Shop\n  Prefix: SHOP\n\n  Rule: R1 A cart total is the sum of its prices\n    @SHOP-TOTAL-001 @api\n    Example: One item\n      Given a cart with one $6 item\n      Then the total is $6.00\n\n  Rule: R2 A quote is free\n    @SHOP-QUOTE-001 @api\n    Example: Ask for a quote\n      Given a cart with one $6 item\n      Then the quote costs $0.00\n";

/// A project that persists across commands: SHOP-TOTAL-001 in t/a.ts, SHOP-QUOTE-001 in t/b.ts.
struct Project(std::path::PathBuf);

impl Project {
    fn new(name: &str) -> Project {
        let root = std::env::temp_dir().join(format!("exemplar-cli-seal-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in ["specs", "t", "reports"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("exemplar.toml"), SEAL_CONFIG).unwrap();
        fs::write(root.join("specs/shop.feature"), SEAL_SPEC).unwrap();
        fs::write(root.join("t/a.ts"), "scenario(SHOP_TOTAL_001, 'pin', (t) => t.check(line.split(': ')));\n").unwrap();
        fs::write(root.join("t/b.ts"), "scenario(SHOP_QUOTE_001, 'pin', (t) => t.check('not found'));\n").unwrap();
        Project(root)
    }

    fn exe(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_exemplar")).arg("--root").arg(&self.0).args(args).output().unwrap();
        (out.status.code().unwrap(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    fn hash(&self, id: &str) -> String {
        let (_, out) = self.exe(&["show", id]);
        let at = out.find(&format!("{id}@")).unwrap_or_else(|| panic!("{out}")) + id.len() + 1;
        out[at..at + 4].to_string()
    }

    /// JUnit for every example the spec still has and whose file exists, all failing (red run) or all passing.
    fn results(&self, failing: bool) {
        let body = if failing { r#"<failure message="not implemented"/>"# } else { "" };
        let spec = fs::read_to_string(self.0.join("specs/shop.feature")).unwrap();
        let mut xml = String::from("<testsuite>");
        for (id, file) in [("SHOP-TOTAL-001", "t/a.ts"), ("SHOP-QUOTE-001", "t/b.ts")] {
            if spec.contains(id) && self.0.join(file).exists() {
                xml += &format!(r#"<testcase classname="{file}" name="{id}@{}: x">{body}</testcase>"#, self.hash(id));
            }
        }
        fs::write(self.0.join("reports/junit.xml"), xml + "</testsuite>").unwrap();
    }

    /// The tester's red run and seal, then the coder's implementation passing.
    fn sealed(name: &str) -> Project {
        let p = Project::new(name);
        p.results(true);
        let (code, out) = p.exe(&["seal", "t/a.ts", "t/b.ts"]);
        assert_eq!(code, 0, "{out}");
        p.results(false);
        let (code, out) = p.exe(&["gate"]);
        assert_eq!(code, 0, "{out}");
        p
    }
}

#[test]
fn seal_writes_a_version_2_manifest_with_full_example_hashes() {
    let p = Project::sealed("format");
    let m: serde_json::Value = serde_json::from_str(&fs::read_to_string(p.0.join("exemplar.seals.json")).unwrap()).unwrap();
    assert_eq!(m["version"], 2);
    let full = m["files"]["t/a.ts"]["examples"]["SHOP-TOTAL-001"].as_str().unwrap();
    assert_eq!(full.len(), 64);
    assert!(full.starts_with(&p.hash("SHOP-TOTAL-001")));
}

#[test]
fn a_spec_reworded_to_keep_its_pin_fails_the_gate() {
    let p = Project::sealed("collision");
    let pin = p.hash("SHOP-TOTAL-001");
    // The coder bends the expected value to a bug and rewords the title until the 16-bit pin matches again.
    let bent = SEAL_SPEC.replace("the total is $6.00", "the total is $7.00");
    let parsed = exemplar_core::parse::parse("specs/shop.feature", &bent).unwrap();
    let rule = &parsed.feature.rules[0];
    let mut ex = rule.examples[0].clone();
    let n = (0..5_000_000)
        .find(|n| {
            ex.title = format!("One item, take {n}");
            exemplar_core::hash::example_hash(rule, &ex) == pin
        })
        .expect("no collision found");
    fs::write(p.0.join("specs/shop.feature"), bent.replace("Example: One item\n", &format!("Example: One item, take {n}\n"))).unwrap();
    assert_eq!(p.hash("SHOP-TOTAL-001"), pin);
    let (code, out) = p.exe(&["lint"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = p.exe(&["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("SHOP-TOTAL-001@") && out.contains("stale") && out.contains("though the pin"), "{out}");

    // The tester reviews the test against the new text, runs it red and re-seals: it passes again.
    p.results(true);
    let (code, out) = p.exe(&["seal", "t/a.ts"]);
    assert_eq!(code, 0, "{out}");
    p.results(false);
    let (code, out) = p.exe(&["gate"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn whitespace_edits_to_a_sealed_file_fail_the_gate() {
    let p = Project::sealed("whitespace");
    let a = fs::read_to_string(p.0.join("t/a.ts")).unwrap();
    let b = fs::read_to_string(p.0.join("t/b.ts")).unwrap();
    for (file, original, edited) in [
        ("t/a.ts", &a, a.replace("split(': ')", "split(':')")),
        ("t/b.ts", &b, b.replace("'not found'", "'notfound'")),
        ("t/b.ts", &b, b.replace("=> t.check", "=>\n  t.check")),
    ] {
        fs::write(p.0.join(file), &edited).unwrap();
        let (code, out) = p.exe(&["gate"]);
        assert_eq!(code, 1, "{edited}\n{out}");
        assert!(out.contains("modified"), "{out}");
        fs::write(p.0.join(file), original).unwrap();
    }
    // CRLF line endings are the same file.
    fs::write(p.0.join("t/a.ts"), a.replace('\n', "\r\n")).unwrap();
    let (code, out) = p.exe(&["gate"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn a_deleted_example_and_test_file_fail_the_gate_until_the_tester_removes_the_seal() {
    let p = Project::sealed("removed");
    // The coder deletes Rule R2 with its example, and the example's test file.
    fs::write(p.0.join("specs/shop.feature"), &SEAL_SPEC[..SEAL_SPEC.find("\n  Rule: R2").unwrap() + 1]).unwrap();
    fs::remove_file(p.0.join("t/b.ts")).unwrap();
    p.results(false);
    assert_eq!(p.exe(&["lint"]).0, 0);
    let (code, out) = p.exe(&["gate"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("t/b.ts is sealed but no longer exists") && out.contains("exemplar seal --remove t/b.ts"), "{out}");

    // The tester accepts the removal with a manifest change.
    let (code, out) = p.exe(&["seal", "--remove", "t/b.ts"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("removed t/b.ts"), "{out}");
    let (code, out) = p.exe(&["gate"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = p.exe(&["seal", "--remove", "t/b.ts"]);
    assert_ne!(code, 0, "{out}");
}

#[test]
fn a_version_1_manifest_is_an_error_until_re_sealed() {
    let p = Project::new("v1");
    fs::write(p.0.join("exemplar.seals.json"), r#"{"version": 1, "files": {}}"#).unwrap();
    p.results(false);
    let (code, out) = p.exe(&["gate"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("version 1") && out.contains("exemplar seal"), "{out}");
    p.results(true);
    let (code, out) = p.exe(&["seal", "t/a.ts", "t/b.ts"]);
    assert_eq!(code, 0, "{out}");
    p.results(false);
    let (code, out) = p.exe(&["gate"]);
    assert_eq!(code, 0, "{out}");
}
