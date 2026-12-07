//! Tarefas que um projeto sabe rodar: receitas do just, scripts do
//! package.json, alvos do Makefile e comandos do cargo.

use std::path::Path;

use crate::proc;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Task {
    pub(crate) group: &'static str,
    pub(crate) label: String,
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
}

impl Task {
    fn new(group: &'static str, label: &str, program: &str, args: &[&str]) -> Self {
        Self {
            group,
            label: label.to_string(),
            program: program.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
        }
    }
}

pub(crate) fn discover(dir: &Path) -> Vec<Task> {
    let mut tasks = Vec::new();

    if let Some(file) = ["justfile", "Justfile", ".justfile"]
        .iter()
        .map(|name| dir.join(name))
        .find(|file| file.is_file())
    {
        let file = file.display().to_string();
        if let Ok(raw) = proc::run("just", &["--justfile", &file, "--summary"]) {
            for recipe in raw.split_whitespace() {
                tasks.push(Task::new(
                    "just",
                    recipe,
                    "just",
                    &["--justfile", &file, recipe],
                ));
            }
        }
    }

    if let Ok(raw) = std::fs::read_to_string(dir.join("package.json")) {
        let runner = node_runner(dir);
        for script in npm_scripts(&raw) {
            tasks.push(Task::new("npm", &script, runner, &["run", &script]));
        }
    }

    for name in ["Makefile", "makefile", "GNUmakefile"] {
        if let Ok(raw) = std::fs::read_to_string(dir.join(name)) {
            for target in make_targets(&raw) {
                tasks.push(Task::new("make", &target, "make", &[&target]));
            }
            break;
        }
    }

    if dir.join("Cargo.toml").is_file() {
        for (label, args) in [
            ("build", &["build"][..]),
            ("run", &["run"]),
            ("test", &["test"]),
            ("clippy", &["clippy", "--all-targets"]),
            ("fmt", &["fmt"]),
        ] {
            tasks.push(Task::new("cargo", label, "cargo", args));
        }
    }
    tasks
}

/// pnpm, yarn ou bun quando o lockfile deles está lá; senão npm.
fn node_runner(dir: &Path) -> &'static str {
    if dir.join("pnpm-lock.yaml").is_file() {
        "pnpm"
    } else if dir.join("yarn.lock").is_file() {
        "yarn"
    } else if dir.join("bun.lockb").is_file() || dir.join("bun.lock").is_file() {
        "bun"
    } else {
        "npm"
    }
}

fn npm_scripts(raw: &str) -> Vec<String> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    json.get("scripts")
        .and_then(|s| s.as_object())
        .map(|scripts| scripts.keys().cloned().collect())
        .unwrap_or_default()
}

/// Alvos simples (`nome:` no começo da linha), sem variáveis, padrões nem `.ESPECIAIS`.
fn make_targets(raw: &str) -> Vec<String> {
    let mut targets: Vec<String> = Vec::new();
    for line in raw.lines() {
        let Some((head, rest)) = line.split_once(':') else {
            continue;
        };
        if rest.starts_with('=') || head.starts_with(['.', '\t', ' ', '#']) {
            continue;
        }
        for name in head.split_whitespace() {
            let ok = name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/'));
            if ok && !targets.iter().any(|t| t == name) {
                targets.push(name.to_string());
            }
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_make_targets() {
        let raw = "CC := gcc\nall: build\n.PHONY: all\nbuild test: deps\n\techo x: y\n%.o: %.c\n";
        assert_eq!(make_targets(raw), vec!["all", "build", "test"]);
    }

    #[test]
    fn parses_npm_scripts() {
        let raw = r#"{"scripts":{"dev":"vite","build":"vite build"}}"#;
        let mut scripts = npm_scripts(raw);
        scripts.sort();
        assert_eq!(scripts, vec!["build", "dev"]);
        assert!(npm_scripts("{").is_empty());
    }
}
