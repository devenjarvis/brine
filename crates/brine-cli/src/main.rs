use clap::{Parser, Subcommand};
use brine_core::{
    checklist, config::Config, fmt, gate, gen_go, gen_rust, gen_ts, lint, load_specs, model::Spec, resolve, results, scaffold, seal,
};
use std::path::PathBuf;
use std::process::ExitCode;

/// Strict behavior specs (rules + examples) that compile to tests.
#[derive(Parser)]
#[command(name = "brine", version)]
struct Cli {
    /// Project root (holds brine.toml). Defaults to the current directory.
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,
    /// Machine-readable output.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check every spec: IDs, layers, placeholders, hedging words, rules nobody checks.
    Lint,
    /// Give new examples their IDs and align tables (in place). --check fails instead of writing.
    Fmt {
        #[arg(long)]
        check: bool,
    },
    /// The tester's grounding: rules first, then examples, for an ID or ID prefix.
    Checklist { filter: Option<String> },
    /// Print the rules, or one example, without the rest.
    Show {
        filter: Option<String>,
        #[arg(long)]
        rules: bool,
    },
    /// Generate typed modules for an SDK (`ts`, `rust` or `go`). --check fails if any is out of date.
    Gen {
        lang: String,
        #[arg(long)]
        check: bool,
    },
    /// A test skeleton for one example, using the SDK (Rust for a `.rs` --out, Go for `.go`, else TypeScript).
    Scaffold {
        id: String,
        /// Where the test will live (root-relative); used for the import or include path.
        #[arg(long)]
        out: String,
        /// Append to --out instead of printing (adds imports when the file is new).
        #[arg(long)]
        write: bool,
    },
    /// Record finished test files in brine.seals.json, with proof each case was red.
    Seal {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Seal files whose cases pass (or have no result) too; recorded as `green`.
        #[arg(long, conflicts_with = "remove")]
        allow_green: bool,
        /// Drop these files from the manifest instead (they need not exist).
        #[arg(long)]
        remove: bool,
    },
    /// Run a test command as a new run: a fresh results directory and run ID for the SDKs
    /// (BRINE_RESULTS_DIR, BRINE_RUN_ID), recorded as the latest run when it exits.
    Run {
        /// The command and its arguments, after `--`: `brine run -- cargo test`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true, value_name = "COMMAND")]
        command: Vec<String>,
    },
    /// Every example passes, current and sealed, at every layer it names.
    Gate {
        /// Also write the report as JSON here.
        #[arg(long)]
        report: Option<PathBuf>,
        /// Seal manifest to check against (default: brine.seals.json under the root).
        #[arg(long)]
        seals: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("brine: {e}");
            ExitCode::from(2)
        }
    }
}

fn specs(cfg: &Config) -> Result<Vec<Spec>, String> {
    load_specs(cfg).map_err(|errs| errs.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n"))
}

fn all_resolved(specs: &[Spec]) -> Vec<resolve::Resolved> {
    specs.iter().flat_map(resolve::resolve).collect()
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    let cfg = Config::load(&cli.root)?;
    match cli.cmd {
        Cmd::Lint => {
            let specs = specs(&cfg)?;
            let findings = lint::lint_with(&specs, &cfg.layer_names(), cfg.lint_options());
            let errors = findings.iter().filter(|f| f.severity == lint::Severity::Error).count();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&findings).unwrap());
            } else {
                for f in &findings {
                    println!("{f}");
                }
                let n: usize = specs.iter().map(|s| s.feature.rules.iter().map(|r| r.examples.len()).sum::<usize>()).sum();
                println!("{} spec(s), {n} example(s): {errors} error(s), {} warning(s)", specs.len(), findings.len() - errors);
            }
            Ok(if errors > 0 { ExitCode::FAILURE } else { ExitCode::SUCCESS })
        }
        Cmd::Fmt { check } => {
            let mut changed = vec![];
            for path in cfg.find(&cfg.specs) {
                let rel = cfg.rel(&path);
                let src = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                let r = fmt::format(&rel, &src).map_err(|e| e.to_string())?;
                for (line, id) in &r.assigned {
                    println!("{rel}:{line}: assigned {id}");
                }
                if r.output != src {
                    changed.push(rel.clone());
                    if !check {
                        std::fs::write(&path, &r.output).map_err(|e| e.to_string())?;
                    }
                }
            }
            if check && !changed.is_empty() {
                println!("not formatted: {}", changed.join(", "));
                return Ok(ExitCode::FAILURE);
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Checklist { filter } => {
            let filter = filter.unwrap_or_default();
            for s in specs(&cfg)? {
                let resolved = resolve::resolve(&s);
                if resolved.iter().any(|r| filter.is_empty() || r.id.starts_with(&filter)) {
                    println!("{}", checklist::checklist(&s, &resolved, &filter));
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Show { filter, rules } => {
            let filter = filter.unwrap_or_default();
            for s in specs(&cfg)? {
                if rules {
                    println!("{} ({}): {}", s.feature.prefix, s.path, s.feature.title);
                    for r in &s.feature.rules {
                        println!("  {}: {}", r.id, r.text);
                    }
                    continue;
                }
                for r in resolve::resolve(&s).iter().filter(|r| filter.is_empty() || r.id.starts_with(&filter)) {
                    if cli.json {
                        println!("{}", serde_json::to_string_pretty(r).unwrap());
                    } else {
                        println!("{}@{} [{}] {} (rule {})", r.id, r.hash, r.layers.join(", "), r.title, r.rule_id);
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Gen { lang, check } => {
            if !["ts", "rust", "go"].contains(&lang.as_str()) {
                return Err(format!("unknown language `{lang}` (supported: ts, rust, go)"));
            }
            let mut stale = vec![];
            for s in specs(&cfg)? {
                let resolved = resolve::resolve(&s);
                let (out_rel, code) = match lang.as_str() {
                    "rust" => (gen_rust::module_path(&s.path), gen_rust::generate(&s.path, &s.feature.prefix, &resolved)),
                    "go" => (
                        gen_go::module_path(&s.path),
                        gen_go::generate(&s.path, &gen_go::package_name(&s.path), &s.feature.prefix, &resolved),
                    ),
                    _ => (gen_ts::module_path(&s.path), gen_ts::generate(&s.path, &resolved)),
                };
                let out = cfg.root.join(&out_rel);
                let current = std::fs::read_to_string(&out).unwrap_or_default();
                if current != code {
                    stale.push(out_rel.clone());
                    if !check {
                        std::fs::write(&out, &code).map_err(|e| e.to_string())?;
                        println!("wrote {out_rel}");
                    }
                }
            }
            if check && !stale.is_empty() {
                println!("out of date (run `brine gen {lang}`): {}", stale.join(", "));
                return Ok(ExitCode::FAILURE);
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Scaffold { id, out, write } => {
            let all = all_resolved(&specs(&cfg)?);
            let r = all.iter().find(|r| r.id == id).ok_or_else(|| format!("no example {id}"))?;
            let path = cfg.root.join(&out);
            let exists = path.exists();
            let with_imports = !exists || !write;
            let code = if out.ends_with(".go") {
                scaffold::scaffold_go(r, &out, with_imports, &go_context(&cfg.root, &out))
            } else {
                scaffold::scaffold(r, &out, with_imports)
            }?;
            if write {
                let mut content = std::fs::read_to_string(&path).unwrap_or_default();
                if !content.is_empty() && !content.ends_with("\n\n") {
                    content.push('\n');
                }
                content.push_str(&code);
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                std::fs::write(&path, content).map_err(|e| e.to_string())?;
                println!("{} {out}: {}@{}", if exists { "appended to" } else { "wrote" }, r.id, r.hash);
            } else {
                print!("{code}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Seal { files, allow_green, remove } => {
            let manifest = cfg.root.join(seal::MANIFEST_NAME);
            if remove {
                for path in seal::remove_files(&cfg, &files, &manifest)? {
                    println!("removed {path}");
                }
                return Ok(ExitCode::SUCCESS);
            }
            let all = all_resolved(&specs(&cfg)?);
            let out = seal::seal_files(&cfg, &all, &files, &manifest, allow_green)?;
            for w in &out.warnings {
                eprintln!("warn  {w}");
            }
            for (path, entry) in &out.sealed {
                println!("sealed {path}: {} red, {} green", entry.red.len(), entry.green.len());
            }
            for (path, cases) in &out.refused {
                eprintln!(
                    "refused {path}: these cases did not fail before sealing (passing, skipped, or no result): {}\n  \
                     A test that passes without the implementation proves nothing. Fix the test, or pass --allow-green \
                     if the example describes behaviour that already exists.",
                    cases.join(", ")
                );
            }
            Ok(if out.refused.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }
        Cmd::Run { command } => run_command(&cfg, &command),
        Cmd::Gate { report, seals } => {
            let specs = specs(&cfg)?;
            let all = all_resolved(&specs);
            let mut rep = gate::gate(&cfg, &all, seals.as_deref())?;
            rep.lint = lint::lint_with(&specs, &cfg.layer_names(), cfg.lint_options());
            if let Some(p) = report {
                gate::write_json(&rep, &p).map_err(|e| e.to_string())?;
            }
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&rep).unwrap());
            } else {
                print!("{}", gate::render(&rep));
            }
            Ok(if rep.passed() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
        }
    }
}

/// For a Go scaffold at `out` (root-relative): the nearest `go.mod` at or above its directory,
/// within the root, and the package the other Go files in its directory declare.
fn go_context(root: &std::path::Path, out: &str) -> scaffold::GoContext {
    let dir = out.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut ctx = scaffold::GoContext::default();
    let mut d = dir;
    loop {
        if let Ok(src) = std::fs::read_to_string(root.join(d).join("go.mod")) {
            let module = src.lines().find_map(|l| l.trim().strip_prefix("module ").map(|m| m.trim().trim_matches('"').to_string()));
            ctx.module = module.map(|m| (m, d.to_string()));
            break;
        }
        if d.is_empty() {
            break;
        }
        d = d.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    }
    // A test file shares its directory's package (or its `_test` external package).
    if let Ok(entries) = std::fs::read_dir(root.join(dir)) {
        let mut files: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "go")).collect();
        files.sort();
        ctx.package = files.iter().find_map(|f| {
            let src = std::fs::read_to_string(f).ok()?;
            let pkg = src.lines().find_map(|l| l.strip_prefix("package ").map(|p| p.split_whitespace().next().unwrap_or("").to_string()))?;
            Some(pkg.strip_suffix("_test").unwrap_or(&pkg).to_string())
        });
    }
    ctx
}

/// Runs kept under `<results dir>/runs`, newest first; older ones are removed.
const KEEP_RUNS: usize = 5;

fn run_command(cfg: &Config, command: &[String]) -> Result<ExitCode, String> {
    let dir = results::results_dir(cfg);
    let id = results::new_run_id();
    let run_rel = format!("{}/{id}", results::RUNS);
    let run_dir = dir.join(&run_rel);
    if run_dir.exists() {
        return Err(format!("{} already exists", run_dir.display()));
    }
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("{}: {e}", run_dir.display()))?;
    let run_dir = run_dir.canonicalize().map_err(|e| format!("{}: {e}", run_dir.display()))?;
    // The tree as the tests will see it; the gate compares it with the tree it checks.
    let tree = match brine_core::tree::scan(cfg) {
        Ok(t) => Some(t),
        Err(e) => {
            eprintln!("brine run: could not fingerprint the tree ({e}); the gate will not accept this run");
            None
        }
    };
    let started = results::now_ms();
    let status = std::process::Command::new(&command[0])
        .args(&command[1..])
        .env("BRINE_RESULTS_DIR", &run_dir)
        .env("BRINE_RUN_ID", &id)
        .status()
        .map_err(|e| format!("could not run `{}`: {e}", command[0]))?;
    let manifest = results::RunManifest {
        version: results::RUN_VERSION,
        run: id.clone(),
        dir: run_rel,
        command: command.to_vec(),
        started,
        finished: results::now_ms(),
        exit_code: status.code(),
        tree: tree.as_ref().map(|t| t.fingerprint()),
    };
    // Saved after the command, so the SDKs see an empty directory.
    if let Some(t) = &tree {
        brine_core::tree::save(&run_dir, t)?;
    }
    if let (Some(before), Ok(after)) = (&tree, brine_core::tree::scan(cfg)) {
        let changed = before.changed(&after);
        if !changed.is_empty() {
            eprintln!(
                "brine run {id}: warn: {} file(s) changed while the tests ran ({}); the gate will not accept this run",
                changed.len(),
                changed.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            );
        }
    }
    let json = serde_json::to_string_pretty(&manifest).unwrap() + "\n";
    let latest = dir.join(results::LATEST);
    results::write_atomic(&latest, &json).map_err(|e| format!("{}: {e}", latest.display()))?;
    prune_runs(&dir.join(results::RUNS), &id);
    let cases = std::fs::read_dir(&run_dir)
        .map(|d| d.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "jsonl")).count())
        .unwrap_or(0);
    eprintln!("brine run {id}: {cases} results file(s) in {}/{}", cfg.results.dir, manifest.dir);
    Ok(match status.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(c) => ExitCode::from(u8::try_from(c).unwrap_or(1)),
        None => ExitCode::FAILURE,
    })
}

/// Remove all but the newest `KEEP_RUNS` run directories (IDs sort by time); never `current`.
fn prune_runs(runs: &std::path::Path, current: &str) {
    let Ok(entries) = std::fs::read_dir(runs) else { return };
    let mut ids: Vec<String> =
        entries.filter_map(Result::ok).filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    ids.sort_by(|a, b| b.cmp(a));
    for old in ids.iter().skip(KEEP_RUNS).filter(|i| *i != current) {
        let _ = std::fs::remove_dir_all(runs.join(old));
    }
}
