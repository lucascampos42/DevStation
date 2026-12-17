<p align="center">
  <img src="assets/icons/devstation.svg" width="128" alt="logo do DevStation">
</p>

<h1 align="center">DevStation</h1>

<p align="center">
  <img src="https://img.shields.io/badge/licen%C3%A7a-MIT-blue" alt="licença MIT">
  <img src="https://img.shields.io/badge/plataforma-Linux-555" alt="plataforma Linux">
</p>

<p align="center"><b>Uma janela só para cuidar do ambiente de desenvolvimento no Linux.</b></p>

Feito para quem programa: acompanhe a máquina enquanto compila, gerencie
containers, mantenha o sistema e as ferramentas em dia, veja o estado de todos
os repositórios Git e reencontre conversas com agentes de IA — cada coisa em
um módulo, com a mesma interface nativa, leve e sem Electron.

### Módulos

| Módulo | O que mostra |
|---|---|
| **Monitor** | CPU (total e por núcleo), memória e swap, GPU, discos com I/O e **saúde SMART** (`smartctl` via `pkexec`), rede (interfaces, IPs, VPN e DNS), temperaturas, processos (filtro e ordem por CPU ou memória; encerrar com SIGTERM e **Forçar** com SIGKILL), portas em escuta e uptime; avisa por notificação quando CPU, temperatura ou disco passam do limite configurado |
| **Docker** | Containers, imagens e volumes; logs, stats e ações (iniciar, parar, reiniciar, remover, limpar sem uso) |
| **Sistema** | Três abas: **Atualizações** (pacman e flatpak, contagem de pacotes, limpeza de cache, órfãos e journal), **Ferramentas** (versões no PATH, serviços systemd com falha e **timers** agendados, com iniciar, reiniciar e parar) e **Logs** (erros do journal no boot). Ações privilegiadas usam `pkexec` |
| **Repositórios** | Varredura de uma pasta (padrão `~/development`), branch, alterações, commits e branches de cada repo; **diff por arquivo**, stage, unstage e descartar; sobe e derruba projetos Docker Compose. ★ favorita um repo e o fixa no topo; abrir no editor ou terminal; **Tarefas** (just, npm/pnpm/yarn/bun, make, cargo) rodam num terminal; status do CI da branch; **Limpeza** de `target/`, `node_modules/` e venvs |
| **GitHub** | Via `gh`: projetos da sua conta e das organizações que você adicionar, com PRs (com status de CI), execuções recentes do GitHub Actions, issues abertas e ★ favoritos; botão **Configurar** para organizações e avisos do sistema (`notify-send`) de PRs e issues novos nos projetos marcados como **Observar** |
| **Configurações** | No rodapé do menu: editor padrão (VS Code, Cursor, Antigravity, Trae, Windsurf, Zed…), limiares dos avisos do Monitor (CPU, temperatura e disco), **silenciar por 1 h** e avisos do GitHub (PRs, issues e falhas de CI) |
| **Máquinas virtuais** | QEMU/KVM via libvirt (`virsh`, as mesmas VMs do virt-manager): lista com estado, detalhes (vCPUs, memória, IP, discos), ligar, desligar, reiniciar, desligar à força, abrir a tela, **snapshots** (criar, reverter e apagar), **autostart** com o host e backup a frio (XML + discos) |
| **Teclado** | Direto por USB, sem programa extra. Redragon K686 magnético (`2e3c:c365`, testado): ponto de atuação, rapid trigger, função e cor de cada tecla. Só iluminação, ainda sem teste em aparelho: Redragon K552 Kumara, K550, K556, K582, K587 e K589, e Logitech G213, G410, G413, G512, G513, G610, G810 e G Pro |
| **Mouse** | Só no Linux, direto por USB. Mouses com o controlador Holtek `04d9:a09f` e firmware 3.x (E-Signal LUOM G10, SOLAKAKA SM809 e outros nomes): cor e efeito da luz e taxa de atualização. Função de cada botão (clique, DPI, mídia, tecla ou atalho) só no SM809 com fio. O módulo só aparece no menu com um desses mouses ligado |
| **RGB do PC** | Placa-mãe e suas portas, memória e GPU via [OpenRGB](https://openrgb.org) (precisa estar instalado): um efeito no PC inteiro ou, em cada dispositivo, efeito, brilho, velocidade e cor LED por LED; pode reaplicar o último visual ao abrir. As peças achadas ficam salvas para a próxima abertura e podem ser renomeadas. Cobre Gigabyte, ASUS, Corsair, MSI e o que mais o OpenRGB reconhecer |
| **Histórico de IA** | Conversas de OpenCode, Claude Code, Codex, Goose e Antigravity, com busca, filtros, exportação, lixeira e reabertura no terminal |

O monitor amostra o sistema uma vez por segundo numa thread própria. Docker,
Git, pacotes e ferramentas chamam o CLI em segundo plano: a interface nunca
trava esperando um comando externo.

Ações destrutivas ou privilegiadas pedem confirmação; a elevação usa `pkexec`
e nenhuma senha é guardada. Nenhum comando é montado como string de shell.

### Atalhos

- `Ctrl+1` … `Ctrl+9` e `Ctrl+0`: abre os dez primeiros módulos visíveis, na ordem do menu (Configurações é `Ctrl+,`)
- `Ctrl+K`: busca global de módulo, repositório, container, conversa ou **trecho de código** no repositório aberto (`rg`; abre o arquivo no editor na linha)
- `Ctrl+,`: abre Configurações (editor padrão, limiares e notificações)
- `Ctrl+R`: relê os dados do módulo aberto
- No Histórico: `F5` recarrega, `F1` abre a ajuda e `Delete` move a conversa para a lixeira

### Requisitos

- Linux com OpenGL (interface em `egui`/`eframe`)
- Rust 1.91+
- No Arch/CachyOS: `sudo pacman -S base-devel libxkbcommon wayland`
- Opcionais, detectados em tempo de execução: `docker`, `git`, `flatpak`,
  `checkupdates` (pacman-contrib), `pkexec`, `gh` (logado), `libvirt`/`virsh`, `virt-viewer`,
  `smartctl` (smartmontools) e `rg` (busca de código no Ctrl+K)

### Rodar

```sh
cargo run
```

Preferências (tema, tamanho da janela, módulos visíveis no menu, limiares de aviso e pasta de repositórios)
ficam em `~/.local/share/devstation/settings.json`. O menu da esquerda mostra os
nomes dos módulos e pode ser recolhido ao modo só de ícones pelo botão
**Recolher**, no topo do menu. O módulo Histórico mantém as preferências próprias
do chathist em `~/.local/share/chathist/settings.json`. O app roda uma vez por
usuário: abrir de novo traz a janela existente à frente.

### Instalar

No Linux, baixe `devstation-linux-x86_64.tar.gz` da
[última release](https://github.com/lucascampos42/DevStation/releases/latest):

```sh
tar xzf devstation-linux-x86_64.tar.gz
devstation-linux-x86_64/packaging/linux/install.sh
```

Do código-fonte, rode `cargo build --release` e depois `packaging/linux/install.sh`.
O script copia o programa para `~/.local/bin` e cria o atalho no menu, sem `sudo`;
rodar de novo atualiza.

No Windows, baixe `devstation-windows-x86_64.zip`, extraia e abra o `devstation.exe`.
É experimental: Sistema, Máquinas virtuais e Mouse só existem no Linux.

### Máquinas virtuais sem pedir senha

Ver as VMs não pede senha. Ligar, desligar, criar snapshot e backup pedem, a menos
que o usuário esteja no grupo `libvirt` (vale depois de reiniciar):

```sh
sudo usermod -aG libvirt $USER
```

### Atualizações e releases

O app consulta a última release do GitHub ao abrir e a cada 6 h (desligável em
**Configurações**) e avisa uma vez por versão nova, com um selo no cabeçalho.
Para lançar uma versão, suba `version` no `Cargo.toml` e publique a tag:

```sh
git tag v0.1.0 && git push origin v0.1.0
gh release create v0.1.0 --generate-notes
```

### Logo

O ícone vive em `assets/icons/devstation.svg`. Para regenerar os PNGs:

```sh
for s in 16 32 48 64 128 256 512 1024; do
  rsvg-convert -w $s -h $s assets/icons/devstation.svg \
    -o assets/icons/hicolor/${s}x${s}/apps/devstation.png
done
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
