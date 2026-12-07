//! Execução de comandos externos: sempre com `Command` e argumentos, nunca
//! montando uma string de shell.

use std::process::{Command, Output};

pub(crate) fn output(program: &str, args: &[&str]) -> anyhow::Result<Output> {
    Command::new(program)
        .args(args)
        .output()
        .map_err(|err| anyhow::anyhow!("falha ao executar {program}: {err}"))
}

pub(crate) fn run(program: &str, args: &[&str]) -> anyhow::Result<String> {
    let out = output(program, args)?;
    if !out.status.success() {
        return Err(failure(&out));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// stdout + stderr, para comandos cujo diagnóstico sai no stderr (docker logs).
pub(crate) fn run_combined(program: &str, args: &[&str]) -> anyhow::Result<String> {
    let out = output(program, args)?;
    if !out.status.success() {
        return Err(failure(&out));
    }
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(text)
}

/// Aviso na área de notificação do desktop; some sem `notify-send`.
pub(crate) fn notify(title: &str, body: String) {
    let title = title.to_string();
    std::thread::spawn(move || {
        let _ = run("notify-send", &["--app-name", "DevStation", &title, &body]);
    });
}

pub(crate) fn failure(out: &Output) -> anyhow::Error {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let message = if stderr.is_empty() { stdout } else { stderr };
    anyhow::anyhow!("{message}")
}
