//! Tela do mouse: efeito, cor e taxa de atualização.

use eframe::egui;
use egui::{Frame, Margin, RichText, Ui};

use super::{Mouse, Setup};
use crate::theme;
use crate::ui::widgets::{hint, hud_card, outlined, pill, primary};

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

impl Mouse {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        if !self.loaded {
            self.refresh();
        }
        let Ok((board, message, denied, busy)) = self
            .state
            .lock()
            .map(|s| (s.board.clone(), s.message.clone(), s.denied, s.busy))
        else {
            return;
        };
        if !busy && board != self.seen {
            self.seen.clone_from(&board);
            self.draft = board.as_ref().map(|board| board.setup);
        }

        let mut reload = false;
        let mut apply = false;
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
                            hud_card(ui, |ui| {
                                setup_ui(ui, draft);
                                ui.add_space(12.0);
                                let ready = !busy && *draft != board.setup;
                                apply = primary(ui, ready, "Aplicar no mouse");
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
        } else if apply {
            self.spawn(self.draft);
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

#[cfg(test)]
mod tests {
    use super::super::Board;
    use super::*;

    /// Cada efeito desenha, e só olhar a tela não muda o que está no mouse.
    #[test]
    fn every_effect_renders_without_touching_the_setup() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut mouse = Mouse::new(ctx.clone());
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
    }
}
