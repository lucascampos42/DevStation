//! Casca da janela: rail de módulos, cabeçalho, barra de status e área central.

use eframe::egui;
use egui::{
    Align, Color32, Frame, Layout, Margin, Response, RichText, Sense, Stroke, StrokeKind, Ui,
};

use crate::app::{App, Module};
use crate::theme;
use crate::ui::widgets::{kbd_chip, pill};

/// Versão do Cargo.toml, ex.: "v0.1.0".
pub(crate) const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

impl App {
    pub(crate) fn rail_panel(&mut self, ui: &mut Ui) {
        const COLLAPSED: f32 = 64.0;
        const EXPANDED: f32 = 196.0;
        let width = if self.rail_expanded {
            EXPANDED
        } else {
            COLLAPSED
        };
        let show_labels = self.rail_expanded;
        let label_alpha = ui
            .ctx()
            .animate_bool_responsive(egui::Id::unique("rail-label-fade"), self.rail_expanded);
        let inner = width - 24.0;
        egui::Panel::left("rail")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(12.0);
                    brand(ui, show_labels, label_alpha, inner);
                    ui.add_space(10.0);
                    if rail_toggle(ui, show_labels, label_alpha, inner).clicked() {
                        self.rail_expanded = !self.rail_expanded;
                    }
                    ui.add_space(12.0);
                    // Os módulos e Configurações só cabem na altura mínima da janela mais juntos.
                    if ui.available_height() < 570.0 {
                        ui.spacing_mut().item_spacing.y = 0.0;
                    }
                    let mut group = None;
                    for (index, module) in self.visible_modules().into_iter().enumerate() {
                        // Linha entre visão geral, desenvolvimento, periféricos e histórico.
                        if group.is_some_and(|current| current != module.group()) {
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(inner * 0.55, 1.0), Sense::hover());
                            ui.painter().hline(
                                rect.x_range(),
                                rect.center().y,
                                Stroke::new(1.0, theme::hairline()),
                            );
                            ui.add_space(10.0);
                        }
                        group = Some(module.group());
                        // Ctrl+1…9 e Ctrl+0 valem para os dez primeiros módulos visíveis.
                        let shortcut = if index < 10 {
                            Some((index + 1) % 10)
                        } else {
                            None
                        };
                        if module_button(
                            ui,
                            module,
                            shortcut,
                            self.module == module,
                            show_labels,
                            label_alpha,
                            inner,
                        )
                        .clicked()
                        {
                            self.module = module;
                        }
                        ui.add_space(3.0);
                    }
                    // Configurações no rodapé do menu.
                    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                        ui.add_space(12.0);
                        if module_button(
                            ui,
                            Module::Settings,
                            None,
                            self.module == Module::Settings,
                            show_labels,
                            label_alpha,
                            inner,
                        )
                        .clicked()
                        {
                            self.module = Module::Settings;
                        }
                    });
                });
                let rect = ui.max_rect();
                ui.painter().vline(
                    rect.right(),
                    rect.y_range(),
                    Stroke::new(1.0, theme::hairline()),
                );
            });
    }

    pub(crate) fn header_panel(&mut self, ui: &mut Ui) {
        egui::Panel::top("header")
            .exact_size(60.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                let panel_rect = ui.max_rect();
                let custom = !self.saved_decorations();
                if custom {
                    // Fundo arrastável; os widgets desenhados depois ficam por cima.
                    crate::ui::window::drag_area(ui, panel_rect);
                }
                let mut left_end = panel_rect.left() + 20.0;
                ui.horizontal_centered(|ui| {
                    ui.add_space(20.0);
                    ui.label(
                        RichText::new(self.module.title())
                            .font(theme::display(19.0))
                            .color(theme::text()),
                    );
                    left_end = ui.next_widget_position().x;

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if custom {
                            ui.add_space(8.0);
                            crate::ui::window::controls(ui);
                            ui.add_space(10.0);
                        } else {
                            ui.add_space(20.0);
                        }
                        let release = self.update.lock().ok().and_then(|guard| guard.clone());
                        if let Some(release) = release {
                            let text = RichText::new(format!("Nova versão {}", release.version))
                                .font(theme::ui(12.5))
                                .color(theme::accent());
                            if ui
                                .add(
                                    egui::Button::new(text)
                                        .fill(theme::lit(ui, theme::accent_soft()))
                                        .stroke(Stroke::NONE)
                                        .corner_radius(8),
                                )
                                .on_hover_text("Abrir a página da release no GitHub")
                                .clicked()
                            {
                                crate::proc::open_url(&release.url);
                            }
                            ui.add_space(10.0);
                        }
                        if theme_switch(ui, &mut self.theme) {
                            let ctx = self.ctx.clone();
                            ctx.set_theme(self.theme);
                            theme::apply_palette(&ctx, theme::resolve(&ctx, self.theme));
                            crate::ui::widgets::trigger_theme_sweep(&ctx);
                        }
                        if self.module == Module::Monitor {
                            ui.add_space(10.0);
                            let cores = self.monitor.core_count();
                            let label = if cores == 0 {
                                "—".to_string()
                            } else {
                                format!("{cores} núcleos")
                            };
                            pill(ui, &label, theme::accent(), theme::accent_soft());
                        }
                    });
                });

                let right_reserve = if self.module == Module::Monitor {
                    230.0
                } else {
                    140.0
                } + if custom { 110.0 } else { 0.0 };
                let max_w = (panel_rect.right() - right_reserve - left_end - 24.0).max(160.0);
                let trigger_w = (panel_rect.width() * 0.34).clamp(220.0, 380.0).min(max_w);
                let min_cx = left_end + 16.0 + trigger_w * 0.5;
                let max_cx = (panel_rect.right() - right_reserve - trigger_w * 0.5).max(min_cx);
                let cx = panel_rect.center().x.clamp(min_cx, max_cx);
                let trigger_rect = egui::Rect::from_center_size(
                    egui::pos2(cx, panel_rect.center().y),
                    egui::vec2(trigger_w, 34.0),
                );
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(trigger_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        if palette_trigger(ui, trigger_w).clicked() {
                            self.palette_open = true;
                            self.palette_focus = true;
                        }
                    },
                );

                ui.painter().hline(
                    panel_rect.x_range(),
                    panel_rect.bottom(),
                    Stroke::new(1.0, theme::hairline()),
                );
            });
    }

    pub(crate) fn status_panel(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("status")
            .exact_size(32.0)
            .frame(Frame::new().fill(theme::panel()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(22.0);
                    let mut summary = self.module.title().to_string();
                    if self.module == Module::Monitor {
                        summary.push_str(" · atualiza a cada 1 s");
                    }
                    ui.label(
                        RichText::new(summary)
                            .font(theme::mono(11.5))
                            .color(theme::faint()),
                    );
                    if self.module == Module::Monitor
                        && let Some(headline) = self.monitor.headline()
                    {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(headline)
                                .font(theme::mono(11.5))
                                .color(theme::dim()),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(22.0);
                        ui.label(
                            RichText::new(VERSION)
                                .font(theme::mono(11.5))
                                .color(theme::faint()),
                        );
                        // Com o resumo do Monitor, os atalhos só cabem em janela larga.
                        if ui.available_width() > 460.0 {
                            ui.add_space(14.0);
                            ui.label(
                                RichText::new(
                                    "Ctrl+0…9 troca de módulo · Ctrl+, configurações · Ctrl+R relê",
                                )
                                .font(theme::mono(11.5))
                                .color(theme::faint()),
                            );
                        }
                    });
                });
                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.x_range(),
                    rect.top(),
                    Stroke::new(1.0, theme::hairline()),
                );
            });
    }

    pub(crate) fn content_panel(&mut self, ui: &mut Ui) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::bg()).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                // Luz ambiente discreta no canto superior esquerdo para dar profundidade ao palco.
                let glow =
                    theme::accent().gamma_multiply(if theme::is_light() { 0.03 } else { 0.045 });
                ui.painter().circle_filled(
                    egui::pos2(rect.left() + 80.0, rect.top() + 20.0),
                    260.0,
                    glow.gamma_multiply(0.4),
                );
                ui.painter().circle_filled(
                    egui::pos2(rect.left() + 80.0, rect.top() + 20.0),
                    140.0,
                    glow.gamma_multiply(0.6),
                );
                match self.module {
                    Module::Settings => self.settings_ui(ui),
                    Module::Monitor => self.monitor.ui(ui),
                    Module::Docker => self.docker.ui(ui),
                    Module::Vms => self.vms.ui(ui),
                    Module::Keyboard => self.keyboard.ui(ui),
                    Module::Mouse => self.mouse.ui(ui),
                    Module::Rgb => self.rgb.ui(ui),
                    Module::System => {
                        system_page(
                            ui,
                            &mut self.system,
                            &mut self.tools,
                            &mut self.gpu,
                            &mut self.system_tab,
                        );
                    }
                    Module::Repos => self.repos.ui(ui),
                    Module::GitHub => self.repos.github.ui(ui),
                    Module::History => self.history.ui(ui),
                    Module::Services => self.services.ui(ui),
                }
                crate::ui::widgets::edge_shadow(ui.painter(), rect);
            });
    }
}

fn system_page(
    ui: &mut Ui,
    system: &mut crate::modules::system::System,
    tools: &mut crate::modules::tools::Tools,
    gpu: &mut crate::modules::gpu::Gpu,
    tab: &mut usize,
) {
    egui::Frame::new()
        .inner_margin(Margin {
            left: 22,
            right: 22,
            top: 14,
            bottom: 0,
        })
        .show(ui, |ui| {
            crate::ui::widgets::tabs(ui, &["Atualizações", "Ferramentas", "Logs", "GPU"], tab);
        });
    match *tab {
        1 => tools.ui(ui),
        2 => system.logs_ui(ui),
        3 => gpu.ui(ui),
        _ => {
            if *tab != 0 {
                *tab = 0;
            }
            system.ui(ui);
        }
    }
}

/// Marca do app no topo do rail: um quadrado na cor de destaque com a inicial.
/// Logo do app como textura, carregada uma vez. Usa o decodificador de PNG
/// que o eframe já traz para o ícone da janela.
fn logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    static LOGO: std::sync::OnceLock<egui::TextureHandle> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!(
            "../../assets/icons/hicolor/128x128/apps/devstation.png"
        ))
        .unwrap_or_default();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        ctx.load_texture("devstation-logo", image, egui::TextureOptions::LINEAR)
    })
    .clone()
}

fn brand(ui: &mut Ui, expanded: bool, alpha: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::hover());
    let icon = if expanded {
        egui::Rect::from_min_size(rect.min, egui::vec2(32.0, 32.0))
    } else {
        egui::Rect::from_center_size(rect.center(), egui::vec2(32.0, 32.0))
    };
    let texture = logo_texture(ui.ctx());
    ui.painter().image(
        texture.id(),
        icon,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
    if expanded {
        ui.painter().text(
            egui::pos2(icon.right() + 10.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "DevStation",
            theme::display(14.0),
            theme::text().gamma_multiply(alpha),
        );
    }
}

/// Gatilho clicável no cabeçalho para abrir a busca global (`Ctrl+K`).
fn palette_trigger(ui: &mut Ui, width: f32) -> Response {
    let response = Frame::new()
        .fill(theme::raised())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(12, 2))
        .shadow(theme::shadow_card())
        .show(ui, |ui| {
            ui.set_width((width - 24.0).max(120.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
                let c = icon_rect.center() - egui::vec2(1.0, 1.0);
                let stroke = Stroke::new(1.4, theme::faint());
                ui.painter().circle_stroke(c, 4.5, stroke);
                ui.painter()
                    .line_segment([c + egui::vec2(3.2, 3.2), c + egui::vec2(6.2, 6.2)], stroke);
                ui.add(
                    egui::Label::new(
                        RichText::new("Buscar módulo, repo, container…")
                            .font(theme::ui(12.5))
                            .color(theme::faint()),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    kbd_chip(ui, "Ctrl+K");
                });
            });
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Abrir busca global (Ctrl+K)");
    if response.hovered() {
        ui.painter().rect_stroke(
            response.rect,
            10.0,
            Stroke::new(1.0, theme::accent().gamma_multiply(0.5)),
            StrokeKind::Inside,
        );
    }
    response
}

/// Botão de recolher/expandir o menu; no modo recolhido fica só a seta.
fn rail_toggle(ui: &mut Ui, expanded: bool, alpha: f32, width: f32) -> Response {
    let hint = if expanded {
        "Recolher o menu"
    } else {
        "Expandir o menu"
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 28.0), Sense::click());
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint);
    if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, theme::hover());
    }
    let color = if response.hovered() {
        theme::text()
    } else {
        theme::faint()
    };
    let stroke = Stroke::new(1.5, color);
    let center = rect.center();
    if expanded {
        ui.painter().text(
            egui::pos2(rect.left() + 10.0, center.y),
            egui::Align2::LEFT_CENTER,
            "Recolher",
            theme::ui(11.5),
            color.gamma_multiply(alpha),
        );
        let x = rect.right() - 14.0;
        ui.painter().add(egui::Shape::line(
            vec![
                egui::pos2(x + 3.0, center.y - 5.0),
                egui::pos2(x - 2.0, center.y),
                egui::pos2(x + 3.0, center.y + 5.0),
            ],
            stroke,
        ));
    } else {
        ui.painter().add(egui::Shape::line(
            vec![
                egui::pos2(center.x - 3.0, center.y - 5.0),
                egui::pos2(center.x + 2.0, center.y),
                egui::pos2(center.x - 3.0, center.y + 5.0),
            ],
            stroke,
        ));
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, hint));
    response
}

fn module_button(
    ui: &mut Ui,
    module: Module,
    shortcut: Option<usize>,
    active: bool,
    expanded: bool,
    alpha: f32,
    width: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 38.0), Sense::click());
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(match (module, shortcut) {
            (Module::Settings, _) => format!("{}\n{} · Ctrl+,", module.title(), module.hint()),
            (_, Some(digit)) => format!("{}\n{} · Ctrl+{}", module.title(), module.hint(), digit),
            (_, None) => format!("{}\n{}", module.title(), module.hint()),
        });

    let bg = if active {
        Some(theme::accent_soft())
    } else if response.hovered() {
        Some(theme::hover())
    } else {
        None
    };
    if let Some(bg) = bg {
        ui.painter().rect_filled(rect, 9.0, bg);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            9.0,
            Stroke::new(1.5, theme::accent()),
            StrokeKind::Inside,
        );
    }
    let color = if active {
        theme::accent()
    } else if response.hovered() {
        theme::text()
    } else {
        theme::faint()
    };
    let icon_center = if expanded {
        egui::pos2(rect.left() + 20.0, rect.center().y)
    } else {
        rect.center()
    };
    module_icon(ui.painter(), icon_center, module, color);
    if expanded {
        ui.painter().text(
            egui::pos2(rect.left() + 38.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            module.title(),
            theme::ui(12.5),
            color.gamma_multiply(alpha),
        );
    }

    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, active, module.title())
    });
    response
}

/// Ícones desenhados à mão: nenhum depende de fonte com glifos especiais.
fn module_icon(painter: &egui::Painter, c: egui::Pos2, module: Module, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    match module {
        Module::Monitor => {
            // Linha de atividade dentro de uma moldura.
            let points = vec![
                egui::pos2(c.x - 8.0, c.y),
                egui::pos2(c.x - 4.0, c.y),
                egui::pos2(c.x - 2.0, c.y - 5.5),
                egui::pos2(c.x + 1.5, c.y + 5.5),
                egui::pos2(c.x + 4.0, c.y),
                egui::pos2(c.x + 8.0, c.y),
            ];
            painter.add(egui::Shape::line(points, stroke));
        }
        Module::Docker => {
            // Blocos de contêiner sobre uma linha de base.
            for (dx, dy) in [
                (-7.0, 1.0),
                (0.0, 1.0),
                (7.0, 1.0),
                (-3.5, -4.0),
                (3.5, -4.0),
            ] {
                let rect =
                    egui::Rect::from_center_size(c + egui::vec2(dx, dy), egui::vec2(5.0, 4.0));
                painter.rect_filled(rect, 1.0, color);
            }
            painter.line_segment(
                [
                    egui::pos2(c.x - 9.0, c.y + 5.5),
                    egui::pos2(c.x + 9.0, c.y + 5.5),
                ],
                stroke,
            );
        }
        Module::System => {
            // Caixa de pacote com uma seta para cima.
            let rect = egui::Rect::from_center_size(c, egui::vec2(15.0, 13.0));
            painter.rect_stroke(rect, 2.0, stroke, StrokeKind::Middle);
            painter.line_segment(
                [egui::pos2(c.x, c.y + 3.5), egui::pos2(c.x, c.y - 3.5)],
                stroke,
            );
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(c.x - 3.0, c.y - 0.5),
                    egui::pos2(c.x, c.y - 3.5),
                    egui::pos2(c.x + 3.0, c.y - 0.5),
                ],
                stroke,
            ));
        }
        Module::Repos => {
            // Ramo de Git: três commits ligados.
            let top = egui::pos2(c.x - 4.0, c.y - 5.5);
            let bottom = egui::pos2(c.x - 4.0, c.y + 5.5);
            let other = egui::pos2(c.x + 5.5, c.y - 5.5);
            painter.line_segment([top, bottom], stroke);
            painter.add(egui::Shape::line(
                vec![top, egui::pos2(c.x + 1.0, c.y - 1.5), other],
                stroke,
            ));
            for p in [top, bottom, other] {
                painter.circle(p, 2.2, theme::bg(), stroke);
            }
        }
        Module::GitHub => {
            // Pull request: dois commits e uma seta voltando para a base.
            let a = egui::pos2(c.x - 5.0, c.y - 6.0);
            let b = egui::pos2(c.x - 5.0, c.y + 6.0);
            let d = egui::pos2(c.x + 5.0, c.y + 6.0);
            painter.line_segment([a, b], stroke);
            painter.add(egui::Shape::line(
                vec![
                    d,
                    egui::pos2(c.x + 5.0, c.y - 3.0),
                    egui::pos2(c.x + 1.0, c.y - 3.0),
                ],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![
                    egui::pos2(c.x + 3.0, c.y - 5.5),
                    egui::pos2(c.x + 0.5, c.y - 3.0),
                    egui::pos2(c.x + 3.0, c.y - 0.5),
                ],
                stroke,
            ));
            for p in [a, b, d] {
                painter.circle(p, 2.2, theme::bg(), stroke);
            }
        }
        Module::Vms => {
            // Monitor com pé: uma máquina dentro da máquina.
            let screen =
                egui::Rect::from_center_size(c - egui::vec2(0.0, 2.0), egui::vec2(16.0, 11.0));
            painter.rect_stroke(screen, 2.0, stroke, StrokeKind::Middle);
            painter.line_segment(
                [egui::pos2(c.x, c.y + 3.5), egui::pos2(c.x, c.y + 6.5)],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 4.0, c.y + 6.5),
                    egui::pos2(c.x + 4.0, c.y + 6.5),
                ],
                stroke,
            );
        }
        Module::Keyboard => {
            // Moldura com teclas e a barra de espaço.
            let frame = egui::Rect::from_center_size(c, egui::vec2(18.0, 12.0));
            painter.rect_stroke(frame, 2.0, stroke, StrokeKind::Middle);
            for dx in [-5.0, 0.0, 5.0] {
                painter.circle_filled(c + egui::vec2(dx, -2.0), 1.2, color);
            }
            painter.line_segment(
                [c + egui::vec2(-4.0, 2.5), c + egui::vec2(4.0, 2.5)],
                stroke,
            );
        }
        Module::Mouse => {
            // Corpo arredondado, divisão dos botões e a roda.
            let body = egui::Rect::from_center_size(c, egui::vec2(11.0, 17.0));
            painter.rect_stroke(body, 5.5, stroke, StrokeKind::Middle);
            painter.line_segment([c - egui::vec2(0.0, 5.5), c - egui::vec2(0.0, 2.0)], stroke);
        }
        Module::Rgb => {
            // Fan: aro, cubo e pás.
            painter.circle_stroke(c, 8.0, stroke);
            painter.circle_filled(c, 1.8, color);
            for i in 0..3 {
                let a = i as f32 * std::f32::consts::TAU / 3.0;
                painter.line_segment(
                    [
                        c + egui::vec2(a.cos(), a.sin()) * 2.5,
                        c + egui::vec2((a + 0.7).cos(), (a + 0.7).sin()) * 6.0,
                    ],
                    stroke,
                );
            }
        }
        Module::Settings => {
            // Engrenagem: círculo com oito dentes.
            painter.circle_stroke(c, 4.5, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let dir = egui::vec2(a.cos(), a.sin());
                painter.line_segment([c + dir * 5.5, c + dir * 8.0], stroke);
            }
        }
        Module::History => {
            // Relógio: histórico.
            painter.circle_stroke(c, 7.0, stroke);
            painter.line_segment([c, egui::pos2(c.x, c.y - 4.0)], stroke);
            painter.line_segment([c, egui::pos2(c.x + 3.0, c.y + 1.5)], stroke);
        }
        Module::Services => {
            // Engrenagem/servidor: serviços.
            painter.circle_stroke(c, 6.0, stroke);
            painter.circle_stroke(c, 2.2, stroke);
        }
    }
}

/// Controle segmentado Sistema / Claro / Escuro, só com ícones e um destaque
/// que desliza até a opção ativa.
fn theme_switch(ui: &mut Ui, preference: &mut egui::ThemePreference) -> bool {
    use egui::ThemePreference as T;
    const OPTIONS: [(T, &str); 3] = [
        (T::System, "Seguir o sistema"),
        (T::Light, "Tema claro"),
        (T::Dark, "Tema escuro"),
    ];
    let seg = egui::vec2(32.0, 26.0);
    let pad = 3.0;
    let size = egui::vec2(seg.x * 3.0 + pad * 2.0, seg.y + pad * 2.0);
    let (outer, _) = ui.allocate_exact_size(size, Sense::hover());

    let painter = ui.painter();
    painter.rect(
        outer,
        10.0,
        theme::raised(),
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );

    let index = OPTIONS
        .iter()
        .position(|(v, _)| v == preference)
        .unwrap_or(0) as f32;
    let x = ui
        .ctx()
        .animate_value_with_time(egui::Id::unique("theme-switch"), index, 0.15);
    let slot =
        |i: f32| egui::Rect::from_min_size(outer.min + egui::vec2(pad + seg.x * i, pad), seg);
    ui.painter().rect_filled(slot(x), 7.0, theme::accent_soft());

    let mut changed = false;
    for (i, (value, hint)) in OPTIONS.into_iter().enumerate() {
        let rect = slot(i as f32);
        let response = ui
            .interact(rect, ui.scope_id().with(("theme", i)), Sense::click())
            .on_hover_text(hint)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let active = *preference == value;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, active, hint)
        });
        let color = if active {
            theme::accent()
        } else if response.hovered() {
            theme::text()
        } else {
            theme::faint()
        };
        // Fundo real atrás do ícone, para o recorte da lua não aparecer.
        let behind = if active {
            theme::raised().blend(theme::accent_soft())
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 7.0, theme::hover());
            theme::hover()
        } else {
            theme::raised()
        };
        theme_icon(ui.painter(), rect.center(), value, color, behind);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                7.0,
                Stroke::new(1.5, theme::accent()),
                StrokeKind::Inside,
            );
        }
        if response.clicked() && !active {
            *preference = value;
            changed = true;
        }
    }
    changed
}

fn theme_icon(
    painter: &egui::Painter,
    c: egui::Pos2,
    kind: egui::ThemePreference,
    color: Color32,
    behind: Color32,
) {
    use egui::{pos2, vec2};
    let stroke = Stroke::new(1.5, color);
    match kind {
        egui::ThemePreference::System => {
            let screen = egui::Rect::from_center_size(c - vec2(0.0, 1.5), vec2(14.0, 9.5));
            painter.rect_stroke(screen, 2.0, stroke, StrokeKind::Middle);
            painter.line_segment(
                [pos2(c.x - 3.5, c.y + 6.0), pos2(c.x + 3.5, c.y + 6.0)],
                stroke,
            );
            painter.line_segment([pos2(c.x, c.y + 3.5), pos2(c.x, c.y + 6.0)], stroke);
        }
        egui::ThemePreference::Light => {
            painter.circle_stroke(c, 3.3, stroke);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                painter.line_segment([c + d * 5.6, c + d * 7.4], stroke);
            }
        }
        egui::ThemePreference::Dark => {
            // Lua crescente: disco cheio menos um disco deslocado na cor de fundo.
            painter.circle_filled(c, 6.0, color);
            painter.circle_filled(c + vec2(3.2, -2.6), 5.0, behind);
        }
    }
}
