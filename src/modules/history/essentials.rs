//! Vitrine de MCPs e skills recomendados. Lista fixa e curada: o app não lê
//! nada do usuário para montar isto, e só copia comandos, nunca executa.
//!
//! Comandos conferidos nas documentações oficiais (dez/2026): Claude Code
//! (code.claude.com/docs/en/mcp), OpenCode (opencode.ai/docs/mcp-servers),
//! Codex (learn.chatgpt.com/docs/extend/mcp), Gemini CLI
//! (gemini-cli/docs/tools/mcp-server.md) e o README de cada servidor.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Mcp,
    Skill,
}

impl Kind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Kind::Mcp => "MCP",
            Kind::Skill => "Skill",
        }
    }
}

/// Como o servidor roda: comando local (stdio) ou URL remota (HTTP).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Transport {
    Stdio(&'static [&'static str]),
    /// URL e, se exigir, o cabeçalho de autenticação com um marcador de token.
    Http(&'static str, Option<&'static str>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Agent {
    Claude,
    OpenCode,
    Codex,
    Gemini,
}

impl Agent {
    pub(crate) const ALL: [Agent; 4] =
        [Agent::Claude, Agent::OpenCode, Agent::Codex, Agent::Gemini];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::OpenCode => "OpenCode",
            Agent::Codex => "Codex",
            Agent::Gemini => "Gemini CLI",
        }
    }
}

pub(crate) struct Essential {
    pub name: &'static str,
    /// Nome curto usado no comando (`claude mcp add <id> …`).
    pub id: &'static str,
    pub kind: Kind,
    pub category: &'static str,
    pub summary: &'static str,
    pub why: &'static str,
    pub url: &'static str,
    /// Só para MCP.
    pub transport: Option<Transport>,
    /// Só para skill: comandos do Claude Code, em ordem.
    pub skill_steps: &'static [&'static str],
    /// Só para skill: comando em outros agentes, quando o projeto oferece.
    pub skill_other: &'static [(Agent, &'static str)],
    /// Observação exibida abaixo do comando (pré-requisito, token…).
    pub note: &'static str,
}

const TOKEN: &str = "SEU_TOKEN";

pub(crate) const CATALOG: &[Essential] = &[
    Essential {
        name: "Context7",
        id: "context7",
        kind: Kind::Mcp,
        category: "Documentação",
        summary: "Documentação atualizada de bibliotecas e frameworks direto no contexto.",
        why: "Evita código com APIs antigas ou inventadas: o agente consulta a versão atual da documentação antes de responder.",
        url: "https://github.com/upstash/context7",
        transport: Some(Transport::Http("https://mcp.context7.com/mcp", None)),
        skill_steps: &[],
        skill_other: &[],
        note: "Funciona sem chave; com uma chave grátis do context7.com os limites são maiores.",
    },
    Essential {
        name: "GitHub",
        id: "github",
        kind: Kind::Mcp,
        category: "Código e Git",
        summary: "Issues, pull requests, código e Actions do GitHub.",
        why: "O agente lê e comenta PRs, abre issues e acompanha o CI sem você sair do terminal.",
        url: "https://github.com/github/github-mcp-server",
        transport: Some(Transport::Http(
            "https://api.githubcopilot.com/mcp/",
            Some("Authorization: Bearer SEU_TOKEN"),
        )),
        skill_steps: &[],
        skill_other: &[],
        note: "Troque SEU_TOKEN por um Personal Access Token do GitHub (Settings → Developer settings).",
    },
    Essential {
        name: "Git",
        id: "git",
        kind: Kind::Mcp,
        category: "Código e Git",
        summary: "Status, diff, log e commits do repositório local.",
        why: "Dá ao agente uma forma estruturada de ler o histórico e as mudanças do repositório.",
        url: "https://github.com/modelcontextprotocol/servers/tree/main/src/git",
        transport: Some(Transport::Stdio(&[
            "uvx",
            "mcp-server-git",
            "--repository",
            "/caminho/do/repo",
        ])),
        skill_steps: &[],
        skill_other: &[],
        note: "Precisa do uv (docs.astral.sh/uv). Troque /caminho/do/repo pelo repositório.",
    },
    Essential {
        name: "Playwright",
        id: "playwright",
        kind: Kind::Mcp,
        category: "Navegador e testes",
        summary: "Controla um navegador real: abre páginas, clica, preenche e lê.",
        why: "O agente testa a interface que acabou de escrever, reproduz bugs e automatiza fluxos web.",
        url: "https://github.com/microsoft/playwright-mcp",
        transport: Some(Transport::Stdio(&["npx", "@playwright/mcp@latest"])),
        skill_steps: &[],
        skill_other: &[],
        note: "Precisa do Node.js.",
    },
    Essential {
        name: "Chrome DevTools",
        id: "chrome-devtools",
        kind: Kind::Mcp,
        category: "Navegador e testes",
        summary: "Console, rede e desempenho do Chrome pelo DevTools.",
        why: "Para depurar front-end: o agente vê erros do console, requisições e métricas de desempenho.",
        url: "https://github.com/ChromeDevTools/chrome-devtools-mcp",
        transport: Some(Transport::Stdio(&[
            "npx",
            "-y",
            "chrome-devtools-mcp@latest",
        ])),
        skill_steps: &[],
        skill_other: &[],
        note: "Precisa do Node.js e do Chrome.",
    },
    Essential {
        name: "Fetch",
        id: "fetch",
        kind: Kind::Mcp,
        category: "Web",
        summary: "Baixa páginas da web e converte para Markdown.",
        why: "Permite ao agente ler uma página, um changelog ou uma issue a partir do link.",
        url: "https://github.com/modelcontextprotocol/servers/tree/main/src/fetch",
        transport: Some(Transport::Stdio(&["uvx", "mcp-server-fetch"])),
        skill_steps: &[],
        skill_other: &[],
        note: "Precisa do uv (docs.astral.sh/uv).",
    },
    Essential {
        name: "Filesystem",
        id: "filesystem",
        kind: Kind::Mcp,
        category: "Arquivos",
        summary: "Lê e escreve arquivos só nas pastas que você liberar.",
        why: "Útil em agentes sem acesso a arquivos ou para restringir o acesso a uma pasta.",
        url: "https://github.com/modelcontextprotocol/servers/tree/main/src/filesystem",
        transport: Some(Transport::Stdio(&[
            "npx",
            "-y",
            "@modelcontextprotocol/server-filesystem",
            "/caminho/permitido",
        ])),
        skill_steps: &[],
        skill_other: &[],
        note: "Precisa do Node.js. Troque /caminho/permitido pela pasta liberada.",
    },
    Essential {
        name: "Memory",
        id: "memory",
        kind: Kind::Mcp,
        category: "Produtividade",
        summary: "Memória persistente em grafo entre conversas.",
        why: "O agente guarda fatos sobre você e o projeto e lembra deles nas próximas sessões.",
        url: "https://github.com/modelcontextprotocol/servers/tree/main/src/memory",
        transport: Some(Transport::Stdio(&[
            "npx",
            "-y",
            "@modelcontextprotocol/server-memory",
        ])),
        skill_steps: &[],
        skill_other: &[],
        note: "Precisa do Node.js.",
    },
    Essential {
        name: "Sequential Thinking",
        id: "sequential-thinking",
        kind: Kind::Mcp,
        category: "Produtividade",
        summary: "Raciocínio passo a passo, com revisão de etapas.",
        why: "Ajuda em problemas longos: o agente divide, revisa e ramifica o raciocínio.",
        url: "https://github.com/modelcontextprotocol/servers/tree/main/src/sequentialthinking",
        transport: Some(Transport::Stdio(&[
            "npx",
            "-y",
            "@modelcontextprotocol/server-sequential-thinking",
        ])),
        skill_steps: &[],
        skill_other: &[],
        note: "Precisa do Node.js 24 ou mais novo.",
    },
    Essential {
        name: "Frontend Design",
        id: "frontend-design",
        kind: Kind::Skill,
        category: "Skills · Design",
        summary: "Interfaces com identidade visual, longe do visual genérico.",
        why: "Orienta o agente em tipografia, cor e layout para telas que não parecem template.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/frontend-design",
        transport: None,
        skill_steps: &["/plugin install frontend-design@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "Skill Creator",
        id: "skill-creator",
        kind: Kind::Skill,
        category: "Skills · Design",
        summary: "Cria, testa e melhora as suas próprias skills.",
        why: "O jeito mais rápido de transformar um processo que você repete em uma skill reutilizável.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/skill-creator",
        transport: None,
        skill_steps: &["/plugin install skill-creator@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "Code Review",
        id: "code-review",
        kind: Kind::Skill,
        category: "Skills · Código",
        summary: "Revisão automática de pull requests com agentes especializados.",
        why: "Pega bugs e desvios de padrão antes do merge, com comentários objetivos.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/code-review",
        transport: None,
        skill_steps: &["/plugin install code-review@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "PR Review Toolkit",
        id: "pr-review-toolkit",
        kind: Kind::Skill,
        category: "Skills · Código",
        summary: "Agentes para revisar testes, tratamento de erro, tipos e comentários de um PR.",
        why: "Revisão mais profunda que a padrão, por aspecto do código.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/pr-review-toolkit",
        transport: None,
        skill_steps: &["/plugin install pr-review-toolkit@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "Feature Dev",
        id: "feature-dev",
        kind: Kind::Skill,
        category: "Skills · Código",
        summary: "Fluxo guiado para novas funcionalidades: explorar, arquitetar, implementar e revisar.",
        why: "Evita sair codando sem entender a base: o agente estuda o código e propõe o plano antes.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/feature-dev",
        transport: None,
        skill_steps: &["/plugin install feature-dev@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "Code Simplifier",
        id: "code-simplifier",
        kind: Kind::Skill,
        category: "Skills · Código",
        summary: "Simplifica e limpa código recém-escrito sem mudar o comportamento.",
        why: "Reduz complexidade e duplicação que costumam sobrar depois de uma sessão longa.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/code-simplifier",
        transport: None,
        skill_steps: &["/plugin install code-simplifier@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "Security Guidance",
        id: "security-guidance",
        kind: Kind::Skill,
        category: "Skills · Código",
        summary: "Alerta sobre padrões inseguros enquanto o agente edita arquivos.",
        why: "Uma segunda checagem automática contra injeção, segredos expostos e afins.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/security-guidance",
        transport: None,
        skill_steps: &["/plugin install security-guidance@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "Commit Commands",
        id: "commit-commands",
        kind: Kind::Skill,
        category: "Skills · Fluxo de trabalho",
        summary: "Comandos para commit, push e abertura de PR.",
        why: "Padroniza mensagens e encurta o ciclo commit → PR.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/commit-commands",
        transport: None,
        skill_steps: &["/plugin install commit-commands@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "CLAUDE.md Management",
        id: "claude-md-management",
        kind: Kind::Skill,
        category: "Skills · Fluxo de trabalho",
        summary: "Mantém o CLAUDE.md do projeto atualizado e enxuto.",
        why: "Instruções do projeto desatualizadas confundem o agente; isto as mantém em dia.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/claude-md-management",
        transport: None,
        skill_steps: &["/plugin install claude-md-management@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "MCP Server Dev",
        id: "mcp-server-dev",
        kind: Kind::Skill,
        category: "Skills · Fluxo de trabalho",
        summary: "Ajuda a criar servidores MCP próprios.",
        why: "Para expor suas APIs e ferramentas internas a qualquer agente.",
        url: "https://github.com/anthropics/claude-plugins-official/tree/main/plugins/mcp-server-dev",
        transport: None,
        skill_steps: &["/plugin install mcp-server-dev@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. O marketplace oficial já vem configurado.",
    },
    Essential {
        name: "Superpowers",
        id: "superpowers",
        kind: Kind::Skill,
        category: "Skills · Fluxo de trabalho",
        summary: "Metodologia completa: brainstorm, plano, TDD, depuração sistemática e revisão.",
        why: "Um conjunto de skills que muda a forma do agente trabalhar, com processo em vez de improviso.",
        url: "https://github.com/obra/superpowers",
        transport: None,
        skill_steps: &["/plugin install superpowers@claude-plugins-official"],
        skill_other: &[],
        note: "Rode dentro do Claude Code. Também disponível em obra/superpowers-marketplace.",
    },
    Essential {
        name: "Ponytail",
        id: "ponytail",
        kind: Kind::Skill,
        category: "Skills · Economia de tokens",
        summary: "Modo \"dev sênior preguiçoso\": a menor mudança que resolve a tarefa.",
        why: "Corta código desnecessário e excesso de abstração. Traz /ponytail (lite, full, ultra, off), /ponytail-review e /ponytail-audit.",
        url: "https://github.com/DietrichGebert/ponytail",
        transport: None,
        skill_steps: &[
            "/plugin marketplace add DietrichGebert/ponytail",
            "/plugin install ponytail@ponytail",
        ],
        skill_other: &[(
            Agent::OpenCode,
            "opencode plugin add @dietrichgebert/ponytail",
        )],
        note: "Projeto independente. Age em toda mensagem; /ponytail off desliga. Codex e Gemini CLI: veja o INSTALL.md do repositório.",
    },
    Essential {
        name: "Caveman",
        id: "caveman",
        kind: Kind::Skill,
        category: "Skills · Economia de tokens",
        summary: "Respostas curtas e diretas, sem perder fato técnico.",
        why: "Menos texto por resposta, menos tokens gastos. Ativa com /caveman e volta com \"normal mode\".",
        url: "https://github.com/JuliusBrussee/caveman",
        transport: None,
        skill_steps: &[
            "/plugin marketplace add JuliusBrussee/caveman",
            "/plugin install caveman@caveman",
        ],
        skill_other: &[(
            Agent::OpenCode,
            "npx -y github:JuliusBrussee/caveman -- --only opencode",
        )],
        note: "Projeto independente. No OpenCode o instalador acrescenta regras ao AGENTS.md (estilo sempre ligado); faça uma cópia antes. Desinstalar: npx -y github:JuliusBrussee/caveman -- --uninstall",
    },
    Essential {
        name: "Skills de documentos",
        id: "document-skills",
        kind: Kind::Skill,
        category: "Skills · Documentos",
        summary: "Cria e edita Word, Excel, PowerPoint e PDF.",
        why: "O agente passa a gerar planilhas, apresentações e PDFs de verdade, não só texto.",
        url: "https://github.com/anthropics/skills",
        transport: None,
        skill_steps: &[
            "/plugin marketplace add anthropics/skills",
            "/plugin install document-skills@anthropic-agent-skills",
        ],
        skill_other: &[],
        note: "Rode dentro do Claude Code. Em outros agentes, copie a pasta da skill do repositório.",
    },
];

/// Aspas só quando o argumento tem espaço ou caractere especial de shell.
fn arg(value: &str) -> String {
    let plain = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./@:=".contains(c));
    if plain {
        value.to_string()
    } else {
        format!("\"{}\"", value.replace('"', "\\\""))
    }
}

fn joined(parts: &[&str]) -> String {
    parts.iter().map(|p| arg(p)).collect::<Vec<_>>().join(" ")
}

impl Essential {
    /// Comando (ou linhas de comando) para instalar neste agente. `None` quando
    /// o agente não tem uma forma direta (skills fora do Claude Code).
    pub(crate) fn install(&self, agent: Agent) -> Option<String> {
        if self.kind == Kind::Skill {
            if agent == Agent::Claude {
                return Some(self.skill_steps.join("\n"));
            }
            return self
                .skill_other
                .iter()
                .find(|(a, _)| *a == agent)
                .map(|(_, cmd)| cmd.to_string());
        }
        let id = self.id;
        Some(match (self.transport?, agent) {
            (Transport::Stdio(cmd), Agent::Claude) => {
                format!("claude mcp add {id} -- {}", joined(cmd))
            }
            (Transport::Stdio(cmd), Agent::OpenCode) => {
                format!("opencode mcp add {id} -- {}", joined(cmd))
            }
            (Transport::Stdio(cmd), Agent::Codex) => {
                format!("codex mcp add {id} -- {}", joined(cmd))
            }
            // O Gemini CLI não usa `--` antes do comando.
            (Transport::Stdio(cmd), Agent::Gemini) => {
                format!("gemini mcp add {id} {}", joined(cmd))
            }
            (Transport::Http(url, header), Agent::Claude) => {
                let mut line = format!("claude mcp add --transport http {id} {url}");
                if let Some(h) = header {
                    line.push_str(&format!(" --header {}", arg(h)));
                }
                line
            }
            (Transport::Http(url, header), Agent::OpenCode) => {
                let mut line = format!("opencode mcp add {id} --url {url}");
                // O OpenCode escreve o cabeçalho como `Nome=valor`.
                if let Some(h) = header {
                    let (name, value) = h.split_once(':').unwrap_or((h, ""));
                    line.push_str(&format!(
                        " --header {}",
                        arg(&format!("{}={}", name.trim(), value.trim()))
                    ));
                }
                line
            }
            (Transport::Http(url, header), Agent::Codex) => {
                let mut line = format!("codex mcp add {id} --url {url}");
                // O Codex lê o token de uma variável de ambiente, no config.toml.
                if header.is_some() {
                    line.push_str(&format!(
                        "\n# depois, em ~/.codex/config.toml, na seção [mcp_servers.{id}]:\n\
                         # bearer_token_env_var = \"{}_TOKEN\"",
                        id.to_uppercase().replace('-', "_")
                    ));
                }
                line
            }
            (Transport::Http(url, header), Agent::Gemini) => {
                let mut line = format!("gemini mcp add --transport http {id} {url}");
                if let Some(h) = header {
                    line.push_str(&format!(" --header {}", arg(h)));
                }
                line
            }
        })
    }

    pub(crate) fn needs_token(&self) -> bool {
        matches!(self.transport, Some(Transport::Http(_, Some(h))) if h.contains(TOKEN))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(id: &str) -> &'static Essential {
        CATALOG.iter().find(|e| e.id == id).unwrap()
    }

    #[test]
    fn stdio_commands_follow_each_cli() {
        let p = find("playwright");
        assert_eq!(
            p.install(Agent::Claude).unwrap(),
            "claude mcp add playwright -- npx @playwright/mcp@latest"
        );
        assert_eq!(
            p.install(Agent::Gemini).unwrap(),
            "gemini mcp add playwright npx @playwright/mcp@latest"
        );
        assert_eq!(
            p.install(Agent::OpenCode).unwrap(),
            "opencode mcp add playwright -- npx @playwright/mcp@latest"
        );
    }

    #[test]
    fn http_headers_per_cli() {
        let g = find("github");
        assert!(g.needs_token());
        assert_eq!(
            g.install(Agent::Claude).unwrap(),
            "claude mcp add --transport http github https://api.githubcopilot.com/mcp/ \
             --header \"Authorization: Bearer SEU_TOKEN\""
        );
        assert!(
            g.install(Agent::OpenCode)
                .unwrap()
                .ends_with("--header \"Authorization=Bearer SEU_TOKEN\"")
        );
        assert!(
            g.install(Agent::Codex)
                .unwrap()
                .contains("bearer_token_env_var")
        );
    }

    #[test]
    fn skills_only_for_claude() {
        let s = find("frontend-design");
        assert!(
            s.install(Agent::Claude)
                .unwrap()
                .contains("/plugin install")
        );
        assert!(s.install(Agent::Codex).is_none());
        assert_eq!(
            find("ponytail").install(Agent::OpenCode).unwrap(),
            "opencode plugin add @dietrichgebert/ponytail"
        );
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = CATALOG.iter().map(|e| e.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
    }
}
