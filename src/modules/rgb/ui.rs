//! Tela do RGB do PC: um cartão por dispositivo e o ajuste do escolhido.

use eframe::egui;
use egui::{Color32, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Ui};

use super::{
    Device, FROM_MODE, HAS_BRIGHTNESS, HAS_RANDOM, HAS_SPEED, Look, Mode, PER_LED, Phase, RANDOM,
    Rgb, Saved, Scene, Zone,
};
use crate::theme;
use crate::ui::widgets::{glow, hint, hud_card, outlined, primary, section_title, tabs};

/// Cores prontas do pincel.
const SWATCHES: [(&str, [u8; 3]); 9] = [
    ("Vermelho", [255, 0, 0]),
    ("Laranja", [255, 70, 0]),
    ("Amarelo", [255, 180, 0]),
    ("Verde", [0, 255, 0]),
    ("Ciano", [0, 255, 200]),
    ("Azul", [0, 60, 255]),
    ("Roxo", [130, 0, 255]),
    ("Rosa", [255, 0, 110]),
    ("Branco", [255, 255, 255]),
];

#[derive(Clone, Copy, PartialEq)]
enum Apply {
    No,
    This,
    Twins,
}

fn kind_name(kind: i32) -> &'static str {
    match kind {
        0 => "PLACA-MÃE",
        1 => "MEMÓRIA",
        2 => "PLACA DE VÍDEO",
        3 => "COOLER",
        4 => "FITA DE LED",
        5 => "TECLADO",
        6 => "MOUSE",
        7 => "MOUSEPAD",
        8 => "HEADSET",
        _ => "OUTRO",
    }
}

/// Nomes dos modos mais comuns; os demais aparecem como o OpenRGB escreve.
fn mode_name(name: &str) -> &str {
    match name {
        "Off" => "Desligado",
        "Direct" => "Direto",
        "Static" => "Fixo",
        "Custom" => "Personalizado",
        "Breathing" => "Respiração",
        "Flashing" | "Blink" => "Piscar",
        "Double flashing" | "Double Blink" => "Piscar duplo",
        "Rainbow" => "Arco-íris",
        "Rainbow Wave" | "Rainbow wave" => "Onda arco-íris",
        "Spectrum Cycle" => "Ciclo de cores",
        "Color Shift" | "Color shift" => "Troca de cores",
        "Color Pulse" | "Color pulse" => "Pulso de cor",
        "Color Wave" | "Color wave" => "Onda de cor",
        "Meteor" => "Meteoro",
        "Ripple" => "Ondulação",
        "Rain" => "Chuva",
        "Fire" => "Fogo",
        "Lightning" => "Relâmpago",
        "Chase" => "Perseguição",
        "Chase Fade" => "Perseguição suave",
        "Random Flicker" => "Cintilação",
        "Sequential" => "Sequencial",
        "Marquee" => "Letreiro",
        "Visor" => "Varredura",
        "Neon" => "Neon",
        "Seven Colors" => "Sete cores",
        "Energy" => "Energia",
        "Clock" => "Relógio",
        "Planetary" => "Planetário",
        "Double meteor" => "Meteoro duplo",
        "Stack" => "Empilhar",
        "Color ring" => "Anel de cores",
        "Color ring double flashing" => "Anel de cores piscando",
        "Rainbow flashing" => "Arco-íris piscando",
        other => other,
    }
}

/// O efeito se mexe sozinho na peça; a prévia acompanha.
fn is_animated(mode: &Mode) -> bool {
    mode.flags & HAS_SPEED != 0
}

/// Prévia das cores no instante `time`, uma por LED.
fn shown_colors(device: &Device, time: f32) -> Vec<[u8; 3]> {
    let mode = &device.modes[device.mode];
    let mut colors = base_colors(device, time);
    if is_animated(mode) && matches!(mode.color_mode, PER_LED | FROM_MODE) {
        let light = 0.35 + 0.65 * (time * 1.6).sin().powi(2);
        for color in &mut colors {
            *color = color.map(|c| (f32::from(c) * light) as u8);
        }
    }
    colors
}

fn base_colors(device: &Device, time: f32) -> Vec<[u8; 3]> {
    let mode = &device.modes[device.mode];
    match mode.color_mode {
        PER_LED => device
            .zones
            .iter()
            .flat_map(|zone| zone.colors.iter().copied())
            .collect(),
        FROM_MODE => mode.colors.clone(),
        _ if mode.name == "Off" => Vec::new(),
        _ => (0..12)
            .map(|i| {
                // Ciclo: a peça inteira numa cor só. Onda: as cores correm.
                let cycle = matches!(
                    mode.name.as_str(),
                    "Spectrum Cycle" | "Color Cycle" | "Neon"
                );
                let place = if cycle { 0.0 } else { i as f32 / 12.0 };
                let hue = (place + time * 0.12).fract();
                egui::ecolor::Hsva::new(hue, 0.9, 1.0, 1.0).to_srgb()
            })
            .collect(),
    }
}

impl Rgb {
    pub(crate) fn ui(&mut self, ui: &mut Ui) {
        // Só abre o OpenRGB quando a tela é visitada; a lista salva já aparece.
        if self.orders.is_none() && !cfg!(test) {
            self.reconnect();
        }
        let Ok((devices, message, busy, phase)) = self
            .state
            .lock()
            .map(|s| (s.devices.clone(), s.message.clone(), s.busy, s.phase))
        else {
            return;
        };
        if devices != self.raw {
            self.take_list(devices);
        }

        let mut rescan = false;
        let mut orders = Vec::new();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(22, 14))
                    .show(ui, |ui| {
                        rescan = self.status(ui, phase, busy, message.as_deref());
                        ui.add_space(12.0);
                        if self.drafts.is_empty() {
                            if phase == Phase::Ready {
                                hint(ui, "O OpenRGB não achou nenhum dispositivo com RGB.");
                            }
                            return;
                        }
                        orders = self.all_ui(ui, busy);
                        ui.add_space(16.0);
                        self.cards(ui);
                        ui.add_space(4.0);
                        orders.extend(self.selected_ui(ui, busy));
                    });
            });

        if rescan {
            self.refresh();
        } else if !orders.is_empty() {
            // A tela passa a mostrar o que foi pedido.
            for order in &orders {
                for draft in &mut self.drafts {
                    if draft.is(&order.name, order.nth) {
                        draft.clone_from(order);
                    }
                }
            }
            self.send(&orders.iter().map(Look::of).collect::<Vec<_>>());
        }
    }

    /// Troca a lista sem perder o que está sendo editado.
    fn take_list(&mut self, devices: Vec<Device>) {
        let mut seen = Vec::new();
        let mut drafts = Vec::new();
        for device in &devices {
            let look = self.saved.look(device).filter(|_| device.is_dark());
            let base = look
                .and_then(|look| look.onto(device))
                .unwrap_or_else(|| device.clone());
            let edited = self
                .seen
                .iter()
                .zip(&self.drafts)
                .find(|(old, _)| old.is(&device.name, device.nth))
                .filter(|(old, draft)| old != draft)
                .and_then(|(_, draft)| Look::of(draft).onto(device));
            drafts.push(edited.unwrap_or_else(|| base.clone()));
            seen.push(base);
        }
        // A busca pode pôr uma peça nova antes da escolhida: segue a peça, não a
        // posição, senão "Aplicar" e "Salvar" o nome iriam para outra.
        let same = self.seen.get(self.selected).and_then(|old| {
            devices
                .iter()
                .position(|device| device.is(&old.name, old.nth))
        });
        if same.is_none() {
            self.renaming = None;
        }
        self.selected = same.unwrap_or_else(|| self.selected.min(devices.len().saturating_sub(1)));
        self.seen = seen;
        self.drafts = drafts;
        self.raw = devices;
    }

    /// Linha de estado; `true` quando pedem uma nova pesquisa.
    fn status(&self, ui: &mut Ui, phase: Phase, busy: bool, message: Option<&str>) -> bool {
        let (label, color) = match phase {
            Phase::Ready => ("CONECTADO", theme::accent()),
            Phase::Searching if self.from_before => ("CONECTANDO · LISTA SALVA", theme::dim()),
            Phase::Searching => ("PROCURANDO", theme::dim()),
            Phase::Offline => ("DESCONECTADO", theme::danger()),
        };
        let mut rescan = false;
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 30.0), Sense::hover());
            let dot = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(7.0));
            glow(ui.painter(), dot, 4, 10, color.gamma_multiply(0.8));
            ui.painter().circle_filled(dot.center(), 3.5, color);
            let leds: u32 = self
                .drafts
                .iter()
                .flat_map(|device| &device.zones)
                .map(|zone| zone.leds)
                .sum();
            let count = self.drafts.len();
            ui.label(
                RichText::new(format!(
                    "{label}  //  {count} DISPOSITIVOS  //  {leds} LEDS"
                ))
                .font(theme::mono(11.0))
                .color(theme::dim()),
            );
            if phase == Phase::Searching || busy {
                ui.spinner();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                rescan = ui
                    .add_enabled(phase != Phase::Searching, outlined("Nova pesquisa"))
                    .on_hover_text("Procura as peças do zero e atualiza a lista salva")
                    .clicked();
            });
        });
        if busy && phase == Phase::Searching {
            hint(ui, "Aplico assim que o OpenRGB terminar de abrir…");
        } else if phase == Phase::Searching && !self.from_before {
            hint(
                ui,
                "A primeira busca leva uns 12 segundos. Depois a lista fica salva.",
            );
        } else if let Some(message) = message {
            hint(ui, message);
        }
        rescan
    }

    /// Nome dado pelo usuário ou o original, numerado se houver iguais.
    fn label(&self, device: &Device) -> String {
        if let Some(name) = self.saved.name(device) {
            return name.to_string();
        }
        if self.twins(device) > 1 {
            format!("{} · {}", device.name, device.nth + 1)
        } else {
            device.name.clone()
        }
    }

    fn twins(&self, device: &Device) -> usize {
        self.seen.iter().filter(|d| d.name == device.name).count()
    }

    /// Um efeito para o PC inteiro.
    fn all_ui(&mut self, ui: &mut Ui, busy: bool) -> Vec<Device> {
        let mut chosen = None;
        hud_card(ui, |ui| {
            section_title(ui, "PC inteiro");
            ui.horizontal_wrapped(|ui| {
                tabs(
                    ui,
                    &["Cor fixa", "Respiração", "Onda arco-íris", "Ciclo de cores"],
                    &mut self.scene,
                );
            });
            ui.add_space(10.0);
            let scene = Scene::ALL[self.scene];
            if scene.has_color() {
                brush(ui, &mut self.color);
                ui.add_space(10.0);
            }
            ui.horizontal_wrapped(|ui| {
                hint(ui, "Brilho");
                ui.add(egui::Slider::new(&mut self.percent, 5..=100).suffix("%"));
                ui.add_space(14.0);
                if primary(ui, !busy, "Aplicar em tudo") {
                    chosen = Some(scene);
                }
                if ui.add_enabled(!busy, outlined("Apagar tudo")).clicked() {
                    chosen = Some(Scene::Off);
                }
                ui.add_space(14.0);
                ui.checkbox(&mut self.saved.restore, "Reaplicar ao abrir o DevStation")
                    .on_hover_text(
                        "Guarda o último visual aplicado por aqui e abre o OpenRGB junto com o app",
                    );
            });
            if !self.note.is_empty() {
                ui.add_space(6.0);
                hint(ui, &self.note);
            }
        });
        let Some(scene) = chosen else {
            return Vec::new();
        };
        let mut missing = Vec::new();
        let mut orders = Vec::new();
        for device in &self.seen {
            match device.with_scene(scene, self.color, self.percent) {
                Some(device) => orders.push(device),
                None => missing.push(self.label(device)),
            }
        }
        self.note = if missing.is_empty() {
            String::new()
        } else {
            format!(
                "Sem efeito parecido, ficou como estava: {}",
                missing.join(", ")
            )
        };
        orders
    }

    /// Ajuste do dispositivo escolhido, com opção de levar aos iguais.
    fn selected_ui(&mut self, ui: &mut Ui, busy: bool) -> Vec<Device> {
        let at = self.selected;
        let seen = &self.seen[at];
        let title = self.label(seen);
        let count = self.twins(seen);
        let draft = &mut self.drafts[at];
        let apply = hud_card(ui, |ui| {
            rename_ui(ui, &mut self.renaming, &mut self.saved, seen, &title);
            device_ui(ui, draft, seen, &mut self.color, count, busy)
        });
        match apply {
            Apply::No => Vec::new(),
            Apply::This => vec![draft.clone()],
            Apply::Twins => {
                let look = Look::of(draft);
                self.seen
                    .iter()
                    .filter(|device| device.name == look.device)
                    .filter_map(|device| look.onto(device))
                    .collect()
            }
        }
    }

    fn cards(&mut self, ui: &mut Ui) {
        const GAP: f32 = 12.0;
        const HEIGHT: f32 = 164.0;
        let full = ui.available_width();
        let columns = (((full + GAP) / (220.0 + GAP)) as usize).max(1);
        let width = (full - GAP * (columns - 1) as f32) / columns as f32;
        let (focused, time) = ui.input(|i| (i.focused, i.time as f32));
        let mut moving = false;
        for row in 0..self.drafts.len().div_ceil(columns) {
            let (line, _) = ui.allocate_exact_size(egui::vec2(full, HEIGHT), Sense::hover());
            for column in 0..columns {
                let index = row * columns + column;
                let Some(device) = self.drafts.get(index) else {
                    break;
                };
                let rect = egui::Rect::from_min_size(
                    line.min + egui::vec2((width + GAP) * column as f32, 0.0),
                    egui::vec2(width, HEIGHT),
                );
                let selected = index == self.selected;
                let label = self.label(device);
                let response = ui
                    .interact(rect, ui.scope_id().with(("rgb", index)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!("{}\n{}", device.name, device.location));
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label)
                });
                moving |= is_animated(&device.modes[device.mode]);
                let look = Card {
                    device,
                    label: &label,
                    colors: shown_colors(device, time),
                    selected,
                    hovered: response.hovered() || response.has_focus(),
                };
                look.draw(ui, rect);
                if response.clicked() && !selected {
                    self.selected = index;
                    self.renaming = None;
                }
            }
            ui.add_space(GAP - ui.spacing().item_spacing.y);
        }
        // Sem foco a prévia para, para não gastar CPU à toa.
        if moving && focused {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
    }
}

/// Título do dispositivo, com troca de nome.
fn rename_ui(
    ui: &mut Ui,
    renaming: &mut Option<String>,
    saved: &mut Saved,
    device: &Device,
    title: &str,
) {
    let id = egui::Id::unique("rgb-nome");
    let Some(text) = renaming else {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(title)
                    .font(theme::display(16.0))
                    .color(theme::text()),
            );
            if ui.add(outlined("Renomear")).clicked() {
                *renaming = Some(saved.name(device).unwrap_or(&device.name).to_string());
                ui.memory_mut(|memory| memory.request_focus(id));
            }
        });
        if saved.name(device).is_some() {
            hint(ui, &device.name);
        }
        return;
    };
    let mut done = None;
    ui.horizontal_wrapped(|ui| {
        let field = ui.add(
            egui::TextEdit::singleline(text)
                .id(id)
                .char_limit(60)
                .desired_width(300.0)
                .font(theme::ui(14.0)),
        );
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escape = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if primary(ui, true, "Salvar") || enter {
            done = Some(Some(text.clone()));
        }
        if ui.add(outlined("Nome original")).clicked() {
            done = Some(Some(String::new()));
        }
        if ui.add(outlined("Cancelar")).clicked() || escape {
            done = Some(None);
        }
    });
    if let Some(name) = done {
        if let Some(name) = name {
            saved.rename(device, &name);
        }
        *renaming = None;
    }
}

struct Card<'a> {
    device: &'a Device,
    label: &'a str,
    colors: Vec<[u8; 3]>,
    selected: bool,
    hovered: bool,
}

/// Retângulo com dois cantos cortados.
fn chamfer(rect: egui::Rect, cut: f32) -> Vec<egui::Pos2> {
    vec![
        rect.left_top(),
        rect.right_top() - egui::vec2(cut, 0.0),
        rect.right_top() + egui::vec2(0.0, cut),
        rect.right_bottom(),
        rect.left_bottom() + egui::vec2(cut, 0.0),
        rect.left_bottom() - egui::vec2(0.0, cut),
    ]
}

impl Card<'_> {
    /// Cor média do que está aceso, para tingir o cartão.
    fn tint(&self) -> Option<Color32> {
        let lit: Vec<_> = self.colors.iter().filter(|c| **c != [0; 3]).collect();
        let mean = |channel: usize| {
            let sum: usize = lit.iter().map(|c| usize::from(c[channel])).sum();
            (sum / lit.len().max(1)) as u8
        };
        (!lit.is_empty()).then(|| Color32::from_rgb(mean(0), mean(1), mean(2)))
    }

    fn draw(&self, ui: &Ui, rect: egui::Rect) {
        const CUT: f32 = 16.0;
        let tint = self.tint();
        if self.selected {
            let light = theme::accent().gamma_multiply(0.4);
            glow(ui.painter(), rect.shrink(4.0), 14, 18, light);
        }
        // Sob o ponteiro o cartão parece subir: só a sombra cresce.
        let shadow = egui::Shadow {
            blur: if self.hovered { 26 } else { 16 },
            ..theme::shadow_card()
        };
        ui.painter().add(shadow.as_shape(rect.shrink(2.0), 6));
        let painter = ui
            .painter()
            .with_clip_rect(rect.expand(1.0).intersect(ui.clip_rect()));
        let fill = if self.hovered {
            theme::hover()
        } else {
            theme::raised()
        };
        let edge = if self.selected {
            Stroke::new(1.5, theme::accent())
        } else {
            Stroke::new(1.0, theme::hairline())
        };
        painter.add(egui::Shape::convex_polygon(chamfer(rect, CUT), fill, edge));

        // Luz da peça subindo da barra de LEDs.
        if let Some(tint) = tint {
            let inner = rect.shrink(1.5);
            let mut mesh = egui::Mesh::default();
            let (none, light) = (Color32::TRANSPARENT, tint.gamma_multiply(0.16));
            for (pos, color) in [
                (egui::pos2(inner.left(), rect.center().y), none),
                (egui::pos2(inner.right(), rect.center().y), none),
                (inner.right_bottom(), light),
                (inner.left_bottom() + egui::vec2(CUT, 0.0), light),
                (inner.left_bottom() - egui::vec2(0.0, CUT), light),
            ] {
                mesh.colored_vertex(pos, color);
            }
            for last in 2..5 {
                mesh.add_triangle(0, last - 1, last);
            }
            painter.add(mesh);
        }

        // Destaque sobre a própria borda dos cantos cortados.
        let mark = Stroke::new(2.0, theme::accent().gamma_multiply(0.8));
        let corners = chamfer(rect, CUT);
        painter.line_segment([corners[1], corners[2]], mark);
        painter.line_segment([corners[4], corners[5]], mark);

        let left = rect.left() + 16.0;
        let icon =
            egui::Rect::from_min_size(egui::pos2(left, rect.top() + 14.0), egui::vec2(32.0, 26.0));
        draw_kind(&painter, icon, self.device.kind, tint);
        painter.text(
            egui::pos2(icon.right() + 10.0, icon.center().y),
            egui::Align2::LEFT_CENTER,
            kind_name(self.device.kind),
            theme::mono(10.0),
            theme::accent(),
        );

        let text = |y: f32, value: String, font, color, rows| {
            let mut job = egui::text::LayoutJob::simple(value, font, color, rect.width() - 32.0);
            job.wrap.max_rows = rows;
            let galley = painter.layout_job(job);
            painter.galley(egui::pos2(left, rect.top() + y), galley, color);
        };
        let name = self.label.to_string();
        text(52.0, name, theme::ui(14.0), theme::text(), 2);
        let dark = self.device.is_dark();
        let mode = mode_name(&self.device.modes[self.device.mode].name);
        let mode = if dark {
            format!("{mode} · sem cor informada")
        } else {
            mode.to_string()
        };
        text(98.0, mode, theme::ui(11.5), theme::dim(), 1);

        let strip = egui::Rect::from_min_max(
            egui::pos2(rect.left() + CUT + 12.0, rect.bottom() - 28.0),
            egui::pos2(rect.right() - 16.0, rect.bottom() - 18.0),
        );
        let step = strip.width() / self.colors.len().max(1) as f32;
        let gap = if step > 5.0 { 3.0 } else { 0.0 };
        for (i, [r, g, b]) in self.colors.iter().copied().enumerate() {
            let part = egui::Rect::from_min_size(
                strip.min + egui::vec2(step * i as f32, 0.0),
                egui::vec2(step - gap, strip.height()),
            );
            let color = Color32::from_rgb(r, g, b);
            if [r, g, b] == [0; 3] {
                painter.rect_filled(part, 2.0, theme::panel());
            } else {
                glow(&painter, part, 2, 10, color.gamma_multiply(0.5));
                painter.rect_filled(part, 2.0, color);
            }
            let edge = Stroke::new(1.0, theme::hairline());
            painter.rect_stroke(part, 2.0, edge, StrokeKind::Inside);
        }
        if self.colors.is_empty() {
            painter.rect_filled(strip, 2.0, theme::panel());
        }
    }
}

/// Silhueta da peça, acesa na cor dela.
fn draw_kind(painter: &egui::Painter, rect: egui::Rect, kind: i32, tint: Option<Color32>) {
    let line = Stroke::new(1.4, theme::dim());
    let light = tint.unwrap_or(theme::faint());
    let at = |x: f32, y: f32| rect.min + egui::vec2(x, y);
    let block =
        |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(at(x, y), egui::vec2(w, h));
    let outline = |block: egui::Rect| {
        painter.rect_stroke(block, 2.0, line, StrokeKind::Inside);
    };
    match kind {
        // Placa-mãe: soquete, pentes e slots.
        0 => {
            outline(block(3.0, 0.0, 26.0, 26.0));
            painter.rect_filled(block(8.0, 5.0, 8.0, 8.0), 1.0, light);
            for x in [20.0, 24.0] {
                painter.line_segment([at(x, 4.0), at(x, 14.0)], line);
            }
            for y in [17.0, 21.0] {
                painter.line_segment([at(7.0, y), at(25.0, y)], line);
            }
        }
        // Pente: barra de luz em cima, chips e contatos.
        1 => {
            painter.rect_filled(block(0.0, 4.0, 32.0, 4.0), 1.0, light);
            outline(block(0.0, 8.0, 32.0, 13.0));
            for x in [4.0, 11.0, 18.0, 25.0] {
                painter.rect_filled(block(x, 11.0, 4.0, 6.0), 1.0, theme::dim());
            }
        }
        // Placa de vídeo: duas fans e o espelho.
        2 => {
            painter.line_segment([at(0.0, 2.0), at(0.0, 25.0)], line);
            outline(block(2.0, 4.0, 30.0, 17.0));
            for x in [10.0, 24.0] {
                painter.circle_stroke(at(x, 12.5), 5.5, Stroke::new(1.6, light));
                painter.circle_filled(at(x, 12.5), 1.5, light);
            }
        }
        _ => {
            painter.circle_stroke(rect.center(), 11.0, line);
            painter.circle_filled(rect.center(), 5.0, light);
        }
    }
}

/// Barra sem número: cada dispositivo usa uma escala própria, às vezes invertida.
fn level(ui: &mut Ui, label: &str, value: &mut u32, range: [u32; 2]) {
    hint(ui, label);
    ui.add(egui::Slider::new(value, range[0]..=range[1]).show_value(false));
    ui.end_row();
}

/// Escolha da cor: prontas ou livre.
fn brush(ui: &mut Ui, color: &mut [u8; 3]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (name, value) in SWATCHES {
            let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(26.0), Sense::click());
            let chosen = *color == value;
            response
                .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, name));
            let [r, g, b] = value;
            let fill = Color32::from_rgb(r, g, b);
            let dot = rect.shrink(4.0);
            if chosen || response.hovered() || response.has_focus() {
                glow(ui.painter(), dot, 9, 10, fill.gamma_multiply(0.7));
                ui.painter()
                    .circle_stroke(rect.center(), 12.0, Stroke::new(1.5, theme::accent()));
            }
            ui.painter().circle_filled(rect.center(), 9.0, fill);
            ui.painter()
                .circle_stroke(rect.center(), 9.0, Stroke::new(1.0, theme::hairline()));
            if response.on_hover_text(name).clicked() {
                *color = value;
            }
        }
        ui.color_edit_button_srgb(color).on_hover_text("Outra cor");
    });
}

/// LEDs da zona; clicar ou arrastar pinta com a cor do pincel.
fn leds(ui: &mut Ui, zone: &mut Zone, color: [u8; 3]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
        let spots: Vec<egui::Response> = zone
            .colors
            .iter()
            .map(|_| ui.allocate_response(egui::Vec2::splat(24.0), Sense::click_and_drag()))
            .collect();
        // O arraste pertence ao LED em que começou; os vizinhos só veem a posição.
        let pointer = spots
            .iter()
            .find_map(|spot| spot.dragged().then(|| spot.interact_pointer_pos())?);
        for (index, (led, spot)) in zone.colors.iter_mut().zip(spots).enumerate() {
            spot.widget_info(|| {
                let label = format!("{} LED {}", zone.name, index + 1);
                egui::WidgetInfo::labeled(egui::Role::Button, true, label)
            });
            if spot.clicked() || spot.dragged() || pointer.is_some_and(|at| spot.rect.contains(at))
            {
                *led = color;
            }
            let [r, g, b] = *led;
            let fill = Color32::from_rgb(r, g, b);
            if *led != [0; 3] {
                let light = fill.gamma_multiply(0.5);
                glow(ui.painter(), spot.rect.shrink(3.0), 5, 8, light);
            }
            let edge = if spot.hovered() || spot.has_focus() {
                theme::accent()
            } else {
                theme::hairline()
            };
            ui.painter().rect(
                spot.rect.shrink(2.0),
                5.0,
                fill,
                Stroke::new(1.5, edge),
                StrokeKind::Inside,
            );
        }
    });
}

fn enable(zone: &mut Zone, leds: u32, color: [u8; 3]) {
    if zone.colors.is_empty() {
        zone.colors.push(color);
    }
    zone.resize(leds);
}

fn device_ui(
    ui: &mut Ui,
    device: &mut Device,
    seen: &Device,
    color: &mut [u8; 3],
    count: usize,
    busy: bool,
) -> Apply {
    ui.add_space(10.0);
    egui::Grid::new(("rgb", device.index))
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            hint(ui, "Efeito");
            let current = mode_name(&device.modes[device.mode].name).to_string();
            egui::ComboBox::from_id_salt(("efeito", device.index))
                .selected_text(current)
                .width(220.0)
                .height(320.0)
                .show_ui(ui, |ui| {
                    for (index, mode) in device.modes.iter().enumerate() {
                        ui.selectable_value(&mut device.mode, index, mode_name(&mode.name));
                    }
                });
            ui.end_row();
            mode_ui(ui, &mut device.modes[device.mode], &seen.modes[device.mode]);
        });

    let per_led = device.modes[device.mode].color_mode == PER_LED;
    if per_led {
        ui.add_space(14.0);
        section_title(ui, "Cor");
        brush(ui, color);
        ui.add_space(4.0);
        hint(ui, "Escolha a cor e clique ou arraste nos LEDs abaixo.");
    }
    let unused: Vec<&str> = device
        .zones
        .iter()
        .filter(|zone| zone.leds == 0 && !zone.is_resizable())
        .map(|zone| zone.name.as_str())
        .collect();
    let unused = unused.join(", ");
    for zone in &mut device.zones {
        let resizable = zone.is_resizable();
        if !resizable && (zone.colors.is_empty() || !per_led) {
            continue;
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            section_title(ui, &zone.name);
            if per_led && !zone.colors.is_empty() && ui.add(outlined("Pintar tudo")).clicked() {
                zone.colors.fill(*color);
            }
            if resizable {
                let mut count = zone.leds;
                if ui
                    .add(
                        egui::DragValue::new(&mut count)
                            .range(zone.min..=zone.max)
                            .suffix(" LEDs"),
                    )
                    .on_hover_text("Quantos LEDs tem a fita ou os fans ligados nesta porta")
                    .changed()
                {
                    enable(zone, count, *color);
                }
                if zone.leds == 0 && ui.add(outlined("Ativar porta")).clicked() {
                    // Sem saber o tamanho da fita, só a de cor única pode ir ao máximo.
                    let count = if zone.single {
                        zone.max
                    } else {
                        zone.max.min(30)
                    };
                    enable(zone, count, *color);
                }
            }
        });
        if zone.leds == 0 {
            hint(
                ui,
                "Desativada. Ative se houver cooler, fans ou fita nesta porta.",
            );
        } else if zone.single {
            hint(ui, "A placa aceita uma cor para a porta inteira.");
        }
        if per_led {
            leds(ui, zone, *color);
        }
    }
    if !unused.is_empty() {
        ui.add_space(12.0);
        hint(ui, &format!("Sem LEDs que o OpenRGB controle: {unused}"));
    }
    ui.add_space(14.0);
    let mut apply = Apply::No;
    ui.horizontal_wrapped(|ui| {
        if primary(ui, !busy, "Aplicar neste dispositivo") {
            apply = Apply::This;
        }
        if count > 1
            && ui
                .add_enabled(!busy, outlined(&format!("Aplicar nos {count} iguais")))
                .clicked()
        {
            apply = Apply::Twins;
        }
    });
    apply
}

fn mode_ui(ui: &mut Ui, mode: &mut Mode, seen: &Mode) {
    if mode.flags & HAS_BRIGHTNESS != 0 {
        level(ui, "Brilho", &mut mode.brightness, mode.brightness_range);
    }
    if mode.flags & HAS_SPEED != 0 {
        level(ui, "Velocidade", &mut mode.speed, mode.speed_range);
    }
    let colored = if seen.color_mode == RANDOM {
        // O modo já veio em cores automáticas: descobre qual é a alternativa.
        if mode.colors_range[1] > 0 {
            FROM_MODE
        } else {
            PER_LED
        }
    } else {
        seen.color_mode
    };
    let accepts_color = mode.accepts(PER_LED) || mode.accepts(FROM_MODE);
    if mode.flags & HAS_RANDOM != 0 && accepts_color {
        hint(ui, "Cores automáticas");
        let mut random = mode.color_mode == RANDOM;
        if ui.checkbox(&mut random, "").changed() {
            mode.color_mode = if random { RANDOM } else { colored };
        }
        ui.end_row();
    }
    if mode.color_mode == FROM_MODE {
        hint(ui, "Cores");
        ui.horizontal(|ui| {
            for color in &mut mode.colors {
                ui.color_edit_button_srgb(color);
            }
        });
        ui.end_row();
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::mode;
    use super::*;

    #[test]
    fn dragging_backwards_paints_every_led_passed() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut zone = Zone {
            name: "DRAM".into(),
            min: 6,
            max: 6,
            leds: 6,
            single: false,
            colors: vec![[0; 3]; 6],
        };
        let origin = std::cell::Cell::new(egui::Pos2::ZERO);
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                origin.set(ui.next_widget_position());
                leds(ui, &mut zone, [9, 9, 9]);
            });
            output.textures_delta.clear();
        };
        frame(Vec::new());
        // Do quinto LED (índice 4) até o segundo.
        let at = |led: f32| origin.get() + egui::vec2(led * 29.0 + 12.0, 8.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at(4.0))]);
        frame(vec![button(at(4.0), true)]);
        for led in [4.0, 3.0, 2.0, 1.0] {
            frame(vec![egui::Event::PointerMoved(
                at(led) + egui::vec2(1.0, 0.0),
            )]);
        }
        frame(vec![button(at(1.0), false)]);
        let painted: Vec<bool> = zone.colors.iter().map(|c| *c == [9; 3]).collect();
        assert_eq!(painted, [false, true, true, true, true, false]);
    }

    #[test]
    fn devices_render_and_edits_survive_new_ones() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let device = |index, color_mode| Device {
            index,
            kind: 0,
            name: format!("Placa {index}"),
            nth: 0,
            location: String::new(),
            mode: 0,
            modes: vec![mode("Static", u32::MAX, color_mode)],
            zones: vec![Zone {
                name: "ARGB 1".into(),
                min: 0,
                max: 120,
                leds: 10,
                single: false,
                colors: vec![[255, 0, 0]; 10],
            }],
        };
        let mut rgb = Rgb::new(ctx.clone(), Saved::default());
        for (count, color_mode) in [(0, 0), (1, PER_LED), (3, FROM_MODE), (2, RANDOM)] {
            rgb.state.lock().unwrap().devices =
                (0..count).map(|index| device(index, color_mode)).collect();
            rgb.selected = 5;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| rgb.ui(ui));
            output.textures_delta.clear();
            assert_eq!(rgb.drafts.len(), count as usize);
        }

        rgb.drafts[0].zones[0].resize(30);
        rgb.state.lock().unwrap().devices.push(device(2, PER_LED));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| rgb.ui(ui));
        output.textures_delta.clear();
        assert_eq!(rgb.drafts[0].zones[0].colors.len(), 30);

        // Uma peça achada antes não rouba a escolha nem o nome em edição.
        rgb.selected = 1;
        rgb.renaming = Some("Minha placa".into());
        let mut devices = rgb.raw.clone();
        devices.insert(0, device(9, PER_LED));
        rgb.take_list(devices);
        assert_eq!(rgb.drafts[rgb.selected].name, "Placa 1");
        assert!(rgb.renaming.is_some());
    }
}
