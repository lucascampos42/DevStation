use std::fmt;

use chrono::Datelike;

/// A home do usuário não muda durante a execução; resolver uma vez evita
/// consultar `BaseDirs` a cada linha da lista.
fn home_dir() -> &'static str {
    static HOME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    HOME.get_or_init(|| {
        directories::BaseDirs::new()
            .map(|b| b.home_dir().to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Source {
    OpenCode,
    Claude,
    Codex,
    Antigravity,
    AntigravityIde,
    Goose,
}

impl Source {
    pub const ALL: [Source; 6] = [
        Source::OpenCode,
        Source::Claude,
        Source::Codex,
        Source::Goose,
        Source::Antigravity,
        Source::AntigravityIde,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Source::OpenCode => "OpenCode",
            Source::Claude => "Claude Code",
            Source::Codex => "Codex",
            Source::Antigravity => "Antigravity",
            Source::AntigravityIde => "Antigravity IDE",
            Source::Goose => "Goose",
        }
    }

    /// Stable key used for trash folders and the export manifest.
    /// Apps que guardam as conversas em SQLite: com o app aberto, o banco pode
    /// estar travado ou ser reescrito por cima da nossa mudança.
    pub fn uses_sqlite(self) -> bool {
        matches!(
            self,
            Source::OpenCode | Source::Goose | Source::Antigravity | Source::AntigravityIde
        )
    }

    pub fn key(self) -> &'static str {
        match self {
            Source::OpenCode => "opencode",
            Source::Claude => "claude",
            Source::Codex => "codex",
            Source::Antigravity => "antigravity",
            Source::AntigravityIde => "antigravity-ide",
            Source::Goose => "goose",
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    User,
    Assistant,
    System,
    Tool,
    Other,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::User => "você",
            Role::Assistant => "assistente",
            Role::System => "sistema",
            Role::Tool => "ferramenta",
            Role::Other => "conversa",
        }
    }

    pub fn marker(self) -> &'static str {
        match self {
            Role::User => "USER",
            Role::Assistant => "ASSISTANT",
            Role::System => "SYSTEM",
            Role::Tool => "TOOL",
            Role::Other => "CONVERSA",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Message {
    pub role: Role,
    pub text: String,
}

/// Appends text to the previous message when the role repeats, so a transcript
/// does not fragment into one block per streamed part.
pub fn push_text(messages: &mut Vec<Message>, role: Role, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    // Only assistant stream parts are fragments of one message; user and
    // system entries are separate turns and must stay separate.
    if role == Role::Assistant
        && let Some(last) = messages.last_mut()
        && last.role == role
    {
        last.text.push_str("\n\n");
        last.text.push_str(text);
        return;
    }
    messages.push(Message {
        role,
        text: text.to_string(),
    });
}

/// Conversa em Markdown, pronta para colar num PR, issue ou nota.
pub fn markdown(session: &Session, messages: &[Message]) -> String {
    let mut out = format!("# {}\n\n", session.title_or_id().trim());
    out.push_str(&format!("- **App:** {}\n", session.source.label()));
    if !session.project.is_empty() {
        out.push_str(&format!("- **Projeto:** `{}`\n", session.project));
    }
    out.push_str(&format!("- **Atualizada:** {}\n", session.updated_str()));
    out.push_str(&format!("- **Id:** `{}`\n", session.id));
    for message in messages {
        if message.role == Role::Tool {
            out.push_str(&format!("\n> ⚙ {}\n", message.text.replace('\n', "\n> ")));
            continue;
        }
        let mut label = message.role.label().to_string();
        if let Some(first) = label.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        out.push_str(&format!("\n## {label}\n\n{}\n", message.text.trim_end()));
    }
    out
}

/// Rótulo do grupo da lista para uma data de atualização (ms), relativo a `now`.
pub fn date_group(updated: i64, now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    let Some(when) = chrono::DateTime::from_timestamp_millis(updated).filter(|_| updated > 0)
    else {
        return "Sem data".to_string();
    };
    let when = when.with_timezone(&chrono::Local);
    let days = (now.date_naive() - when.date_naive()).num_days();
    match days {
        i64::MIN..=0 => "Hoje".to_string(),
        1 => "Ontem".to_string(),
        2..=6 => "Últimos 7 dias".to_string(),
        7..=29 => "Últimos 30 dias".to_string(),
        _ => {
            const MONTHS: [&str; 12] = [
                "Janeiro",
                "Fevereiro",
                "Março",
                "Abril",
                "Maio",
                "Junho",
                "Julho",
                "Agosto",
                "Setembro",
                "Outubro",
                "Novembro",
                "Dezembro",
            ];
            let month = MONTHS[when.month0() as usize];
            if when.year() == now.year() {
                month.to_string()
            } else {
                format!("{month} de {}", when.year())
            }
        }
    }
}

pub fn transcript(messages: &[Message]) -> String {
    let mut out = String::new();
    for message in messages {
        if message.role == Role::Tool {
            out.push_str(&format!("\n[tool] {}\n", message.text));
            continue;
        }
        out.push_str(&format!("\n## {}\n", message.role.marker()));
        out.push_str(&message.text);
        out.push('\n');
    }
    out
}

#[derive(Clone, Debug)]
pub struct Session {
    pub source: Source,
    pub id: String,
    pub title: String,
    pub project: String,
    /// Unix milliseconds, 0 when unknown.
    pub updated: i64,
    /// Short text shown when the full transcript is no longer available.
    pub preview: String,
    /// Modelo usado, quando o app registra (vazio se desconhecido).
    pub model: String,
}

const MONTHS: [&str; 12] = [
    "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
];

impl Session {
    pub fn key(&self) -> String {
        format!("{}/{}", self.source.key(), self.id)
    }

    fn datetime(&self) -> Option<chrono::DateTime<chrono::Local>> {
        chrono::DateTime::from_timestamp_millis(self.updated)
            .filter(|_| self.updated > 0)
            .map(|d| d.with_timezone(&chrono::Local))
    }

    pub fn updated_str(&self) -> String {
        self.datetime()
            .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "—".to_string())
    }

    /// Compact age for the list column.
    pub fn updated_short(&self) -> String {
        let Some(dt) = self.datetime() else {
            return "—".to_string();
        };
        let now = chrono::Local::now();
        let diff = now.signed_duration_since(dt);
        let minutes = diff.num_minutes();
        if minutes < 1 {
            "agora".to_string()
        } else if minutes < 60 {
            format!("há {minutes} min")
        } else if diff.num_hours() < 24 {
            format!("há {} h", diff.num_hours())
        } else if diff.num_hours() < 48 {
            "ontem".to_string()
        } else if dt.year() == now.year() {
            format!("{} {}", dt.day(), MONTHS[(dt.month() - 1) as usize])
        } else {
            format!(
                "{} {} {}",
                dt.day(),
                MONTHS[(dt.month() - 1) as usize],
                dt.year()
            )
        }
    }

    pub fn title_or_id(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.id
        } else {
            &self.title
        }
    }

    /// Shell command that resumes this conversation in its original app.
    /// Antigravity has no CLI resume, so it returns `None`.
    pub fn reopen_command(&self) -> Option<String> {
        let command = match self.source {
            Source::OpenCode => format!("opencode --session {}", shell_quote(&self.id)),
            Source::Claude => format!("claude --resume {}", shell_quote(&self.id)),
            Source::Codex => format!("codex resume {}", shell_quote(&self.id)),
            Source::Goose => format!(
                "goose session --resume --session-id {}",
                shell_quote(&self.id)
            ),
            Source::Antigravity | Source::AntigravityIde => return None,
        };

        let project = self.project.trim();
        if project.is_empty() {
            Some(command)
        } else {
            Some(format!("cd {} {CHAIN} {command}", shell_quote(project)))
        }
    }

    /// Argumentos do agente para abrir no terminal, sem shell no meio.
    pub fn reopen_argv(&self) -> Option<Vec<String>> {
        let (program, args): (&str, Vec<&str>) = match self.source {
            Source::OpenCode => ("opencode", vec!["--session", &self.id]),
            Source::Claude => ("claude", vec!["--resume", &self.id]),
            Source::Codex => ("codex", vec!["resume", &self.id]),
            Source::Goose => (
                "goose",
                vec!["session", "--resume", "--session-id", &self.id],
            ),
            Source::Antigravity | Source::AntigravityIde => return None,
        };
        let mut argv = vec![program.to_string()];
        argv.extend(args.into_iter().map(str::to_string));
        Some(argv)
    }

    pub fn project_name(&self) -> String {
        Self::project_label(&self.project)
    }

    /// Last path component, with the home directory shown as `~`.
    pub fn project_label(path: &str) -> String {
        let is_sep = |c: char| c == '/' || c == '\\';
        let trimmed = path.trim_end_matches(is_sep);
        let home = home_dir();
        let home = home.trim_end_matches(is_sep);
        if !home.is_empty() && same_path(trimmed, home) {
            return "~".to_string();
        }
        let name = trimmed.rsplit(is_sep).next().unwrap_or("");
        if name.is_empty() {
            path.to_string()
        } else {
            name.to_string()
        }
    }
}

/// Separador entre `cd` e o comando: `&&` em sh/zsh/fish/cmd; `;` no
/// PowerShell 5 (que não aceita `&&`), terminal padrão do Windows.
#[cfg(not(windows))]
const CHAIN: &str = "&&";
#[cfg(windows)]
const CHAIN: &str = ";";

/// Aspas simples funcionam em sh e PowerShell; só o escape interno muda.
fn shell_quote(value: &str) -> String {
    if cfg!(windows) {
        format!("'{}'", value.replace('\'', "''"))
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

/// Windows e macOS usam sistemas de arquivos que ignoram maiúsculas por padrão.
fn same_path(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        let norm = |s: &str| s.replace('\\', "/").to_lowercase();
        norm(a) == norm(b)
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_by_relative_date() {
        use chrono::TimeZone;
        let now = chrono::Local
            .with_ymd_and_hms(2026, 12, 5, 10, 0, 0)
            .unwrap();
        let at = |y, m, d| {
            chrono::Local
                .with_ymd_and_hms(y, m, d, 9, 0, 0)
                .unwrap()
                .timestamp_millis()
        };
        assert_eq!(date_group(at(2026, 12, 5), now), "Hoje");
        assert_eq!(date_group(at(2026, 12, 4), now), "Ontem");
        assert_eq!(date_group(at(2026, 12, 1), now), "Últimos 7 dias");
        assert_eq!(date_group(at(2026, 11, 20), now), "Últimos 30 dias");
        assert_eq!(date_group(at(2026, 9, 1), now), "Setembro");
        assert_eq!(date_group(at(2025, 9, 1), now), "Setembro de 2025");
        assert_eq!(date_group(0, now), "Sem data");
        assert_eq!(session(Source::Claude, "").updated_short(), "—");
    }

    #[test]
    fn markdown_has_header_and_roles() {
        let s = session(Source::Claude, "/tmp/x");
        let md = markdown(
            &s,
            &[
                Message {
                    role: Role::User,
                    text: "oi".into(),
                },
                Message {
                    role: Role::Tool,
                    text: "ls\nfoo".into(),
                },
                Message {
                    role: Role::Assistant,
                    text: "olá".into(),
                },
            ],
        );
        assert!(md.starts_with("# abc-123\n"));
        assert!(md.contains("- **Projeto:** `/tmp/x`"));
        assert!(md.contains("## Você\n\noi"));
        assert!(md.contains("> ⚙ ls\n> foo"));
        assert!(md.contains("## Assistente\n\nolá"));
    }

    fn session(source: Source, project: &str) -> Session {
        Session {
            source,
            id: "abc-123".to_string(),
            title: String::new(),
            project: project.to_string(),
            updated: 0,
            preview: String::new(),
            model: String::new(),
        }
    }

    #[test]
    fn labels_handle_both_separators() {
        assert_eq!(Session::project_label("/a/b/proj/"), "proj");
        assert_eq!(Session::project_label("C:\\Users\\x\\proj"), "proj");
    }

    #[cfg(not(windows))]
    #[test]
    fn quotes_paths_with_spaces() {
        assert_eq!(
            session(Source::Claude, "/tmp/my dir")
                .reopen_command()
                .unwrap(),
            "cd '/tmp/my dir' && claude --resume 'abc-123'"
        );
    }

    #[test]
    fn omits_cd_without_project() {
        assert_eq!(
            session(Source::Codex, "").reopen_command().unwrap(),
            "codex resume 'abc-123'"
        );
        assert!(
            session(Source::Antigravity, "/tmp")
                .reopen_command()
                .is_none()
        );
    }
}
