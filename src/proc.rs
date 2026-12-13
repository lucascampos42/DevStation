//! Execução de comandos externos: sempre com `Command` e argumentos, nunca
//! montando uma string de shell.

use std::process::{Child, Command, Output};

/// Comando que roda escondido: no Windows, cada um abriria um console na tela.
fn background(program: &str) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

pub(crate) fn output(program: &str, args: &[&str]) -> anyhow::Result<Output> {
    background(program)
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

/// Espera o programa aberto numa thread: sem isso ele vira processo zumbi ao
/// fechar, enquanto o DevStation continuar rodando.
pub(crate) fn reap(mut child: Child) {
    std::thread::spawn(move || child.wait());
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

/// Aviso na área de notificação do desktop. Sem suporte, não faz nada.
pub(crate) fn notify(title: &str, body: String) {
    let title = title.to_string();
    std::thread::spawn(move || {
        #[cfg(target_os = "linux")]
        {
            // Caminho absoluto: funciona mesmo sem o cache de ícones atualizado.
            let icon = crate::desktop::icon_path()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "devstation".to_string());
            let _ = run(
                "notify-send",
                // `--`: um título que começa com "-" não vira opção.
                &["--app-name", "DevStation", "-i", &icon, "--", &title, &body],
            );
        }
        #[cfg(windows)]
        {
            // Balão do Windows via PowerShell. Título e corpo vêm de fora (PRs do
            // GitHub) e vão por variável de ambiente: o que segue `-Command` é
            // executado como código.
            let script = "[void][Reflection.Assembly]::LoadWithPartialName('System.Windows.Forms');\
                $n=New-Object System.Windows.Forms.NotifyIcon;\
                $n.Icon=[System.Drawing.SystemIcons]::Information;$n.Visible=$true;\
                $n.ShowBalloonTip(8000,$env:DEVSTATION_TITLE,$env:DEVSTATION_BODY,'Info');Start-Sleep 9;$n.Dispose()";
            let _ = background("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
                .env("DEVSTATION_TITLE", title)
                .env("DEVSTATION_BODY", body)
                .output();
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        let _ = (title, body);
    });
}

/// O programa existe em alguma pasta do PATH?
pub(crate) fn on_path(program: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        dir.join(program).is_file()
            || (cfg!(windows) && dir.join(format!("{program}.exe")).is_file())
    })
}

/// Abre a pasta no editor configurado (`comando [args…]`).
pub(crate) fn open_in_editor(editor: &str, dir: &str) -> Result<String, String> {
    let mut parts = editor.split_whitespace();
    let program = parts.next().ok_or("Nenhum editor configurado")?;
    let args: Vec<&str> = parts.collect();
    // Editores de terminal precisam de uma janela de terminal.
    if matches!(program, "nvim" | "vim" | "hx" | "nano" | "micro") {
        let mut argv = vec![program.to_string()];
        argv.extend(args.iter().map(|a| a.to_string()));
        argv.push(".".to_string());
        return spawn_in_terminal(&argv, Some(dir));
    }
    Command::new(program)
        .args(&args)
        .arg(dir)
        .spawn()
        .map(|child| {
            reap(child);
            format!("Abrindo no {program}")
        })
        .map_err(|err| format!("Falha ao abrir {program}: {err}"))
}

/// Abre um arquivo na linha indicada, conforme o editor escolhido.
pub(crate) fn open_at(editor: &str, file: &str, line: u32) -> Result<String, String> {
    let mut parts = editor.split_whitespace();
    let program = parts.next().ok_or("Nenhum editor configurado")?;
    let extra: Vec<&str> = parts.collect();
    let spec = format!("{file}:{line}");
    if matches!(program, "nvim" | "vim" | "hx" | "nano" | "micro") {
        let mut argv = vec![program.to_string()];
        argv.extend(extra.iter().map(|a| a.to_string()));
        argv.push(format!("+{line}"));
        argv.push(file.to_string());
        return spawn_in_terminal(&argv, None);
    }
    let mut command = Command::new(program);
    command.args(&extra);
    match program {
        // VS Code e os editores que copiaram o seletor `-g arquivo:linha`.
        "code" | "cursor" | "windsurf" | "trae" | "antigravity" => {
            command.arg("-g").arg(&spec);
        }
        "subl" | "atom" | "zed" | "zeditor" => {
            command.arg(&spec);
        }
        "kate" => {
            command.arg("-l").arg(line.to_string()).arg(file);
        }
        _ => {
            command.arg(file);
        }
    }
    command
        .spawn()
        .map(|child| {
            reap(child);
            format!("Abrindo {file}:{line} no {program}")
        })
        .map_err(|err| format!("Falha ao abrir {program}: {err}"))
}

/// Abre um link ou uma pasta no programa padrão do sistema.
pub(crate) fn open_url(target: &str) {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let program = "xdg-open";
    // Sem shell: o alvo vai como argumento único.
    if let Ok(child) = Command::new(program).arg(target).spawn() {
        reap(child);
    }
}

/// Encerra um processo pedindo que ele feche (SIGTERM / taskkill sem /F).
pub(crate) fn terminate(pid: u32) -> anyhow::Result<String> {
    let pid = pid.to_string();
    #[cfg(windows)]
    return run("taskkill", &["/PID", &pid]);
    #[cfg(not(windows))]
    return run("kill", &["-TERM", &pid]);
}

/// Último recurso para processo travado: o sistema não deixa ele tratar o pedido.
pub(crate) fn force_kill(pid: u32) -> anyhow::Result<String> {
    let pid = pid.to_string();
    #[cfg(windows)]
    return run("taskkill", &["/F", "/PID", &pid]);
    #[cfg(not(windows))]
    return run("kill", &["-KILL", &pid]);
}

/// Linha de comando que roda `program args…` e espera Enter antes de fechar.
pub(crate) fn hold_open(program: &str, args: &[&str]) -> Vec<String> {
    #[cfg(windows)]
    let prefix = ["cmd", "/k", program];
    #[cfg(not(windows))]
    // Script fixo; o programa e os argumentos chegam como "$@", nunca interpolados.
    let prefix = [
        "sh",
        "-c",
        "\"$@\"; printf '\\n[fim — Enter fecha] '; read _",
        "sh",
        program,
    ];
    prefix.iter().chain(args).map(|s| s.to_string()).collect()
}

/// Abre `argv` num emulador de terminal, tentando os mais comuns em ordem.
pub(crate) fn spawn_in_terminal(argv: &[String], dir: Option<&str>) -> Result<String, String> {
    #[cfg(windows)]
    const TERMINALS: [(&str, &[&str]); 2] = [("wt", &[]), ("cmd", &["/c", "start", "", "/wait"])];
    #[cfg(not(windows))]
    const TERMINALS: [(&str, &[&str]); 7] = [
        ("xdg-terminal-exec", &[]),
        ("kgx", &["--"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("alacritty", &["-e"]),
        ("kitty", &[]),
        ("xterm", &["-e"]),
    ];
    for (program, prefix) in TERMINALS {
        let mut command = Command::new(program);
        command.args(prefix).args(argv);
        if let Some(dir) = dir {
            command.current_dir(dir);
        }
        match command.spawn() {
            Ok(child) => {
                reap(child);
                return Ok(format!("Abrindo no terminal ({program})"));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("Falha ao abrir {program}: {err}")),
        }
    }
    Err("Nenhum terminal encontrado".to_string())
}

pub(crate) fn failure(out: &Output) -> anyhow::Error {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let message = if stderr.is_empty() { stdout } else { stderr };
    anyhow::anyhow!("{message}")
}
