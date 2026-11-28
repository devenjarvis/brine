use clap::{Parser, Subcommand};
use exemplar_core::{
    checklist, config::Config, fmt, gate, gen_ts, lint, load_specs, model::Spec, resolve, scaffold, seal,
};
use std::path::PathBuf;
use std::process::ExitCode;

/// Strict behavior specs (rules + examples) that compile to tests.
#[derive(Parser)]
#[command(name = "exemplar", version)]
struct Cli {
    /// Project root (holds exemplar.toml). Defaults to the current directory.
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
    /// Generate typed modules for an SDK (`ts`). --check fails if any is out of date.
    Gen {
        lang: String,
        #[arg(long)]
        check: bool,
    },
    /// A test skeleton for one example, using the SDK.
    Scaffold {
        id: String,
        /// Where the test will live (root-relative); used for the import path.
        #[arg(long)]
        out: String,
        /// Append to --out instead of printing (adds imports when the file is new).
        #[arg(long)]
        write: bool,
    },
    /// Seal finished test files so later edits show up in the gate.
    Seal { files: Vec<PathBuf> },
    /// Every example passes, current and sealed, at every layer it names.
    Gate {
        /// Also write the report as JSON here.
        #[arg(long)]
        report: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("exemplar: {e}");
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
            let findings = lint::lint(&specs, &cfg.layer_names());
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
            if lang != "ts" {
                return Err(format!("unknown language `{lang}` (supported: ts)"));
            }
            let mut stale = vec![];
            for s in specs(&cfg)? {
                let out_rel = gen_ts::module_path(&s.path);
                let code = gen_ts::generate(&s.path, &resolve::resolve(&s));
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
                println!("out of date (run `exemplar gen ts`): {}", stale.join(", "));
                return Ok(ExitCode::FAILURE);
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Scaffold { id, out, write } => {
            let all = all_resolved(&specs(&cfg)?);
            let r = all.iter().find(|r| r.id == id).ok_or_else(|| format!("no example {id}"))?;
            let path = cfg.root.join(&out);
            let exists = path.exists();
            let code = scaffold::scaffold(r, &out, !exists || !write)?;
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
        Cmd::Seal { files } => {
            for f in files {
                let p = if f.is_absolute() { f.clone() } else { cfg.root.join(&f) };
                let content = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                std::fs::write(&p, seal::seal(&content)).map_err(|e| e.to_string())?;
                println!("sealed {} ({})", f.display(), seal::digest(&content));
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Gate { report } => {
            let specs = specs(&cfg)?;
            let all = all_resolved(&specs);
            let mut rep = gate::gate(&cfg, &all)?;
            rep.lint = lint::lint(&specs, &cfg.layer_names());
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
