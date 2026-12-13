//! Tela do mouse: luz, taxa de atualização e função dos botões.

use eframe::egui;
use egui::{Frame, Margin, RichText, Ui};

use super::{Button, Buttons, Change, FACTORY, Mouse, Setup};
use crate::modules::keyboard::usb_keys;
use crate::theme;
use crate::ui::widgets::{hint, hud_card, outlined, pill, primary, tabs};

const UDEV: &str = r#"echo 'SUBSYSTEM=="usb", ATTR{idVendor}=="04d9", ATTR{idProduct}=="a09f", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/60-devstation-mouse.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=usb --attr-match=idVendor=04d9"#;

/// Nome e os dois valores de partida de cada efeito; a posição é o código.
const EFFECTS: [(&str, u8, u8); 12] = [
    ("Desligado", 0, 0),
    ("Fixo", 255, 0),
    ("Respiração", 3, 0),
    ("Neon", 3, 255),
    ("Onda", 3, 255),
    ("Reação ao clique", 255, 0),
    ("Rastro", 2, 0),
    ("Arraste", 2, 0),
    ("Deslizamento", 255, 0),
    ("Ioiô", 255, 16),
    ("Bolinhas", 255, 1),
    ("Estrela cadente", 255, 0),
];
const FIXED: u8 = 1;
/// Respiração, Neon e Onda: o primeiro valor é a velocidade.
const SPEED: std::ops::RangeInclusive<u8> = 2..=4;

/// Botões que existem no aparelho, na posição do mapa. O esquerdo (0) fica fixo.
const SLOTS: [(usize, &str); 7] = [
    (1, "Direito"),
    (2, "Clique da roda"),
    (3, "Lateral: avançar"),
    (4, "Lateral: voltar"),
    (5, "DPI +"),
    (6, "DPI −"),
    (7, "Botão de tiro"),
];

/// shortcut: gravação travada porque o mapa de fábrica só conhece dois botões
/// laterais e apagaria os outros; liberar quando o mapa do aparelho for conhecido.
const CAN_WRITE: bool = false;

const ACTIONS: [(&str, Button); 20] = [
    ("Clique esquerdo", [1, 0, 0xF0, 0]),
    ("Clique direito", [1, 0, 0xF1, 0]),
    ("Clique da roda", [1, 0, 0xF2, 0]),
    ("Avançar", [1, 0, 0xF4, 0]),
    ("Voltar", [1, 0, 0xF3, 0]),
    ("Clique duplo", [0x0A, 0xF0, 50, 2]),
    ("Clique triplo", [0x0A, 0xF0, 50, 3]),
    ("Rolar para cima", [4, 0, 1, 0]),
    ("Rolar para baixo", [4, 0, 2, 0]),
    ("Aumentar DPI", [7, 0, 1, 0]),
    ("Diminuir DPI", [7, 0, 2, 0]),
    ("Próximo DPI", [7, 0, 3, 0]),
    ("Tocar/pausar", [3, 0, 0xCD, 0]),
    ("Próxima faixa", [3, 0, 0xB5, 0]),
    ("Faixa anterior", [3, 0, 0xB6, 0]),
    ("Mudo", [3, 0, 0xE2, 0]),
    ("Aumentar volume", [3, 0, 0xE9, 0]),
    ("Diminuir volume", [3, 0, 0xEA, 0]),
    ("Sem função", [0; 4]),
    SHORTCUT,
];
/// Ponto de partida ao escolher uma tecla: Ctrl+C.
const SHORTCUT: (&str, Button) = ("Tecla ou atalho", [0, 1, 0x06, 0]);
const MODIFIERS: [(&str, u8); 4] = [("Ctrl", 1), ("Shift", 2), ("Alt", 4), ("Super", 8)];

fn is_shortcut(button: Button) -> bool {
    button[0] == 0 && button != [0; 4]
}

impl Mouse {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        if !self.loaded {
            self.refresh();
        }
        let Ok((board, written, message, denied, busy)) = self.state.lock().map(|mut s| {
            (
                s.board.clone(),
                s.written.take(),
                s.message.clone(),
                s.denied,
                s.busy,
            )
        }) else {
            return;
        };
        self.saved = written.or(self.saved);
        if !busy && board != self.seen {
            self.seen.clone_from(&board);
            self.draft = board.as_ref().map(|board| board.setup);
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
                                let firmware = format!("Firmware {}", board.firmware);
                                pill(ui, &firmware, theme::accent(), theme::accent_soft());
                            }
                            reload = ui.add_enabled(!busy, outlined("Recarregar")).clicked();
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
                                "O sistema não deixa o app abrir o mouse. Rode este comando uma vez e recarregue:",
                            );
                            ui.label(RichText::new(UDEV).font(theme::mono(11.0)));
                            if ui.button("Copiar comando").clicked() {
                                ui.ctx().copy_text(UDEV.to_string());
                            }
                        } else if board.is_none() && message.is_none() && !busy {
                            hint(
                                ui,
                                "Nenhum mouse compatível ligado por cabo. O app conhece os que usam o controlador 04d9:a09f com firmware 3.x, como o E-Signal LUOM G10 e o SOLAKAKA SM809.",
                            );
                        }

                        if let (Some(board), Some(draft)) = (&board, &mut self.draft) {
                            tabs(ui, &["Luz e taxa", "Botões"], &mut self.tab);
                            ui.add_space(8.0);
                            if self.tab == 1 {
                                if buttons_ui(ui, &mut self.buttons, self.saved, busy) {
                                    change = Some(Change::Buttons(self.buttons));
                                }
                                return;
                            }
                            hud_card(ui, |ui| {
                                setup_ui(ui, draft);
                                ui.add_space(12.0);
                                let ready = !busy && *draft != board.setup;
                                if primary(ui, ready, "Aplicar no mouse") {
                                    change = Some(Change::Setup(*draft));
                                }
                            });
                            ui.add_space(8.0);
                            hint(
                                ui,
                                "O ajuste fica gravado no próprio mouse e vale em qualquer computador.",
                            );
                        }
                    });
            });

        if reload {
            self.refresh();
        } else if change.is_some() {
            self.spawn(change);
        }
    }
}

fn setup_ui(ui: &mut Ui, setup: &mut Setup) {
    egui::Grid::new("ajuste do mouse")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            hint(ui, "Efeito da luz");
            let before = setup.effect;
            egui::ComboBox::from_id_salt("efeito do mouse")
                .selected_text(
                    EFFECTS
                        .get(usize::from(setup.effect))
                        .map_or("Outro", |(name, ..)| name),
                )
                .width(220.0)
                .show_ui(ui, |ui| {
                    for (code, (name, ..)) in (0u8..).zip(EFFECTS) {
                        ui.selectable_value(&mut setup.effect, code, name);
                    }
                });
            if setup.effect != before {
                let (_, level, extra) = EFFECTS[usize::from(setup.effect)];
                (setup.level, setup.extra) = (level, extra);
            }
            ui.end_row();

            hint(ui, "Cor");
            ui.color_edit_button_srgb(&mut setup.color)
                .on_hover_text("Alguns efeitos, como o Neon, usam as próprias cores");
            ui.end_row();

            if setup.effect == FIXED {
                hint(ui, "Brilho");
                ui.add(egui::Slider::new(&mut setup.level, 0..=255));
                ui.end_row();
            } else if SPEED.contains(&setup.effect) {
                hint(ui, "Velocidade");
                // Só corrige quando a pessoa mexe: o valor lido pode estar fora da faixa.
                ui.add(
                    egui::Slider::new(&mut setup.level, 0..=4)
                        .clamping(egui::SliderClamping::Edits),
                );
                ui.end_row();
            }

            hint(ui, "Taxa de atualização");
            ui.horizontal(|ui| {
                ui.visuals_mut().selection.bg_fill = theme::accent_soft();
                for divisor in [8, 4, 2, 1] {
                    let label = format!("{} Hz", 1000 / u16::from(divisor));
                    ui.selectable_value(&mut setup.divisor, divisor, label);
                }
            });
            ui.end_row();
        });
}

fn buttons_ui(ui: &mut Ui, buttons: &mut Buttons, saved: Option<Buttons>, busy: bool) -> bool {
    let mut apply = false;
    hud_card(ui, |ui| {
        egui::Grid::new("botões do mouse")
            .num_columns(2)
            .spacing([18.0, 10.0])
            .show(ui, |ui| {
                hint(ui, "Esquerdo");
                hint(ui, "Clique esquerdo (fixo, para você nunca ficar sem ele)");
                ui.end_row();
                for (slot, name) in SLOTS {
                    hint(ui, name);
                    ui.horizontal(|ui| button_ui(ui, slot, &mut buttons[slot]));
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            apply = primary(
                ui,
                CAN_WRITE && !busy && saved != Some(*buttons),
                "Gravar botões",
            );
            if ui.add(outlined("Padrão de fábrica")).clicked() {
                *buttons = FACTORY;
            }
        });
    });
    ui.add_space(8.0);
    hint(
        ui,
        if !CAN_WRITE {
            "Gravação desativada por enquanto: falta mapear os outros botões laterais deste mouse, que perderiam a função."
        } else if saved.is_some() {
            "Este é o último mapa gravado pelo app: o mouse não informa o que tem."
        } else {
            "O mouse não informa as funções que tem, então a lista mostra o padrão de fábrica. Gravar troca todas de uma vez: se você já personalizou algum botão, ajuste aqui antes."
        },
    );
    apply
}

fn button_ui(ui: &mut Ui, slot: usize, button: &mut Button) {
    let shortcut = is_shortcut(*button);
    let name = if shortcut {
        SHORTCUT.0
    } else {
        ACTIONS
            .iter()
            .find(|(_, action)| action == button)
            .map_or("Outra", |(name, _)| name)
    };
    egui::ComboBox::from_id_salt(("função", slot))
        .selected_text(name)
        .width(180.0)
        .show_ui(ui, |ui| {
            for (label, action) in ACTIONS {
                if ui.selectable_label(label == name, label).clicked() && label != name {
                    *button = action;
                }
            }
        });
    if !shortcut || !is_shortcut(*button) {
        return;
    }
    for (label, bit) in MODIFIERS {
        let mut on = button[1] & bit != 0;
        if ui.checkbox(&mut on, label).changed() {
            button[1] ^= bit;
        }
    }
    let keys = usb_keys();
    let key = keys.iter().find(|(usage, _)| *usage == button[2]);
    egui::ComboBox::from_id_salt(("tecla", slot))
        .selected_text(key.map_or("Outra", |(_, name)| name))
        .width(120.0)
        .show_ui(ui, |ui| {
            for (usage, name) in &keys {
                ui.selectable_value(&mut button[2], *usage, name);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::super::Board;
    use super::*;

    /// Cada efeito desenha, e só olhar a tela não muda o que está no mouse.
    #[test]
    fn every_effect_renders_without_touching_the_setup() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut mouse = Mouse::new(ctx.clone(), None);
        mouse.loaded = true;
        for effect in 0..=12 {
            let setup = Setup {
                color: [1, 2, 3],
                effect,
                level: 200,
                extra: 7,
                divisor: 1,
            };
            mouse.state.lock().unwrap().board = Some(Board {
                name: "USB Gaming Mouse".to_string(),
                firmware: "3.01".to_string(),
                setup,
            });
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| mouse.ui(ui));
            output.textures_delta.clear();
            assert_eq!(mouse.draft, Some(setup));
        }

        // Todas as funções, e um atalho, também desenham sem se alterar.
        mouse.tab = 1;
        for (_, action) in ACTIONS {
            mouse.buttons[5] = action;
            let before = mouse.buttons;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| mouse.ui(ui));
            output.textures_delta.clear();
            assert_eq!(mouse.buttons, before);
        }
    }

    #[test]
    fn factory_buttons_have_names_and_keep_the_left_click() {
        assert_eq!(FACTORY[0], super::super::LEFT_CLICK);
        for (slot, name) in SLOTS {
            assert!(ACTIONS.iter().any(|(_, a)| *a == FACTORY[slot]), "{name}");
        }
        assert!(
            usb_keys()
                .iter()
                .any(|(usage, name)| (*usage, name.as_str()) == (0x06, "C"))
        );
    }
}
