# DevStation

<p align="center">
  <img src="https://img.shields.io/badge/licen%C3%A7a-MIT-blue" alt="licença MIT">
  <img src="https://img.shields.io/badge/plataforma-Linux-555" alt="plataforma Linux">
</p>

**Uma janela só para cuidar do ambiente de desenvolvimento no Linux.**

Monitor do sistema, Docker, atualizações e pacotes, repositórios Git, ferramentas
e histórico de conversas — cada um em um módulo, com a mesma interface.

### Módulos

| Módulo | O que mostra |
|---|---|
| **Monitor** | CPU (total e por núcleo), memória e swap, GPU, discos com I/O, rede, temperaturas, processos e uptime |
| **Docker** | Containers, imagens e volumes; logs, stats e ações (iniciar, parar, reiniciar, remover, limpar sem uso) |
| **Sistema** | Atualizações do pacman e do flatpak, contagem de pacotes e atualização com confirmação |
| **Repositórios** | Varredura de uma pasta (padrão `~/development`), branch, alterações, commits e branches de cada repo |
| **Ferramentas** | Versões instaladas no PATH e serviços systemd com falha, com reinício via `pkexec` |
| **Histórico** | Conversas de OpenCode, Claude Code, Codex, Goose e Antigravity, com busca, filtros, exportação e lixeira |

O monitor amostra o sistema uma vez por segundo numa thread própria. Docker,
Git, pacotes e ferramentas chamam o CLI em segundo plano: a interface nunca
trava esperando um comando externo.

Ações destrutivas ou privilegiadas pedem confirmação; a elevação usa `pkexec`
e nenhuma senha é guardada. Nenhum comando é montado como string de shell.

### Atalhos

- `Ctrl+1` … `Ctrl+6`: abre Monitor, Docker, Sistema, Repositórios, Ferramentas ou Histórico
- `Ctrl+R`: relê os dados do módulo aberto
- No Histórico: `F5` recarrega, `F1` abre a ajuda e `Delete` move a conversa para a lixeira

### Requisitos

- Linux com OpenGL (interface em `egui`/`eframe`)
- Rust 1.91+
- No Arch/CachyOS: `sudo pacman -S base-devel libxkbcommon wayland`
- Opcionais, detectados em tempo de execução: `docker`, `git`, `flatpak`,
  `checkupdates` (pacman-contrib), `pkexec`

### Rodar

```sh
cargo run
```

Preferências (tema, tamanho da janela, último módulo e pasta de repositórios)
ficam em `~/.local/share/devstation/settings.json`. O menu da esquerda mostra os
nomes dos módulos e pode ser recolhido ao modo só de ícones pelo botão
**Recolher**, no topo do menu. O módulo Histórico mantém as preferências próprias
do chathist em `~/.local/share/chathist/settings.json`.

### Instalar o atalho no menu

```sh
cargo install --path .
packaging/linux/install.sh
```

### Desenvolvimento

```sh
cargo test
cargo fmt
cargo clippy --all-targets -- -D warnings
```

### Créditos

A paleta, a tipografia e os widgets da interface são derivados do
[chathist](https://github.com/lucascampos42/chathist), também MIT e do mesmo
autor. O módulo `src/modules/history` é uma cópia adaptada do chathist; o
histórico de alterações e a licença original continuam valendo.
