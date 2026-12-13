//! Tela do teclado: o desenho com as teclas para marcar e os ajustes delas.

use std::collections::BTreeMap;

use eframe::egui;
use egui::{Align2, Color32, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Ui};

use super::layout::{self, FN, HEIGHT, KEYS, WIDTH};
use super::wired::{self, Family, Look, MODELS, Model, Order};
use super::{Change, Keyboard, Keys, Light, MAX_LEVEL, Mode, SENSITIVITY, TRAVEL, factory};
use crate::theme;
use crate::ui::widgets::{brackets, glow, hint, hud_card, outlined, pill, primary, tabs};

/// Só a interface de configuração (`:1.2` no K686, `:1.1` nos demais): a `:1.0`
/// carrega o que se digita.
const UDEV: &str = r#"printf '%s\n' 'SUBSYSTEM=="hidraw", DEVPATH=="*:1.2/0003:2E3C:C365.*", TAG+="uaccess"' 'SUBSYSTEM=="hidraw", DEVPATH=="*:1.1/0003:0C45:5[012]04.*", TAG+="uaccess"' 'SUBSYSTEM=="hidraw", DEVPATH=="*:1.1/0003:046D:C33*", TAG+="uaccess"' 'SUBSYSTEM=="hidraw", DEVPATH=="*:1.1/0003:046D:C342.*", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/60-devstation-teclado.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw"#;

const ACTUATION: usize = 0;
const FUNCTION: usize = 1;
const COLOR: usize = 2;
const LIGHTING: usize = 3;

const MODES: [(u8, &str); 15] = [
    (0, "Fixo"),
    (1, "Respiração"),
    (2, "Onda"),
    (3, "Neon"),
    (4, "Radar"),
    (6, "Reativo"),
    (7, "Aurora"),
    (8, "Ondulação"),
    (9, "Cintilação"),
    (10, "Cor por tecla"),
    (11, "Cruz"),
    (12, "Resposta à velocidade"),
    (14, "Ondulação automática"),
    (15, "Listras"),
    (16, "Fogos de artifício"),
];

/// Teclas de cada jogo, pelos controles padrão, em código USB.
const PRESETS: [(&str, &str, &[u8]); 3] = [
    ("WASD", "Movimento", &[0x1A, 0x04, 0x16, 0x07]),
    (
        "Dota 2",
        "Habilidades: Q W E R S D. Itens: Z X C V B N F1 F2",
        &[
            0x14, 0x1A, 0x08, 0x15, 0x16, 0x07, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x3A, 0x3B,
        ],
    ),
    (
        "PUBG",
        "WASD, Q E R F G, Z X C V B, 1 a 5, Tab, M, Espaço, Shift, Ctrl e Alt",
        &[
            0x1A, 0x04, 0x16, 0x07, 0x14, 0x08, 0x15, 0x09, 0x0A, 0x1D, 0x1B, 0x06, 0x19, 0x05,
            0x1E, 0x1F, 0x20, 0x21, 0x22, 0x2B, 0x10, 0x2C, 0xE1, 0xE0, 0xE2,
        ],
    ),
];

/// Funções que o K686 não tem em tecla própria, no formato do firmware.
const EXTRAS: [(&str, [u8; 4]); 31] = [
    ("Home", [0, 0x4A, 0, 0]),
    ("End", [0, 0x4D, 0, 0]),
    ("Print Screen", [0, 0x46, 0, 0]),
    ("Scroll Lock", [0, 0x47, 0, 0]),
    ("Pause", [0, 0x48, 0, 0]),
    ("Menu", [0, 0x65, 0, 0]),
    ("/ ? (ABNT2)", [0, 0x87, 0, 0]),
    ("F13", [0, 0x68, 0, 0]),
    ("F14", [0, 0x69, 0, 0]),
    ("F15", [0, 0x6A, 0, 0]),
    ("F16", [0, 0x6B, 0, 0]),
    ("F17", [0, 0x6C, 0, 0]),
    ("F18", [0, 0x6D, 0, 0]),
    ("F19", [0, 0x6E, 0, 0]),
    ("F20", [0, 0x6F, 0, 0]),
    ("F21", [0, 0x70, 0, 0]),
    ("F22", [0, 0x71, 0, 0]),
    ("F23", [0, 0x72, 0, 0]),
    ("F24", [0, 0x73, 0, 0]),
    ("Aumentar volume", [7, 0x10, 0, 0]),
    ("Diminuir volume", [7, 0x11, 0, 0]),
    ("Mudo", [7, 0x12, 0, 0]),
    ("Tocar/pausar", [7, 0x13, 0, 0]),
    ("Próxima faixa", [7, 0x14, 0, 0]),
    ("Faixa anterior", [7, 0x15, 0, 0]),
    ("Calculadora", [7, 0x32, 0, 0]),
    ("Mouse: esquerdo", [0x12, 0, 1, 0]),
    ("Mouse: direito", [0x12, 0, 2, 0]),
    ("Mouse: meio", [0x12, 0, 4, 0]),
    ("Mouse: avançar", [0x12, 0, 8, 0]),
    ("Mouse: voltar", [0x12, 0, 0x10, 0]),
];

/// Nome completo da função de fábrica: distingue o numérico e os pares esquerda/direita.
fn full_name(key: &layout::Key) -> String {
    match key.usage {
        0x53..=0x63 => format!("Num {}", key.label),
        0xE0..=0xE3 => format!("{} esquerdo", key.label),
        0xE4..=0xE7 => format!("{} direito", key.label),
        _ => key.label.to_string(),
    }
}

/// Código USB e nome das teclas, sem as modificadoras.
pub(in crate::modules) fn usb_keys() -> Vec<(u8, String)> {
    let own = KEYS
        .iter()
        .filter(|key| key.usage < 0xE0)
        .map(|key| (key.usage, full_name(key)));
    let extras = EXTRAS
        .iter()
        .filter(|(_, entry)| entry[0] == 0)
        .map(|(name, entry)| (entry[1], (*name).to_string()));
    own.chain(extras).collect()
}

fn action_name(entry: [u8; 4]) -> String {
    if let Some((name, _)) = EXTRAS.iter().find(|(_, extra)| *extra == entry) {
        return (*name).to_string();
    }
    KEYS.iter()
        .find(|key| factory(key) == entry)
        .map_or_else(|| "Outra".to_string(), full_name)
}

fn millimeters(raw: u16) -> f64 {
    f64::from(raw) / 100.0
}

impl Keyboard {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        if !self.loaded {
            self.refresh();
        }
        let Ok((board, other, message, denied, busy)) = self.state.lock().map(|s| {
            (
                s.board.clone(),
                s.other,
                s.message.clone(),
                s.denied,
                s.busy,
            )
        }) else {
            return;
        };
        if !busy && board != self.seen {
            self.seen.clone_from(&board);
            self.light = board.as_ref().map(|board| board.light);
        }

        let mut reload = false;
        let mut change = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(22, 14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(board) = &board {
                                ui.label(
                                    RichText::new(&board.name)
                                        .font(theme::display(18.0))
                                        .color(theme::text()),
                                );
                                pill(ui, &board.firmware, theme::accent(), theme::accent_soft());
                            } else if let Some(model) = other {
                                ui.label(
                                    RichText::new(model.name)
                                        .font(theme::display(18.0))
                                        .color(theme::text()),
                                );
                            }
                            reload = ui
                                .add_enabled(!busy, outlined("Recarregar"))
                                .clicked();
                            if busy {
                                ui.spinner();
                            }
                            if let Some(message) = &message {
                                hint(ui, message);
                            }
                        });
                        ui.add_space(12.0);

                        if denied {
                            hint(
                                ui,
                                "O sistema não deixa o app abrir o teclado. Rode este comando uma vez e recarregue:",
                            );
                            ui.label(RichText::new(UDEV).font(theme::mono(11.0)));
                            if ui.button("Copiar comando").clicked() {
                                ui.ctx().copy_text(UDEV.to_string());
                            }
                        } else if board.is_none() && other.is_none() && message.is_none() && !busy {
                            hint(
                                ui,
                                "Nenhum teclado compatível ligado por cabo. Modelos que o app conhece:",
                            );
                            let mut names: Vec<&str> =
                                MODELS.iter().map(|model| model.name).collect();
                            names.dedup();
                            hint(ui, &format!("Redragon K686, {}", names.join(", ")));
                        }
                        if board.is_none()
                            && let Some(model) = other
                        {
                            change = self
                                .wired
                                .ui(ui, model, busy)
                                .map(|order| Change::Wired(model, order));
                        }

                        let Some(board) = &board else {
                            return;
                        };
                        if let Some(keys) = &board.keys {
                            stats(ui, keys, board.light);
                            ui.add_space(12.0);
                            let before = self.tab;
                            tabs(
                                ui,
                                &["Atuação", "Função das teclas", "Cor por tecla", "Iluminação"],
                                &mut self.tab,
                            );
                            // Teclas marcadas para pintar não devem receber atuação por engano.
                            if self.tab != before {
                                self.selected.clear();
                            }
                            ui.add_space(8.0);
                            let light = self.light.unwrap_or(board.light);
                            self.draw_keys(ui, keys, light);
                            ui.add_space(14.0);
                            if self.tab != LIGHTING {
                                change = self.keys_ui(ui, busy);
                                return;
                            }
                        } else {
                            hint(
                                ui,
                                "Ainda não conheço as teclas deste modelo: só a iluminação está disponível.",
                            );
                            ui.add_space(12.0);
                        }
                        if let Some(light) = &mut self.light
                            && hud_card(ui, |ui| light_ui(ui, board.light, light, busy))
                        {
                            change = Some(Change::Light(*light));
                        }
                    });
            });

        if reload {
            self.refresh();
        } else if change.is_some() {
            self.spawn(change);
        }
    }

    /// Seleção e o ajuste da aba para as teclas marcadas.
    fn keys_ui(&mut self, ui: &mut Ui, busy: bool) -> Option<Change> {
        let ready = !busy && !self.selected.is_empty();
        let mut apply = false;
        ui.horizontal(|ui| {
            if ui.add(outlined("Todas")).clicked() {
                self.selected = KEYS.iter().map(|key| key.index).collect();
            }
            // Os jogos são só para pintar; WASD serve a qualquer ajuste.
            let shown = if self.tab == COLOR { PRESETS.len() } else { 1 };
            for (name, detail, usages) in &PRESETS[..shown] {
                if ui.add(outlined(name)).on_hover_text(*detail).clicked() {
                    self.selected = preset(usages);
                }
            }
            if ui.add(outlined("Desmarcar")).clicked() {
                self.selected.clear();
            }
            hint(
                ui,
                &match self.selected.len() {
                    0 => "Clique nas teclas que quer ajustar.".to_string(),
                    1 => "1 tecla marcada".to_string(),
                    count => format!("{count} teclas marcadas"),
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = if self.tab == COLOR {
                    "Aplicar cores"
                } else {
                    "Aplicar nas marcadas"
                };
                apply = primary(ui, ready, text);
            });
        });
        ui.add_space(12.0);

        hud_card(ui, |ui| match self.tab {
            ACTUATION => {
                let trigger = self.trigger;
                ui.horizontal_top(|ui| {
                    gauge(ui, trigger);
                    ui.add_space(22.0);
                    ui.vertical(|ui| self.trigger_ui(ui));
                });
            }
            FUNCTION => self.action_ui(ui),
            _ => {
                ui.horizontal(|ui| {
                    hint(ui, "Cor");
                    ui.color_edit_button_srgb(&mut self.color);
                    ui.add_space(18.0);
                    hint(ui, "Demais teclas");
                    ui.visuals_mut().selection.bg_fill = theme::accent_soft();
                    ui.selectable_value(&mut self.rest, Some([255; 3]), "Brancas");
                    ui.selectable_value(&mut self.rest, Some([0; 3]), "Desligadas");
                    ui.selectable_value(&mut self.rest, None, "Manter como estão");
                });
                ui.add_space(6.0);
                hint(
                    ui,
                    "O desenho já mostra como vai ficar. Aplicar grava e liga o efeito \"Cor por tecla\".",
                );
            }
        });
        if !apply {
            return None;
        }
        let selected = self.selected.iter().copied().collect();
        Some(match self.tab {
            ACTUATION => Change::Trigger(selected, self.trigger),
            FUNCTION => Change::Map(selected, self.action),
            _ => Change::Color(selected, self.color, self.rest),
        })
    }

    /// Teclado sobre uma base iluminada. Na atuação cada tecla enche conforme o
    /// curso; nas abas de cor ela acende na cor que tem.
    fn draw_keys(&mut self, ui: &mut Ui, keys: &Keys, light: Light) {
        const EDGE: f32 = 20.0;
        let scale = ((ui.available_width() - EDGE * 2.0) / WIDTH).clamp(0.9, 1.5);
        let (base, _) = ui.allocate_exact_size(
            egui::vec2(WIDTH, HEIGHT) * scale + egui::Vec2::splat(EDGE * 2.0),
            Sense::hover(),
        );
        glow(
            ui.painter(),
            base.shrink(6.0),
            14,
            26,
            theme::accent().gamma_multiply(0.28),
        );
        ui.painter().rect(
            base,
            14.0,
            theme::panel(),
            Stroke::new(1.0, theme::accent().gamma_multiply(0.35)),
            StrokeKind::Inside,
        );
        // Malha de pontos, como numa placa de circuito.
        let dot = theme::accent().gamma_multiply(0.14);
        for row in 1..(base.height() / 16.0) as i32 {
            for column in 1..(base.width() / 16.0) as i32 {
                let at = base.min + egui::vec2(column as f32, row as f32) * 16.0;
                ui.painter().circle_filled(at, 0.8, dot);
            }
        }
        brackets(ui.painter(), base, 14.0);

        // Só vale o arraste que começou no desenho: puxar um controle de baixo ou a
        // janela de cor por cima das teclas não marca nada.
        let here = |pos: egui::Pos2| {
            base.contains(pos) && ui.ctx().layer_id_at(pos) == Some(ui.layer_id())
        };
        let drag_pos = if self.tab != LIGHTING
            && ui.input(|i| i.pointer.primary_down() && i.pointer.is_decidedly_dragging())
            && ui.input(|i| i.pointer.press_origin()).is_some_and(here)
        {
            ui.input(|i| i.pointer.interact_pos())
                .filter(|pos| here(*pos))
        } else {
            None
        };

        for (key, trigger) in KEYS.iter().zip(&keys.triggers) {
            let [x, y, w, h] = key.rect;
            let rect = egui::Rect::from_min_size(
                base.min + egui::Vec2::splat(EDGE) + egui::vec2(x, y) * scale,
                egui::vec2(w, h) * scale,
            );
            let entry = keys.entry(key);
            let changed = entry != factory(key) && key.usage != FN;
            let name = full_name(key);
            let selectable = self.tab != LIGHTING;
            let sense = if selectable {
                Sense::click()
            } else {
                Sense::hover()
            };
            let mut response = ui
                .interact(rect, ui.scope_id().with(("tecla", key.index)), sense)
                .on_hover_ui(|ui| {
                    ui.label(&name);
                    ui.label(format!("Atuação: {}", travel_text(trigger.travel)));
                    if changed {
                        ui.label(format!("Função: {}", action_name(entry)));
                    }
                });
            if selectable {
                response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            if response.clicked() && !self.selected.remove(&key.index) {
                // O ajuste parte do que a primeira tecla já tem; as seguintes entram
                // sem desfazer o que já foi escolhido.
                if self.selected.is_empty() {
                    self.trigger = *trigger;
                    self.action = changed.then_some(entry);
                }
                self.selected.insert(key.index);
            } else if drag_pos.is_some_and(|pos| rect.contains(pos)) {
                self.selected.insert(key.index);
            }
            let selected = selectable && self.selected.contains(&key.index);
            if selectable {
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::CheckBox, true, selected, &name)
                });
            }

            let lit = match self.tab {
                // Com teclas marcadas, mostra como vai ficar ao aplicar.
                COLOR if selected => Some(self.color),
                COLOR if !self.selected.is_empty() => {
                    Some(self.rest.unwrap_or(keys.color(key.index)))
                }
                COLOR => Some(keys.color(key.index)),
                LIGHTING => Some(light_color(keys, light, key)),
                _ => None,
            }
            .filter(|color| *color != [0; 3])
            .map(|[r, g, b]| Color32::from_rgb(r, g, b));

            let shadow = egui::Shadow {
                offset: [0, 2],
                blur: 5,
                spread: 0,
                color: theme::shadow_color(0x40, 170),
            };
            ui.painter().add(shadow.as_shape(rect, 6));
            if let Some(color) = lit {
                glow(ui.painter(), rect, 6, 10, color.gamma_multiply(0.5));
            }
            if selected {
                glow(
                    ui.painter(),
                    rect,
                    6,
                    12,
                    theme::accent().gamma_multiply(0.7),
                );
            }
            let hovered = selectable && response.hovered();
            let fill = if hovered {
                theme::hover()
            } else {
                theme::raised()
            };
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            painter.rect_filled(rect, 6.0, fill);
            if let Some(color) = lit {
                painter.rect_filled(rect, 6.0, color.gamma_multiply(0.28));
            }
            if self.tab == ACTUATION {
                let depth = f32::from(trigger.travel) / f32::from(*TRAVEL.end());
                let top = rect.bottom() - rect.height() * depth.min(1.0);
                let level = egui::Rect::from_min_max(egui::pos2(rect.left(), top), rect.max);
                // Recorta o nível na própria tecla arredondada.
                painter
                    .with_clip_rect(level.intersect(painter.clip_rect()))
                    .rect_filled(rect, 6.0, theme::accent().gamma_multiply(0.20));
                painter.hline(
                    rect.x_range().shrink(3.0),
                    top,
                    Stroke::new(1.0, theme::accent().gamma_multiply(0.75)),
                );
            }
            let border = if selected || response.has_focus() {
                Stroke::new(1.5, theme::accent())
            } else if let Some(color) = lit {
                Stroke::new(1.0, color.gamma_multiply(0.8))
            } else if changed && self.tab == FUNCTION {
                Stroke::new(1.0, theme::accent().gamma_multiply(0.7))
            } else {
                Stroke::new(1.0, theme::hairline())
            };
            painter.rect_stroke(rect, 6.0, border, StrokeKind::Inside);

            // Uma linha de texto fica no meio; com valor embaixo, a legenda sobe.
            let below = match self.tab {
                ACTUATION => Some((
                    decimal(millimeters(trigger.travel)),
                    theme::mono(8.5 * scale),
                )),
                FUNCTION if changed => Some((action_name(entry), theme::ui(8.5 * scale))),
                _ => None,
            };
            let lift = if below.is_some() { 6.0 * scale } else { 0.0 };
            painter.text(
                rect.center() - egui::vec2(0.0, lift),
                Align2::CENTER_CENTER,
                key.label,
                theme::ui(10.5 * scale),
                theme::text(),
            );
            if let Some((text, font)) = below {
                let color = if self.tab == FUNCTION || trigger.mode != Mode::Fixed {
                    theme::accent()
                } else {
                    theme::dim()
                };
                painter.text(
                    rect.center() + egui::vec2(0.0, 8.0 * scale),
                    Align2::CENTER_CENTER,
                    text,
                    font,
                    color,
                );
            }
        }
    }

    fn trigger_ui(&mut self, ui: &mut Ui) {
        let trigger = &mut self.trigger;
        egui::Grid::new("atuação")
            .num_columns(2)
            .spacing([18.0, 10.0])
            .show(ui, |ui| {
                hint(ui, "Ponto de atuação");
                distance(ui, &mut trigger.travel, &TRAVEL);
                ui.end_row();

                hint(ui, "Modo");
                ui.horizontal(|ui| {
                    ui.visuals_mut().selection.bg_fill = theme::accent_soft();
                    ui.selectable_value(&mut trigger.mode, Mode::Fixed, "Ponto fixo");
                    ui.selectable_value(&mut trigger.mode, Mode::Rapid, "Rapid trigger");
                    ui.selectable_value(
                        &mut trigger.mode,
                        Mode::RapidSplit,
                        "Rapid trigger separado",
                    );
                });
                ui.end_row();

                if trigger.mode != Mode::Fixed {
                    let split = trigger.mode == Mode::RapidSplit;
                    hint(
                        ui,
                        if split {
                            "Descer para acionar"
                        } else {
                            "Sensibilidade"
                        },
                    );
                    distance(ui, &mut trigger.press, &SENSITIVITY);
                    ui.end_row();
                    if split {
                        hint(ui, "Subir para soltar");
                        distance(ui, &mut trigger.release, &SENSITIVITY);
                        ui.end_row();
                    }
                }
            });
        ui.add_space(6.0);
        hint(
            ui,
            if self.trigger.mode == Mode::Fixed {
                "Quanto a tecla desce até registrar. Menor é mais rápido, mas registra toques acidentais."
            } else {
                "Depois de passar do ponto de atuação, a tecla solta assim que sobe e reaciona assim que desce o tanto escolhido."
            },
        );
        hint(
            ui,
            "Não exige recalibração: a altura é salva direto na curva já calibrada do teclado (recalibre só se trocar switches ou atualizar o firmware).",
        );
        ui.add_space(6.0);
        if ui
            .add(outlined("Padrão de fábrica (1,70 mm)"))
            .on_hover_text("Volta o rascunho para Ponto fixo em 1,70 mm")
            .clicked()
        {
            self.trigger = super::Trigger {
                mode: Mode::Fixed,
                travel: 170,
                press: 50,
                release: 50,
            };
        }
    }

    fn action_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            hint(ui, "Passa a ser");
            let current = self
                .action
                .map_or_else(|| "Função de fábrica".to_string(), action_name);
            egui::ComboBox::from_id_salt("função da tecla")
                .selected_text(current)
                .width(220.0)
                .height(320.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.action, None, "Função de fábrica");
                    for (name, entry) in EXTRAS {
                        ui.selectable_value(&mut self.action, Some(entry), name);
                    }
                    for key in KEYS.iter().filter(|key| key.usage != FN) {
                        ui.selectable_value(&mut self.action, Some(factory(key)), full_name(key));
                    }
                });
        });
        ui.add_space(6.0);
        hint(
            ui,
            "Fica gravado no teclado e vale em qualquer computador. A tecla Fn não muda.",
        );
    }
}

fn preset(usages: &[u8]) -> std::collections::BTreeSet<usize> {
    KEYS.iter()
        .filter(|key| usages.contains(&key.usage))
        .map(|key| key.index)
        .collect()
}

/// Cor aproximada da tecla com a iluminação escolhida, sem a animação.
fn light_color(keys: &Keys, light: Light, key: &layout::Key) -> [u8; 3] {
    let color = if light.power != 0 {
        [0; 3]
    } else if light.mode == 10 {
        keys.color(key.index)
    } else if light.rainbow != 0 {
        egui::ecolor::Hsva::new(key.rect[0] / WIDTH * 0.85, 0.9, 1.0, 1.0).to_srgb()
    } else {
        light.color
    };
    let level = f32::from(light.brightness.min(MAX_LEVEL)) / f32::from(MAX_LEVEL);
    color.map(|channel| (f32::from(channel) * level) as u8)
}

fn travel_text(raw: u16) -> String {
    format!("{} mm", decimal(millimeters(raw)))
}

fn decimal(value: f64) -> String {
    format!("{value:.2}").replace('.', ",")
}

/// Resumo do que está gravado no teclado.
fn stats(ui: &mut Ui, keys: &Keys, light: Light) {
    let travels = keys.triggers.iter().map(|trigger| trigger.travel);
    let (low, high) = (
        travels.clone().min().unwrap_or_default(),
        travels.max().unwrap_or_default(),
    );
    let rapid = keys
        .triggers
        .iter()
        .filter(|trigger| trigger.mode != Mode::Fixed)
        .count();
    let remapped = KEYS
        .iter()
        .filter(|key| key.usage != FN && keys.entry(key) != factory(key))
        .count();
    let items = [
        (
            "ATUAÇÃO",
            if low == high {
                travel_text(low)
            } else {
                format!(
                    "{} a {}",
                    travel_text(low).replace(" mm", ""),
                    travel_text(high)
                )
            },
        ),
        ("RAPID TRIGGER", format!("{rapid} de {}", KEYS.len())),
        ("TECLAS TROCADAS", remapped.to_string()),
        ("EFEITO", mode_name(light.mode)),
    ];
    ui.columns(items.len(), |columns| {
        for (ui, (label, value)) in columns.iter_mut().zip(items) {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 52.0), Sense::hover());
            ui.painter().add(theme::shadow_card().as_shape(rect, 10));
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            painter.rect(
                rect,
                10.0,
                theme::raised(),
                Stroke::new(1.0, theme::hairline()),
                StrokeKind::Inside,
            );
            let bar = egui::Rect::from_center_size(
                rect.left_center() + egui::vec2(10.0, 0.0),
                egui::vec2(3.0, 28.0),
            );
            painter.rect_filled(bar, 1.5, theme::accent());
            painter.text(
                rect.left_top() + egui::vec2(20.0, 9.0),
                Align2::LEFT_TOP,
                label,
                theme::mono(9.5),
                theme::faint(),
            );
            painter.text(
                rect.left_bottom() + egui::vec2(20.0, -8.0),
                Align2::LEFT_BOTTOM,
                value,
                theme::display(15.0),
                theme::text(),
            );
        }
    });
}

/// Corte do curso da tecla: quanto ela desce até acionar e, no rapid trigger,
/// a faixa em que solta e reaciona.
fn gauge(ui: &mut Ui, trigger: super::Trigger) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(230.0, 170.0), Sense::hover());
    let painter = ui.painter();
    let track = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 34.0, rect.top() + 8.0),
        egui::pos2(rect.left() + 62.0, rect.bottom() - 8.0),
    );
    let at = |raw: f32| track.top() + track.height() * raw / f32::from(*TRAVEL.end());
    painter.rect(
        track,
        6.0,
        theme::bg(),
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Outside,
    );
    for step in 0..=6 {
        let y = at(step as f32 * 50.0);
        let whole = step % 2 == 0;
        painter.hline(
            (track.left() - if whole { 10.0 } else { 6.0 })..=(track.left() - 3.0),
            y,
            Stroke::new(1.0, theme::faint()),
        );
        if whole {
            painter.text(
                egui::pos2(track.left() - 14.0, y),
                Align2::RIGHT_CENTER,
                (step / 2).to_string(),
                theme::mono(10.0),
                theme::faint(),
            );
        }
    }
    let y = at(f32::from(trigger.travel));
    let pressed = egui::Rect::from_min_max(track.min, egui::pos2(track.right(), y));
    painter.rect_filled(pressed, 6.0, theme::accent().gamma_multiply(0.25));
    if trigger.mode != Mode::Fixed {
        let trigger = trigger.normalized();
        let band = egui::Rect::from_min_max(
            egui::pos2(
                track.right() + 5.0,
                at(f32::from(trigger.travel.saturating_sub(trigger.release))),
            ),
            egui::pos2(
                track.right() + 9.0,
                at(f32::from(
                    (trigger.travel + trigger.press).min(*TRAVEL.end()),
                )),
            ),
        );
        painter.rect_filled(band, 2.0, theme::accent());
    }
    let line = egui::Rect::from_min_max(
        egui::pos2(track.left() - 3.0, y - 1.0),
        egui::pos2(track.right() + 14.0, y + 1.0),
    );
    glow(painter, line, 1, 10, theme::accent().gamma_multiply(0.8));
    painter.rect_filled(line, 1.0, theme::accent());

    let text = egui::pos2(track.right() + 28.0, rect.center().y);
    painter.text(
        text,
        Align2::LEFT_BOTTOM,
        decimal(millimeters(trigger.travel)),
        theme::display(40.0),
        theme::text(),
    );
    painter.text(
        text + egui::vec2(2.0, 4.0),
        Align2::LEFT_TOP,
        "MM ATÉ ACIONAR",
        theme::mono(10.0),
        theme::accent(),
    );
}

fn mode_name(mode: u8) -> String {
    MODES
        .iter()
        .find(|(id, _)| *id == mode)
        .map_or_else(|| format!("Efeito {mode}"), |(_, name)| (*name).to_string())
}

/// Controle em milímetros sobre um valor em centésimos.
fn distance(ui: &mut Ui, value: &mut u16, range: &std::ops::RangeInclusive<u16>) {
    let limits = millimeters(*range.start())..=millimeters(*range.end());
    ui.add(
        egui::Slider::from_get_set(limits, |new| {
            if let Some(new) = new {
                *value = (new * 100.0).round() as u16;
            }
            millimeters(*value)
        })
        .step_by(0.01)
        .custom_formatter(|value, _| decimal(value))
        .custom_parser(|text| text.trim().replace(',', ".").parse().ok())
        .suffix(" mm"),
    );
}

/// `true` quando é para aplicar. Há botão, em vez de aplicar a cada arraste,
/// porque cada escrita fica gravada no teclado.
fn light_ui(ui: &mut Ui, current: Light, light: &mut Light, busy: bool) -> bool {
    egui::Grid::new("iluminação")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            hint(ui, "Efeito");
            egui::ComboBox::from_id_salt("efeito do teclado")
                .selected_text(mode_name(light.mode))
                .width(220.0)
                .show_ui(ui, |ui| {
                    for (mode, name) in MODES {
                        ui.selectable_value(&mut light.mode, mode, name);
                    }
                });
            ui.end_row();

            hint(ui, "Brilho");
            ui.add(egui::Slider::new(&mut light.brightness, 0..=MAX_LEVEL));
            ui.end_row();

            hint(ui, "Velocidade");
            ui.add(egui::Slider::new(&mut light.speed, 0..=MAX_LEVEL));
            ui.end_row();

            hint(ui, "Cores");
            ui.horizontal(|ui| {
                ui.color_edit_button_srgb(&mut light.color)
                    .on_hover_text("Cor principal");
                ui.color_edit_button_srgb(&mut light.second)
                    .on_hover_text("Segunda cor, nos efeitos que usam duas");
                let mut rainbow = light.rainbow != 0;
                if ui.checkbox(&mut rainbow, "Todas as cores").changed() {
                    light.rainbow = rainbow.into();
                }
            });
            ui.end_row();
        });
    ui.add_space(12.0);
    primary(ui, !busy && *light != current, "Aplicar iluminação")
}

/// Ajuste dos teclados comuns. Eles não informam a cor que têm: a tela guarda
/// só o que foi escolhido nela.
pub(super) struct Wired {
    look: Look,
    per_key: bool,
    abnt: bool,
    /// Código da tecla e a cor; as demais ficam apagadas.
    painted: BTreeMap<u16, [u8; 3]>,
}

impl Default for Wired {
    fn default() -> Self {
        Self {
            look: Look {
                effect: u8::MAX,
                color: [255, 0, 0],
                brightness: wired::MAX_LEVEL,
                speed: 2,
                rainbow: false,
            },
            per_key: false,
            abnt: true,
            painted: BTreeMap::new(),
        }
    }
}

impl Wired {
    fn ui(&mut self, ui: &mut Ui, model: &Model, busy: bool) -> Option<Order> {
        if model.per_key {
            let mut tab = usize::from(self.per_key);
            tabs(ui, &["Iluminação", "Cor por tecla"], &mut tab);
            self.per_key = tab == 1;
            ui.add_space(8.0);
            if self.per_key {
                return self.keys_ui(ui, model, busy);
            }
        }
        self.effect_ui(ui, model, busy)
    }

    fn effect_ui(&mut self, ui: &mut Ui, model: &Model, busy: bool) -> Option<Order> {
        let effects = model.effects();
        let look = &mut self.look;
        let known = effects.iter().find(|(_, code, _)| *code == look.effect);
        let (name, code, colored) = *known.unwrap_or(&effects[0]);
        look.effect = code;
        let sonix = model.family == Family::Sonix;
        let apply = hud_card(ui, |ui| {
            egui::Grid::new("teclado-comum")
                .num_columns(2)
                .spacing([18.0, 10.0])
                .show(ui, |ui| {
                    hint(ui, "Efeito");
                    egui::ComboBox::from_id_salt("efeito-comum")
                        .selected_text(name)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for (name, code, _) in effects {
                                ui.selectable_value(&mut look.effect, *code, *name);
                            }
                        });
                    ui.end_row();

                    // Nos Logitech o brilho sai da própria cor.
                    if sonix || colored {
                        hint(ui, "Brilho");
                        ui.add(egui::Slider::new(
                            &mut look.brightness,
                            0..=wired::MAX_LEVEL,
                        ));
                        ui.end_row();
                    }
                    hint(ui, "Velocidade");
                    ui.add(egui::Slider::new(&mut look.speed, 0..=wired::MAX_LEVEL));
                    ui.end_row();

                    if colored {
                        hint(ui, "Cor");
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgb(&mut look.color);
                            if sonix {
                                ui.checkbox(&mut look.rainbow, "Todas as cores");
                            }
                        });
                        ui.end_row();
                    }
                });
            ui.add_space(12.0);
            primary(ui, !busy, "Aplicar iluminação")
        });
        apply.then_some(Order::Effect(*look))
    }

    fn keys_ui(&mut self, ui: &mut Ui, model: &Model, busy: bool) -> Option<Order> {
        let mut all = false;
        ui.horizontal_wrapped(|ui| {
            hint(ui, "Teclado");
            ui.selectable_value(&mut self.abnt, true, "ABNT2");
            ui.selectable_value(&mut self.abnt, false, "ANSI (sem Ç)");
            ui.add_space(14.0);
            hint(ui, "Cor");
            ui.color_edit_button_srgb(&mut self.look.color);
            all = ui.add(outlined("Pintar tudo")).clicked();
            if ui.add(outlined("Apagar tudo")).clicked() {
                self.painted.clear();
            }
        });
        ui.add_space(8.0);
        let keys = wired::keys(self.abnt, model.numpad);
        if all {
            let color = self.look.color;
            self.painted = keys
                .iter()
                .map(|key| (key.address(model.family), color))
                .collect();
        }
        self.draw(ui, model, &keys);
        ui.add_space(10.0);
        hint(
            ui,
            "Clique ou arraste para pintar. O teclado não informa as cores atuais, e as teclas sem cor ficam apagadas.",
        );
        ui.add_space(10.0);
        primary(ui, !busy, "Aplicar cores").then(|| {
            let color = |key: &wired::Key| {
                let address = key.address(model.family);
                let color = self.painted.get(&address).copied();
                (address, color.unwrap_or_default())
            };
            Order::Keys(keys.iter().map(color).collect())
        })
    }

    fn draw(&mut self, ui: &mut Ui, model: &Model, keys: &[wired::Key]) {
        const EDGE: f32 = 16.0;
        let columns = wired::width(model.numpad);
        let unit = ((ui.available_width() - EDGE * 2.0) / columns).clamp(30.0, 50.0);
        let size = egui::vec2(columns, wired::HEIGHT) * unit + egui::Vec2::splat(EDGE * 2.0);
        let (base, board) = ui.allocate_exact_size(size, Sense::click_and_drag());
        ui.painter().add(theme::shadow_card().as_shape(base, 14));
        ui.painter().rect(
            base,
            14.0,
            theme::panel(),
            Stroke::new(1.0, theme::accent().gamma_multiply(0.35)),
            StrokeKind::Inside,
        );
        brackets(ui.painter(), base, 14.0);
        let pressed = board.is_pointer_button_down_on() || board.clicked();
        let brush = board.interact_pointer_pos().filter(|_| pressed);
        for key in keys {
            let [x, y, w, h] = key.rect;
            let rect = egui::Rect::from_min_size(
                base.min + egui::Vec2::splat(EDGE) + egui::vec2(x, y) * unit,
                egui::vec2(w, h) * unit,
            )
            .shrink(1.5);
            let address = key.address(model.family);
            if brush.is_some_and(|at| rect.contains(at)) {
                self.painted.insert(address, self.look.color);
            }
            let lit = self.painted.get(&address).filter(|c| **c != [0; 3]);
            let lit = lit.map(|[r, g, b]| Color32::from_rgb(*r, *g, *b));
            if let Some(color) = lit {
                glow(ui.painter(), rect, 6, 10, color.gamma_multiply(0.5));
            }
            let hovered = board.hover_pos().is_some_and(|at| rect.contains(at));
            let fill = if hovered {
                theme::hover()
            } else {
                theme::raised()
            };
            let fill = lit.map_or(fill, |color| fill.blend(color.gamma_multiply(0.28)));
            let edge = lit.map_or(theme::hairline(), |color| color.gamma_multiply(0.8));
            ui.painter()
                .rect(rect, 6.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                key.label,
                theme::ui(0.27 * unit),
                theme::text(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Board, COLORS_LEN, MAP_LEN, Trigger};
    use super::*;

    #[test]
    fn connected_keyboard_renders_every_tab() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let trigger = Trigger {
            mode: Mode::RapidSplit,
            travel: 170,
            press: 20,
            release: 30,
        };
        let mut keyboard = Keyboard::new(ctx.clone());
        keyboard.loaded = true;
        keyboard.trigger = trigger;
        keyboard.selected.insert(45);
        keyboard.state.lock().unwrap().board = Some(Board {
            name: "K686RGB-M".into(),
            firmware: "V3.18.03".into(),
            light: Light {
                mode: 5,
                brightness: 4,
                speed: 3,
                color: [255, 0, 0],
                second: [0; 3],
                direction: 0,
                rainbow: 1,
                power: 0,
            },
            keys: Some(Keys {
                triggers: vec![trigger; KEYS.len()],
                map: vec![7; MAP_LEN],
                color_slot: 0,
                colors: vec![9; COLORS_LEN],
            }),
        });
        for tab in 0..4 {
            keyboard.tab = tab;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| keyboard.ui(ui));
            output.textures_delta.clear();
        }
        assert_eq!(keyboard.light.unwrap().mode, 5);
    }

    #[test]
    fn every_wired_model_renders_and_paints() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut keyboard = Keyboard::new(ctx.clone());
        keyboard.loaded = true;
        for model in &MODELS {
            keyboard.state.lock().unwrap().other = Some(model);
            for per_key in [false, true] {
                keyboard.wired.per_key = per_key;
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| keyboard.ui(ui));
                output.textures_delta.clear();
            }
            let effect = keyboard.wired.look.effect;
            assert!(model.effects().iter().any(|(_, code, _)| *code == effect));
        }
    }

    #[test]
    fn presets_find_every_key() {
        for (name, _, usages) in PRESETS {
            assert_eq!(preset(usages).len(), usages.len(), "{name}");
        }
        assert_eq!(preset(PRESETS[0].2), [46, 68, 69, 70].into());
    }

    #[test]
    fn functions_have_distinct_names() {
        assert_eq!(action_name([0, 0x5F, 0, 0]), "Num 7");
        assert_eq!(action_name([0, 0xE4, 0, 0]), "Ctrl direito");
        assert_eq!(action_name([7, 0x12, 0, 0]), "Mudo");
    }
}
