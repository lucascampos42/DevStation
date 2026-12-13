//! Lista de repositórios à esquerda e alterações do repo selecionado à direita.

use std::sync::Arc;

use eframe::egui;
use egui::{
    Align, Color32, Frame, Label, Layout, Margin, Response, RichText, Sense, Stroke, Ui, Vec2,
};

use super::{Changes, Repo, Repos, github};
use crate::theme;
use crate::ui::modals::confirm;
use crate::ui::widgets::{pill, section_title};

impl Repos {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(request) = self.confirm.clone() {
            match confirm(&ctx, &request) {
                Some(true) => {
                    self.confirm = None;
                    if let Some((label, steps)) = self.pending_git.take() {
                        self.run_git(&label, steps);
                    } else if let Some(paths) = self.pending_clean.take() {
                        self.run_clean(paths);
                    } else if let Some(job) = self.pending.take() {
                        self.run_compose(job);
                    }
                }
                Some(false) => {
                    self.confirm = None;
                    self.pending = None;
                    self.pending_git = None;
                    self.pending_clean = None;
                }
                None => {}
            }
        }

        if self.show_clean {
            self.clean_window(&ctx);
        }
        if self.show_diff {
            self.diff_window(&ctx);
        }

        let mut refresh = false;
        let mut reopen = false;

        Frame::new()
            .inner_margin(Margin {
                left: 22,
                right: 22,
                top: 14,
                bottom: 12,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    section_title(ui, "Pasta");
                    ui.add_sized(
                        [420.0, 24.0],
                        egui::TextEdit::singleline(&mut self.root)
                            .font(theme::mono(11.5))
                            .hint_text("~/development"),
                    );
                    if ui
                        .add(button("Varrer", false))
                        .on_hover_text("Procura repositórios Git até 3 níveis abaixo")
                        .clicked()
                    {
                        refresh = true;
                    }
                    if ui
                        .add(button("Recarregar repo", false))
                        .on_hover_text("Relê o status e os commits do repositório aberto")
                        .clicked()
                    {
                        reopen = true;
                    }
                    if ui
                        .add(button("Limpeza", false))
                        .on_hover_text("target/, node_modules/, venvs: quanto ocupam e apagar")
                        .clicked()
                    {
                        self.show_clean = true;
                        self.scan_clean();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let scan = self
                            .scan
                            .lock()
                            .ok()
                            .map(|guard| guard.clone())
                            .unwrap_or_default();
                        if scan.loading {
                            pill(ui, "varrendo…", theme::dim(), theme::hover());
                        } else {
                            pill(
                                ui,
                                &format!("{} repositórios", scan.repos.len()),
                                theme::accent(),
                                theme::accent_soft(),
                            );
                        }
                    });
                });
            });
        if refresh {
            self.selected = None;
            self.changes = Arc::default();
            self.refresh();
        }
        if reopen {
            self.reopen();
        }

        let scan = self
            .scan
            .lock()
            .ok()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let changes = self.changes.lock().ok().and_then(|guard| guard.clone());

        if let Some(error) = &scan.error {
            Frame::new()
                .inner_margin(Margin {
                    left: 22,
                    right: 22,
                    top: 0,
                    bottom: 10,
                })
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("Falha ao varrer: {error}"))
                            .font(theme::mono(11.5))
                            .color(theme::danger()),
                    );
                });
        }

        egui::Panel::left("repos-list")
            .resizable(true)
            .default_size(400.0)
            .min_size(330.0)
            .max_size(620.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 14,
                        right: 14,
                        top: 10,
                        bottom: 0,
                    })
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.filter)
                                .hint_text("Pesquisar repositórios…")
                                .font(theme::ui(12.5))
                                .desired_width(f32::INFINITY),
                        );
                    });
                let filter = self.filter.to_lowercase();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin {
                                left: 14,
                                right: 14,
                                top: 10,
                                bottom: 12,
                            })
                            .show(ui, |ui| {
                                let mut toggle = None;
                                for repo in favorites_first(&scan.repos, &self.favorites, |r| {
                                    r.path.display().to_string()
                                })
                                .into_iter()
                                .filter(|r| {
                                    r.name.to_lowercase().contains(&filter)
                                        || r.branch.to_lowercase().contains(&filter)
                                }) {
                                    let key = repo.path.display().to_string();
                                    let selected =
                                        self.selected.as_deref() == Some(repo.path.as_path());
                                    let fav = self.favorites.contains(&key);
                                    let (response, star_clicked) = row(ui, repo, selected, fav);
                                    if star_clicked {
                                        toggle = Some(key);
                                    } else if response.clicked() {
                                        self.select(repo);
                                    }
                                    ui.add_space(2.0);
                                }
                                if let Some(key) = toggle {
                                    toggle_favorite(&mut self.favorites, key);
                                }
                                if scan.repos.is_empty() && !scan.loading {
                                    ui.add_space(20.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("Nenhum repositório Git nesta pasta")
                                                .font(theme::ui(12.5))
                                                .color(theme::faint()),
                                        );
                                    });
                                }
                            });
                    });
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 28,
                        right: 28,
                        top: 16,
                        bottom: 20,
                    })
                    .show(ui, |ui| match changes {
                        Some(changes) => self.detail(ui, &changes),
                        None if self.selected.is_some() => {
                            ui.label(
                                RichText::new("Carregando…")
                                    .font(theme::ui(12.5))
                                    .color(theme::faint()),
                            );
                        }
                        None => {
                            ui.vertical_centered(|ui| {
                                ui.add_space(80.0);
                                ui.label(
                                    RichText::new("Nenhum repositório selecionado")
                                        .font(theme::display(19.0))
                                        .color(theme::dim()),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(
                                        "Escolha um repositório na lista para ver as alterações.",
                                    )
                                    .font(theme::ui(12.5))
                                    .color(theme::faint()),
                                );
                            });
                        }
                    });
            });
    }
}

impl Repos {
    fn diff_window(&mut self, ctx: &egui::Context) {
        let diff = self.diff.lock().ok().and_then(|guard| guard.clone());
        let Some(diff) = diff else {
            self.show_diff = false;
            return;
        };
        egui::Window::new(format!("Diff · {}", diff.file))
            .id(egui::Id::unique("repos-diff-window"))
            .open(&mut self.show_diff)
            .collapsible(false)
            .resizable(true)
            .default_width(880.0)
            .default_height(620.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                if diff.loading {
                    ui.label(
                        RichText::new("lendo diferenças…")
                            .font(theme::ui(12.0))
                            .color(theme::faint()),
                    );
                    return;
                }
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in diff.text.lines() {
                            let color = if line.starts_with('+') {
                                theme::accent()
                            } else if line.starts_with('-') {
                                theme::danger()
                            } else if line.starts_with("@@") {
                                theme::accent()
                            } else {
                                theme::dim()
                            };
                            ui.label(RichText::new(line).font(theme::mono(11.5)).color(color));
                        }
                    });
            });
    }

    fn detail(&mut self, ui: &mut Ui, changes: &Changes) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(changes.path.rsplit('/').next().unwrap_or(&changes.path))
                    .font(theme::display(21.0))
                    .color(theme::text()),
            );
            ui.add_space(8.0);
            pill(
                ui,
                &format!("{} alteração(ões)", changes.files.len()),
                if changes.files.is_empty() {
                    theme::dim()
                } else {
                    theme::accent()
                },
                theme::accent_soft(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(button("Abrir no editor", false))
                    .on_hover_text(format!("{} {}", self.editor, changes.dir))
                    .clicked()
                {
                    self.open_editor(&changes.dir);
                }
                if ui
                    .add(button("Terminal", false))
                    .on_hover_text("Abre um terminal na pasta do repositório")
                    .clicked()
                {
                    self.open_terminal(&changes.dir);
                }
                if ui
                    .add(button(
                        &format!("Worktrees · {}", changes.worktrees.len()),
                        false,
                    ))
                    .on_hover_text("Lista, cria e remove worktrees do repositório")
                    .clicked()
                {
                    self.show_work = true;
                }
                if !changes.tasks.is_empty()
                    && ui
                        .add(button(&format!("Tarefas · {}", changes.tasks.len()), false))
                        .on_hover_text("just, npm, make e cargo")
                        .clicked()
                {
                    self.show_just = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(&changes.path)
                .font(theme::mono(11.0))
                .color(theme::faint()),
        );
        if let Some(message) = self.message.lock().ok().and_then(|guard| guard.clone()) {
            ui.add_space(6.0);
            ui.label(
                RichText::new(message)
                    .font(theme::mono(11.0))
                    .color(theme::dim()),
            );
        }
        if self.show_just {
            self.tasks_window(ui.ctx(), changes);
        }
        if self.show_work {
            self.worktrees_window(ui.ctx(), changes);
        }
        if let Some(error) = &changes.error {
            ui.add_space(10.0);
            ui.label(
                RichText::new(error)
                    .font(theme::mono(11.5))
                    .color(theme::danger()),
            );
        }
        ui.add_space(14.0);

        self.git_actions(ui, changes);
        ui.add_space(14.0);

        if let Some(file) = &changes.compose {
            ui.horizontal(|ui| {
                pill(ui, "Docker Compose", theme::accent(), theme::accent_soft());
                ui.label(
                    RichText::new(file)
                        .font(theme::mono(11.0))
                        .color(theme::faint()),
                );
                ui.add_space(6.0);
                if ui
                    .add(button("Subir", false))
                    .on_hover_text("Inicia os serviços do Compose em segundo plano\ndocker compose up -d")
                    .clicked()
                {
                    self.ask_compose(&changes.dir, file, false);
                }
                if ui
                    .add(button("Derrubar", true))
                    .on_hover_text("Para e remove os containers do Compose (pede confirmação)\ndocker compose down")
                    .clicked()
                {
                    self.ask_compose(&changes.dir, file, true);
                }
            });
            ui.add_space(14.0);
        }

        if !changes.branches.is_empty() {
            section_title(ui, "Branches · clique para trocar");
            let mut switch = None;
            ui.horizontal_wrapped(|ui| {
                for branch in changes.branches.iter().take(30) {
                    let current = *branch == changes.current;
                    let (fg, bg) = if current {
                        (theme::accent(), theme::accent_soft())
                    } else {
                        (theme::dim(), theme::raised())
                    };
                    let response = ui.add(
                        egui::Button::new(RichText::new(branch).font(theme::mono(11.0)).color(fg))
                            .fill(theme::lit(ui, bg))
                            .stroke(Stroke::new(1.0, theme::hairline()))
                            .corner_radius(7)
                            .small(),
                    );
                    if current {
                        response.on_hover_text("Branch atual");
                    } else if response
                        .on_hover_text(format!("Troca para a branch {branch}\ngit switch {branch}"))
                        .clicked()
                    {
                        switch = Some(branch.clone());
                    }
                }
            });
            if !changes.merged.is_empty() {
                ui.add_space(4.0);
                let label = format!("Apagar {} mergeada(s)", changes.merged.len());
                if ui
                    .add(button(&label, true))
                    .on_hover_text(format!(
                        "Já estão em {}: {}\ngit branch -d (recusa branch não mergeada)",
                        changes.current,
                        changes.merged.join(", ")
                    ))
                    .clicked()
                {
                    self.ask_delete_merged(changes.merged.clone());
                }
            }
            if let Some(branch) = switch {
                self.run_git(
                    &format!("Trocando para {branch}"),
                    vec![vec!["switch".into(), branch]],
                );
            }
            ui.add_space(14.0);
        }

        section_title(ui, "Alterações");
        if !changes.files.is_empty() {
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.commit_msg)
                        .hint_text("mensagem do commit")
                        .font(theme::mono(12.0))
                        .desired_width((ui.available_width() - 130.0).max(120.0)),
                );
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = !self.commit_msg.trim().is_empty();
                let clicked = ui
                    .add_enabled(ready, button("Commitar tudo", false))
                    .on_hover_text("Adiciona todas as alterações e cria o commit com a mensagem\ngit add -A && git commit")
                    .clicked();
                if ready && (clicked || enter) {
                    let msg = self.commit_msg.trim().to_string();
                    self.commit_msg.clear();
                    self.run_git(
                        "Commit",
                        vec![
                            vec!["add".into(), "-A".into()],
                            vec!["commit".into(), "-m".into(), msg],
                        ],
                    );
                }
            });
            ui.add_space(8.0);
        }
        if changes.files.is_empty() {
            ui.label(
                RichText::new("Árvore limpa")
                    .font(theme::ui(12.0))
                    .color(theme::dim()),
            );
        } else {
            let mut job: Option<(String, Vec<Vec<String>>)> = None;
            let mut diff: Option<(String, bool, bool)> = None;
            let mut discard: Option<(String, bool)> = None;
            egui::ScrollArea::vertical()
                .max_height(180.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (code, file) in changes.files.iter().take(80) {
                        let staged = !code.starts_with(' ') && code != "??";
                        let untracked = code == "??";
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [28.0, 16.0],
                                Label::new(
                                    RichText::new(code.trim())
                                        .font(theme::mono(10.5))
                                        .color(code_color(code.trim())),
                                ),
                            );
                            let label = ui.add(
                                Label::new(
                                    RichText::new(file)
                                        .font(theme::mono(11.0))
                                        .color(theme::text()),
                                )
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                // Arquivo novo não tem versão no commit para onde voltar.
                                let new = untracked || code.starts_with('A');
                                if !new && ui.add(button("Descartar", true)).clicked() {
                                    discard = Some((file.clone(), staged));
                                }
                                if staged {
                                    if ui
                                        .add(button("Unstage", false))
                                        .on_hover_text(
                                            "Tira do próximo commit; o arquivo continua alterado",
                                        )
                                        .clicked()
                                    {
                                        job = Some((
                                            "Unstage".to_string(),
                                            vec![vec![
                                                "restore".to_string(),
                                                "--staged".to_string(),
                                                "--".to_string(),
                                                file.clone(),
                                            ]],
                                        ));
                                    }
                                } else if ui
                                    .add(button("Stage", false))
                                    .on_hover_text("Marca este arquivo para o próximo commit")
                                    .clicked()
                                {
                                    job = Some((
                                        "Stage".to_string(),
                                        vec![vec![
                                            "add".to_string(),
                                            "--".to_string(),
                                            file.clone(),
                                        ]],
                                    ));
                                }
                                if ui
                                    .add(button("Diff", false))
                                    .on_hover_text("Ver as diferenças deste arquivo")
                                    .clicked()
                                {
                                    diff = Some((file.clone(), staged, untracked));
                                }
                            });
                            label.on_hover_text(file);
                        });
                        ui.add_space(2.0);
                    }
                });
            if let Some((label, steps)) = job {
                self.run_git(&label, steps);
            }
            if let Some((file, staged, untracked)) = diff {
                self.load_diff(&file, staged, untracked);
            }
            if let Some((file, staged)) = discard {
                self.ask_discard(&file, staged);
            }
        }
        ui.add_space(16.0);

        section_title(ui, "Últimos commits");
        for (meta, subject) in &changes.commits {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [170.0, 16.0],
                    Label::new(
                        RichText::new(meta)
                            .font(theme::mono(10.5))
                            .color(theme::faint()),
                    )
                    .truncate(),
                );
                ui.add(
                    Label::new(
                        RichText::new(subject)
                            .font(theme::ui(12.0))
                            .color(theme::dim()),
                    )
                    .truncate(),
                );
            });
            ui.add_space(3.0);
        }
    }
}

impl Repos {
    /// Barra de ações do git: sincronizar, branch, stash, PR e pasta.
    fn git_actions(&mut self, ui: &mut Ui, changes: &Changes) {
        let s = |text: &str| -> String { text.to_string() };
        let mut job: Option<(String, Vec<Vec<String>>, Option<String>)> = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(button("Fetch", false))
                .on_hover_text("Busca atualizações do remoto e limpa referências antigas\ngit fetch --prune")
                .clicked()
            {
                job = Some((s("Fetch"), vec![vec![s("fetch"), s("--prune")]], None));
            }
            let pull = if changes.behind > 0 {
                format!("Pull ↓{}", changes.behind)
            } else {
                s("Pull")
            };
            if ui
                .add_enabled(changes.upstream, button(&pull, false))
                .on_hover_text("Baixa e aplica commits do remoto sem criar merge\ngit pull --ff-only")
                .clicked()
            {
                job = Some((s("Pull"), vec![vec![s("pull"), s("--ff-only")]], None));
            }
            let push = if !changes.upstream {
                s("Publicar branch")
            } else if changes.ahead > 0 {
                format!("Push ↑{}", changes.ahead)
            } else {
                s("Push")
            };
            if ui
                .add_enabled(!changes.current.is_empty(), button(&push, false))
                .on_hover_text("Envia os commits locais e vincula a branch ao remoto\ngit push -u origin HEAD")
                .clicked()
            {
                job = Some((
                    s("Push"),
                    vec![vec![s("push"), s("-u"), s("origin"), s("HEAD")]],
                    None,
                ));
            }
            if let Some(web) = &changes.web {
                if !changes.current.is_empty()
                    && ui
                        .add(button("Abrir PR", false))
                        .on_hover_text("Publica a branch e abre a página de novo PR no GitHub")
                        .clicked()
                {
                    let url = format!("{web}/compare/{}?expand=1", changes.current);
                    job = Some((
                        s("Publicando para o PR"),
                        vec![vec![s("push"), s("-u"), s("origin"), s("HEAD")]],
                        Some(url),
                    ));
                }
                if ui
                    .add(button("Ver PRs", false))
                    .on_hover_text("Abre a lista de Pull Requests deste repositório no navegador")
                    .clicked()
                {
                    github::open(&format!("{web}/pulls"));
                }
                if let Some(run) = &changes.ci {
                    let ci = run.ci();
                    let text = RichText::new(format!("{} · {}", ci.label(), run.workflow()))
                        .font(theme::ui(12.5))
                        .color(ci.color());
                    if ui
                        .add(
                            egui::Button::new(text)
                                .corner_radius(8)
                                .min_size(Vec2::new(0.0, 26.0)),
                        )
                        .on_hover_text("Última execução de CI desta branch · abrir no GitHub")
                        .clicked()
                    {
                        github::open(run.url());
                    }
                }
            }
            ui.separator();
            if ui
                .add_enabled(!changes.files.is_empty(), button("Stash", false))
                .on_hover_text("Guarda as alterações locais (inclusive arquivos novos) para limpar a área de trabalho\ngit stash push -u")
                .clicked()
            {
                job = Some((s("Stash"), vec![vec![s("stash"), s("push"), s("-u")]], None));
            }
            if ui
                .add_enabled(
                    changes.stashes > 0,
                    button(&format!("Stash pop · {}", changes.stashes), false),
                )
                .on_hover_text("Restaura o último stash salvo e o remove da pilha\ngit stash pop")
                .clicked()
            {
                job = Some((s("Stash pop"), vec![vec![s("stash"), s("pop")]], None));
            }
            if ui
                .add(button("Abrir pasta", false))
                .on_hover_text("Abre o diretório do repositório no gerenciador de arquivos")
                .clicked()
            {
                github::open(&changes.dir);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.new_branch)
                    .hint_text("nova branch a partir da atual")
                    .font(theme::mono(12.0))
                    .desired_width(260.0),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let name = self.new_branch.trim().to_string();
            // Sem espaço nem "-" inicial: o nome nunca vira opção do git.
            let valid =
                !name.is_empty() && !name.starts_with('-') && !name.contains(char::is_whitespace);
            if (ui
                .add_enabled(valid, button("Criar branch", false))
                .on_hover_text(
                    "Cria uma nova branch a partir da atual e muda para ela\ngit switch -c <nome>",
                )
                .clicked()
                || enter)
                && valid
            {
                self.new_branch.clear();
                job = Some((
                    format!("Criando {name}"),
                    vec![vec![s("switch"), s("-c"), name]],
                    None,
                ));
            }
        });
        if let Some((label, steps, url)) = job {
            self.run_git_then(&label, steps, url);
        }
    }

    fn clean_window(&mut self, ctx: &egui::Context) {
        let found = self.clean.lock().ok().and_then(|guard| guard.clone());
        let mut open = self.show_clean;
        let mut delete = None;
        let mut rescan = false;
        egui::Window::new("Limpeza de pastas geradas")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(600.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                let Some(found) = &found else {
                    ui.label(RichText::new("Calculando tamanhos…").color(theme::dim()));
                    return;
                };
                if found.is_empty() {
                    ui.label(
                        RichText::new("Nada para limpar nos repositórios varridos.")
                            .color(theme::dim()),
                    );
                    return;
                }
                let total: u64 = found.iter().map(|c| c.size).sum();
                ui.label(
                    RichText::new(format!(
                        "{} pasta(s) · {} no total",
                        found.len(),
                        crate::format::fmt_bytes(total)
                    ))
                    .color(theme::dim()),
                );
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .show(ui, |ui| {
                        egui::Grid::new("clean-grid")
                            .num_columns(4)
                            .striped(true)
                            .spacing([14.0, 6.0])
                            .show(ui, |ui| {
                                for item in found {
                                    let mut on = self.clean_pick.contains(&item.path);
                                    if ui.checkbox(&mut on, "").changed() {
                                        if on {
                                            self.clean_pick.insert(item.path.clone());
                                        } else {
                                            self.clean_pick.remove(&item.path);
                                        }
                                    }
                                    ui.label(RichText::new(&item.repo).font(theme::ui(12.5)));
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            item.path
                                                .file_name()
                                                .unwrap_or_default()
                                                .to_string_lossy(),
                                            item.kind
                                        ))
                                        .font(theme::mono(11.0))
                                        .color(theme::faint()),
                                    );
                                    ui.label(
                                        RichText::new(crate::format::fmt_bytes(item.size))
                                            .font(theme::mono(11.5)),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(10.0);
                let picked: Vec<&crate::modules::repos::clean::Candidate> = found
                    .iter()
                    .filter(|c| self.clean_pick.contains(&c.path))
                    .collect();
                let size: u64 = picked.iter().map(|c| c.size).sum();
                ui.horizontal(|ui| {
                    if ui.add(button("Marcar tudo", false)).clicked() {
                        self.clean_pick = found.iter().map(|c| c.path.clone()).collect();
                    }
                    if ui.add(button("Recalcular", false)).clicked() {
                        rescan = true;
                    }
                    let label = format!("Apagar selecionadas ({})", crate::format::fmt_bytes(size));
                    if ui
                        .add_enabled(!picked.is_empty(), button(&label, true))
                        .clicked()
                    {
                        delete = Some((picked.iter().map(|c| c.path.clone()).collect(), size));
                    }
                });
            });
        self.show_clean = open;
        if rescan {
            self.scan_clean();
        }
        if let Some((paths, size)) = delete {
            self.ask_clean(paths, size);
        }
    }

    fn worktrees_window(&mut self, ctx: &egui::Context, changes: &Changes) {
        let mut open = self.show_work;
        let mut remove = None;
        let mut editor = None;
        let mut create = None;
        egui::Window::new("Worktrees")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(620.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Uma worktree é uma pasta extra do mesmo repositório, em outra branch.",
                    )
                    .font(theme::ui(12.0))
                    .color(theme::dim()),
                );
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for tree in &changes.worktrees {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(if tree.branch.is_empty() {
                                            "(detached)"
                                        } else {
                                            &tree.branch
                                        })
                                        .font(theme::mono(11.5))
                                        .color(if tree.main {
                                            theme::accent()
                                        } else {
                                            theme::text()
                                        }),
                                    );
                                    ui.label(
                                        RichText::new(&tree.path)
                                            .font(theme::mono(10.5))
                                            .color(theme::faint()),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if tree.main {
                                        pill(ui, "principal", theme::dim(), theme::raised());
                                    } else {
                                        if ui.add(button("Remover", true)).clicked() {
                                            remove = Some(tree.path.clone());
                                        }
                                        if ui.add(button("Editor", false)).clicked() {
                                            editor = Some(tree.path.clone());
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                        }
                    });
                ui.add_space(8.0);
                section_title(ui, "Nova worktree");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.work_branch)
                            .hint_text("branch nova")
                            .font(theme::mono(12.0))
                            .desired_width(180.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.work_path)
                            .hint_text("pasta (padrão: ~/worktrees/<repo>-<branch>)")
                            .font(theme::mono(11.0))
                            .desired_width(300.0),
                    );
                });
                ui.add_space(6.0);
                let branch = self.work_branch.trim();
                let valid = !branch.is_empty()
                    && !branch.starts_with('-')
                    && !branch.contains(char::is_whitespace);
                if ui
                    .add_enabled(valid, button("Criar worktree", false))
                    .on_hover_text("Cria a pasta e muda a nova branch para ela\ngit worktree add -b <branch> <pasta>")
                    .clicked()
                {
                    create = Some((
                        self.work_branch.trim().to_string(),
                        self.work_path.trim().to_string(),
                    ));
                }
            });
        self.show_work = open;
        if let Some(path) = editor {
            self.open_editor(&path);
        }
        if let Some(path) = remove {
            self.ask_worktree_remove(&path);
        }
        if let Some((branch, path)) = create {
            self.work_branch.clear();
            self.work_path.clear();
            self.create_worktree(&changes.dir, &branch, &path);
        }
    }

    fn tasks_window(&mut self, ctx: &egui::Context, changes: &Changes) {
        let mut run = None;
        egui::Window::new("Tarefas do projeto")
            .open(&mut self.show_just)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Clique para rodar num terminal novo, na pasta do repositório.")
                        .font(theme::ui(12.0))
                        .color(theme::dim()),
                );
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .show(ui, |ui| {
                        for group in ["just", "npm", "make", "cargo"] {
                            let tasks: Vec<_> =
                                changes.tasks.iter().filter(|t| t.group == group).collect();
                            if tasks.is_empty() {
                                continue;
                            }
                            section_title(ui, group);
                            ui.horizontal_wrapped(|ui| {
                                for task in tasks {
                                    let hover = format!("{} {}", task.program, task.args.join(" "));
                                    if ui
                                        .add(button(&task.label, false))
                                        .on_hover_text(hover)
                                        .clicked()
                                    {
                                        run = Some(task.clone());
                                    }
                                }
                            });
                            ui.add_space(10.0);
                        }
                    });
            });
        if let Some(task) = run {
            self.run_task(&changes.dir, &task);
        }
    }
}

fn code_color(code: &str) -> Color32 {
    match code {
        "A" | "??" | "AM" | "AD" => theme::accent(),
        "D" | "DD" => theme::danger(),
        "M" | "MM" | "MD" => theme::text(),
        _ => theme::dim(),
    }
}

pub(super) fn button(label: &str, danger: bool) -> egui::Button<'static> {
    let color = if danger {
        theme::danger()
    } else {
        theme::text()
    };
    egui::Button::new(RichText::new(label).font(theme::ui(12.5)).color(color))
        .corner_radius(8)
        .min_size(Vec2::new(0.0, 26.0))
}

/// Favoritos primeiro, mantendo a ordem original dentro de cada grupo.
pub(super) fn favorites_first<'a, T>(
    items: &'a [T],
    favorites: &[String],
    key: impl Fn(&T) -> String,
) -> Vec<&'a T> {
    let mut sorted: Vec<&T> = items.iter().collect();
    sorted.sort_by_key(|item| !favorites.contains(&key(item)));
    sorted
}

pub(super) fn toggle_favorite(favorites: &mut Vec<String>, key: String) {
    if let Some(i) = favorites.iter().position(|f| *f == key) {
        favorites.remove(i);
    } else {
        favorites.push(key);
    }
}

/// Estrela clicável na borda direita da linha; devolve true se foi clicada.
pub(super) fn star(ui: &mut Ui, row: egui::Rect, id: egui::Id, on: bool) -> bool {
    let rect = egui::Rect::from_center_size(
        egui::pos2(row.right() - 16.0, row.center().y),
        Vec2::splat(22.0),
    );
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if on {
            "Remover dos favoritos"
        } else {
            "Favoritar (fixa no topo)"
        });
    let color = if on {
        theme::accent()
    } else if response.hovered() {
        theme::dim()
    } else {
        theme::hairline()
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        if on { "★" } else { "☆" },
        theme::ui(15.0),
        color,
    );
    response.clicked()
}

fn row(ui: &mut Ui, repo: &Repo, selected: bool, favorite: bool) -> (Response, bool) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if selected {
        ui.painter().rect_filled(rect, 8.0, theme::hover());
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, 8.0, theme::hover().gamma_multiply(0.55));
    }
    let dot = if repo.dirty == 0 {
        theme::faint()
    } else {
        theme::accent()
    };
    ui.painter()
        .circle_filled(egui::pos2(rect.left() + 14.0, rect.center().y), 3.5, dot);
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.top() + 9.0),
        egui::Align2::LEFT_TOP,
        &repo.name,
        theme::ui(13.0),
        theme::text(),
    );
    let mut subtitle = format!("{} · {}", repo.branch, elide(&repo.last, 36));
    if let Some(compose) = &repo.compose {
        subtitle.push_str(" · ");
        subtitle.push_str(compose);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.bottom() - 20.0),
        egui::Align2::LEFT_TOP,
        elide(&subtitle, 52),
        theme::mono(10.5),
        theme::faint(),
    );
    let mut right = if repo.dirty > 0 {
        format!("{} ±", repo.dirty)
    } else {
        "limpo".to_string()
    };
    if repo.ahead > 0 || repo.behind > 0 {
        right.push_str(&format!(" ↑{} ↓{}", repo.ahead, repo.behind));
    }
    ui.painter().text(
        egui::pos2(rect.right() - 34.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        right,
        theme::mono(10.5),
        theme::dim(),
    );
    let star_clicked = star(ui, rect, response.id.with("star"), favorite);
    (response, star_clicked)
}

fn elide(text: &str, max: usize) -> String {
    crate::format::elide(text, max)
}
