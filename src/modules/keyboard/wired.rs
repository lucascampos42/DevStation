//! Teclados RGB comuns, só com iluminação, direto por USB e sem programa extra.
//!
//! Duas famílias: controlador Sonix/EVision dos Redragon (`0c45`) e Logitech G
//! (HID++). Os formatos vêm do que os projetos rgb_keyboard e g810-led
//! documentaram; nenhum desses teclados informa de volta a cor que tem.
//! shortcut: nenhum destes modelos foi testado aqui, conferir quando houver um.

use std::time::{Duration, Instant};

use anyhow::{Context, bail, ensure};
use hidapi::{HidApi, HidDevice};

use super::open;

const TIMEOUT: Duration = Duration::from_millis(500);
/// Brilho e velocidade vão de 0 a 4 nas duas famílias.
pub(super) const MAX_LEVEL: u8 = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Family {
    Sonix,
    Logitech,
}

#[derive(PartialEq, Debug)]
pub(super) struct Model {
    vendor: u16,
    product: u16,
    pub(super) name: &'static str,
    pub(super) family: Family,
    pub(super) numpad: bool,
    /// Aceita uma cor em cada tecla.
    pub(super) per_key: bool,
}

const fn sonix(product: u16, name: &'static str, numpad: bool, per_key: bool) -> Model {
    Model {
        vendor: 0x0C45,
        product,
        name,
        family: Family::Sonix,
        numpad,
        per_key,
    }
}

const fn logitech(product: u16, name: &'static str, numpad: bool, per_key: bool) -> Model {
    Model {
        vendor: 0x046D,
        product,
        name,
        family: Family::Logitech,
        numpad,
        per_key,
    }
}

/// Nos `5004` e `5204` a cor por tecla sai errada, segundo o rgb_keyboard.
pub(super) const MODELS: [Model; 13] = [
    sonix(0x5104, "Redragon K552 Kumara", false, true),
    sonix(
        0x5004,
        "Redragon K556, K582, K587, K589 ou Mitra",
        true,
        false,
    ),
    sonix(0x5204, "Redragon K550 Yama", true, false),
    logitech(0xC336, "Logitech G213", true, false),
    logitech(0xC33A, "Logitech G413", true, false),
    logitech(0xC330, "Logitech G410", false, true),
    logitech(0xC342, "Logitech G512", true, true),
    logitech(0xC33C, "Logitech G513", true, true),
    logitech(0xC333, "Logitech G610", true, true),
    logitech(0xC338, "Logitech G610", true, true),
    logitech(0xC331, "Logitech G810", true, true),
    logitech(0xC337, "Logitech G810", true, true),
    logitech(0xC339, "Logitech G Pro", false, true),
];

/// Nome, código e se o efeito usa a cor escolhida.
pub(super) type Effect = (&'static str, u8, bool);

const SONIX_EFFECTS: [Effect; 19] = [
    ("Fixo", 0x06, true),
    ("Respiração", 0x05, true),
    ("Respiração colorida", 0x04, false),
    ("Onda horizontal", 0x01, true),
    ("Onda vertical", 0x0C, true),
    ("Onda diagonal", 0x10, true),
    ("Pulso", 0x02, true),
    ("Furacão", 0x03, true),
    ("Reativo: tecla", 0x07, true),
    ("Reativo: ondulação", 0x08, true),
    ("Reativo: linha", 0x09, true),
    ("Reativo: cor", 0x11, true),
    ("Cascata", 0x0A, true),
    ("Redemoinho", 0x0B, true),
    ("Senoide", 0x0D, true),
    ("Vórtice", 0x0E, true),
    ("Chuva", 0x0F, true),
    ("Ondulação", 0x12, true),
    ("Desligado", 0x13, false),
];
const SONIX_PER_KEY: u8 = 0x14;

/// O byte alto é o grupo e o baixo a direção da onda; aqui vão em `(grupo << 4) | direção`.
const LOGITECH_EFFECTS: [Effect; 7] = [
    ("Fixo", 0x10, true),
    ("Respiração", 0x20, true),
    ("Ciclo de cores", 0x30, false),
    ("Onda horizontal", 0x41, false),
    ("Onda vertical", 0x42, false),
    ("Onda do centro", 0x43, false),
    ("Desligado", 0x00, false),
];

impl Model {
    pub(super) fn effects(&self) -> &'static [Effect] {
        match self.family {
            Family::Sonix => &SONIX_EFFECTS,
            Family::Logitech => &LOGITECH_EFFECTS,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Look {
    /// Código em `Model::effects`.
    pub(super) effect: u8,
    pub(super) color: [u8; 3],
    pub(super) brightness: u8,
    pub(super) speed: u8,
    /// Cores variadas no lugar da escolhida; só nos Sonix.
    pub(super) rainbow: bool,
}

#[derive(Clone)]
pub(super) enum Order {
    Effect(Look),
    /// Cor de cada tecla, pelo código em `Key::address`.
    Keys(Vec<(u16, [u8; 3])>),
}

pub(super) struct Key {
    pub(super) label: &'static str,
    /// Em unidades de uma tecla comum: x, y, largura e altura.
    pub(super) rect: [f32; 4],
    usage: u8,
    led: u16,
}

impl Key {
    pub(super) fn address(&self, family: Family) -> u16 {
        match family {
            Family::Sonix => self.led,
            Family::Logitech => self.usage.into(),
        }
    }
}

/// Teclas de um bloco contínuo: legenda, código USB e largura.
type Row = &'static [(&'static str, u8, f32)];

const NUMPAD_X: f32 = 18.5;
pub(super) const HEIGHT: f32 = 6.25;

pub(super) fn width(numpad: bool) -> f32 {
    if numpad { NUMPAD_X + 4.0 } else { 18.25 }
}

/// Teclado padrão em ABNT2 ou ANSI. A numeração dos LEDs só vale nos Sonix.
#[rustfmt::skip]
pub(super) fn keys(abnt: bool, numpad: bool) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut add = |x: f32, y: f32, led: u16, row: Row| {
        let mut x = x;
        for (led, (label, usage, width)) in (led..).zip(row) {
            let rect = [x, y, *width, 1.0];
            keys.push(Key {
                label,
                rect,
                usage: *usage,
                led,
            });
            x += width;
        }
    };
    // Primeiro LED de cada bloco; a ordem dentro dele é a da linha.
    let pick = |br: u16, us: u16| if abnt { br } else { us };
    add(0.0, 0.0, pick(0, 1), &[("Esc", 0x29, 1.0)]);
    add(2.0, 0.0, pick(1, 2), &[("F1", 0x3A, 1.0), ("F2", 0x3B, 1.0), ("F3", 0x3C, 1.0), ("F4", 0x3D, 1.0)]);
    add(6.5, 0.0, pick(5, 6), &[("F5", 0x3E, 1.0), ("F6", 0x3F, 1.0), ("F7", 0x40, 1.0), ("F8", 0x41, 1.0)]);
    add(11.0, 0.0, pick(9, 10), &[("F9", 0x42, 1.0), ("F10", 0x43, 1.0), ("F11", 0x44, 1.0), ("F12", 0x45, 1.0)]);
    add(15.25, 0.0, pick(14, 106), &[("Prt", 0x46, 1.0), ("Scr", 0x47, 1.0), ("Pause", 0x48, 1.0)]);

    add(0.0, 1.25, pick(21, 18), if abnt { &[("'", 0x35, 1.0)] } else { &[("`", 0x35, 1.0)] });
    add(1.0, 1.25, pick(22, 19), &[
        ("1", 0x1E, 1.0), ("2", 0x1F, 1.0), ("3", 0x20, 1.0), ("4", 0x21, 1.0), ("5", 0x22, 1.0), ("6", 0x23, 1.0),
        ("7", 0x24, 1.0), ("8", 0x25, 1.0), ("9", 0x26, 1.0), ("0", 0x27, 1.0), ("-", 0x2D, 1.0), ("=", 0x2E, 1.0),
    ]);
    add(13.0, 1.25, pick(34, 98), &[("Back", 0x2A, 2.0)]);
    add(15.25, 1.25, pick(35, 110), &[("Ins", 0x49, 1.0), ("Home", 0x4A, 1.0), ("PgUp", 0x4B, 1.0)]);

    add(0.0, 2.25, pick(42, 35), &[
        ("Tab", 0x2B, 1.5), ("Q", 0x14, 1.0), ("W", 0x1A, 1.0), ("E", 0x08, 1.0), ("R", 0x15, 1.0), ("T", 0x17, 1.0),
        ("Y", 0x1C, 1.0), ("U", 0x18, 1.0), ("I", 0x0C, 1.0), ("O", 0x12, 1.0), ("P", 0x13, 1.0),
    ]);
    if abnt {
        add(11.5, 2.25, 53, &[("´", 0x2F, 1.0), ("[", 0x30, 1.0)]);
    } else {
        add(11.5, 2.25, 46, &[("[", 0x2F, 1.0), ("]", 0x30, 1.0)]);
        add(13.5, 2.25, 64, &[("\\", 0x31, 1.5)]);
    }
    add(15.25, 2.25, pick(56, 113), &[("Del", 0x4C, 1.0), ("End", 0x4D, 1.0), ("PgDn", 0x4E, 1.0)]);

    add(0.0, 3.25, pick(63, 52), &[
        ("Caps", 0x39, 1.75), ("A", 0x04, 1.0), ("S", 0x16, 1.0), ("D", 0x07, 1.0), ("F", 0x09, 1.0), ("G", 0x0A, 1.0),
        ("H", 0x0B, 1.0), ("J", 0x0D, 1.0), ("K", 0x0E, 1.0), ("L", 0x0F, 1.0),
    ]);
    if abnt {
        add(10.75, 3.25, 73, &[("Ç", 0x33, 1.0), ("~", 0x34, 1.0), ("]", 0x32, 1.0)]);
        add(13.75, 3.25, 76, &[("Enter", 0x28, 1.25)]);
        add(0.0, 4.25, 84, &[("Shift", 0xE1, 1.25), ("\\", 0x64, 1.0)]);
    } else {
        add(10.75, 3.25, 62, &[(";", 0x33, 1.0), ("'", 0x34, 1.0)]);
        add(12.75, 3.25, 81, &[("Enter", 0x28, 2.25)]);
        add(0.0, 4.25, 69, &[("Shift", 0xE1, 2.25)]);
    }
    add(2.25, 4.25, pick(86, 70), &[
        ("Z", 0x1D, 1.0), ("X", 0x1B, 1.0), ("C", 0x06, 1.0), ("V", 0x19, 1.0), ("B", 0x05, 1.0), ("N", 0x11, 1.0),
        ("M", 0x10, 1.0), (",", 0x36, 1.0), (".", 0x37, 1.0),
    ]);
    if abnt {
        add(11.25, 4.25, 95, &[(";", 0x38, 1.0), ("/", 0x87, 1.0), ("Shift", 0xE5, 1.75)]);
    } else {
        add(11.25, 4.25, 79, &[("/", 0x38, 1.0), ("Shift", 0xE5, 2.75)]);
    }
    add(16.25, 4.25, pick(99, 96), &[("↑", 0x52, 1.0)]);

    add(0.0, 5.25, pick(105, 86), &[
        ("Ctrl", 0xE0, 1.25), ("Win", 0xE3, 1.25), ("Alt", 0xE2, 1.25), ("Espaço", 0x2C, 6.25), ("AltGr", 0xE6, 1.25),
        ("Fn", 0xE7, 1.25), ("Menu", 0x65, 1.25), ("Ctrl", 0xE4, 1.25),
    ]);
    add(15.25, 5.25, pick(119, 94), &[("←", 0x50, 1.0)]);
    add(16.25, 5.25, pick(120, 95), &[("↓", 0x51, 1.0)]);
    add(17.25, 5.25, pick(121, 97), &[("→", 0x4F, 1.0)]);

    if numpad {
        // Só Logitech: nenhum Sonix com numérico tem cor por tecla aqui.
        let x = NUMPAD_X;
        add(x, 1.25, 0, &[("Num", 0x53, 1.0), ("/", 0x54, 1.0), ("*", 0x55, 1.0), ("-", 0x56, 1.0)]);
        add(x, 2.25, 0, &[("7", 0x5F, 1.0), ("8", 0x60, 1.0), ("9", 0x61, 1.0), ("+", 0x57, 1.0)]);
        add(x, 3.25, 0, &[("4", 0x5C, 1.0), ("5", 0x5D, 1.0), ("6", 0x5E, 1.0)]);
        add(x, 4.25, 0, &[("1", 0x59, 1.0), ("2", 0x5A, 1.0), ("3", 0x5B, 1.0), ("Enter", 0x58, 1.0)]);
        add(x, 5.25, 0, &[("0", 0x62, 2.0), (",", 0x63, 1.0)]);
    }
    keys
}

pub(super) fn find(api: &HidApi) -> Option<&'static Model> {
    MODELS.iter().find(|model| {
        api.device_list()
            .any(|d| d.vendor_id() == model.vendor && d.product_id() == model.product)
    })
}

/// Abre só a interface de configuração, nunca a que carrega as teclas digitadas.
fn config(api: &HidApi, model: &Model, page: u16, usage: Option<u16>) -> anyhow::Result<HidDevice> {
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == model.vendor
                && d.product_id() == model.product
                && d.usage_page() == page
                && usage.is_none_or(|usage| d.usage() == usage)
        })
        .context("a interface de iluminação deste teclado não apareceu")?;
    open(api, info.path())
}

pub(super) fn apply(api: &HidApi, model: &Model, order: &Order) -> anyhow::Result<()> {
    match model.family {
        Family::Sonix => {
            let device = config(api, model, 0xFF1C, None)?;
            sonix_frames(order)
                .iter()
                .try_for_each(|frame| sonix_send(&device, frame))
        }
        Family::Logitech => {
            // No Windows cada tamanho de relatório é um dispositivo à parte.
            let link = HidPp {
                long: config(api, model, 0xFF43, Some(0x0602))?,
                wide: config(api, model, 0xFF43, Some(0x0604)).ok(),
            };
            link.apply(order)
        }
    }
}

type Frame = [u8; 64];

/// Grava `data` em `address` da configuração; 0x11 é a área das teclas.
fn sonix_write(area: u8, address: u16, data: &[u8]) -> Frame {
    let mut frame = [0; 64];
    let [low, high] = address.to_le_bytes();
    frame[3..7].copy_from_slice(&[area, data.len() as u8, low, high]);
    frame[8..8 + data.len()].copy_from_slice(data);
    sonix_seal(frame)
}

fn sonix_mark(command: u8) -> Frame {
    let mut frame = [0; 64];
    frame[3] = command;
    sonix_seal(frame)
}

/// Número do relatório e a soma do resto.
fn sonix_seal(mut frame: Frame) -> Frame {
    let sum: u16 = frame[3..].iter().map(|b| u16::from(*b)).sum();
    frame[0] = 0x04;
    frame[1..3].copy_from_slice(&sum.to_le_bytes());
    frame
}

fn sonix_frames(order: &Order) -> Vec<Frame> {
    const SETTINGS: u8 = 0x06;
    const KEYS: u8 = 0x11;
    let mut frames = vec![sonix_mark(0x01)];
    match order {
        Order::Effect(look) => {
            let slow = MAX_LEVEL - look.speed.min(MAX_LEVEL);
            frames.extend([
                sonix_write(SETTINGS, 0, &[look.effect]),
                sonix_write(SETTINGS, 1, &[look.brightness.min(MAX_LEVEL)]),
                sonix_write(SETTINGS, 2, &[slow]),
                sonix_write(SETTINGS, 4, &[look.rainbow.into()]),
                sonix_write(SETTINGS, 5, &look.color),
            ]);
        }
        Order::Keys(colors) => {
            frames.push(sonix_write(SETTINGS, 0, &[SONIX_PER_KEY]));
            frames.extend(
                colors
                    .iter()
                    .map(|(led, color)| sonix_write(KEYS, led * 3, color)),
            );
        }
    }
    frames.push(sonix_mark(0x02));
    frames
}

fn sonix_send(device: &HidDevice, frame: &Frame) -> anyhow::Result<()> {
    device.write(frame)?;
    let mut answer = [0; 64];
    ensure!(
        device.read_timeout(&mut answer, TIMEOUT.as_millis() as i32)? > 0,
        "o teclado não respondeu"
    );
    Ok(())
}

/// Protocolo HID++ 2.0 dos Logitech.
struct HidPp {
    long: HidDevice,
    wide: Option<HidDevice>,
}

const LONG: usize = 20;
const WIRED: u8 = 0xFF;
/// Identifica as respostas que são nossas.
const TAG: u8 = 0x0A;
const EFFECTS: u16 = 0x8070;
const PER_KEY: u16 = 0x8080;

fn logitech_effect(feature: u8, look: Look) -> [u8; LONG] {
    // Período de um ciclo, do mais lento ao mais rápido.
    let period = 12_000_u16 - 2_500 * u16::from(look.speed.min(MAX_LEVEL));
    let [high, low] = period.to_be_bytes();
    let light = u16::from(look.brightness.min(MAX_LEVEL));
    let [r, g, b] = look
        .color
        .map(|c| (u16::from(c) * light / u16::from(MAX_LEVEL)) as u8);
    let (group, way) = (look.effect >> 4, look.effect & 0x0F);
    let mut frame = [0; LONG];
    frame[..16].copy_from_slice(&[
        0x11,
        WIRED,
        feature,
        0x30 | TAG,
        0,
        group,
        r,
        g,
        b,
        high,
        low,
        high,
        low,
        way,
        100,
        high,
    ]);
    frame
}

/// Até 14 teclas por pacote.
fn logitech_keys(feature: u8, colors: &[(u16, [u8; 3])]) -> Vec<Frame> {
    colors
        .chunks(14)
        .map(|chunk| {
            let mut frame = [0; 64];
            frame[..8].copy_from_slice(&[0x12, WIRED, feature, 0x30 | TAG, 0, 1, 0, 14]);
            for (slot, (usage, [r, g, b])) in
                frame[8..].as_chunks_mut::<4>().0.iter_mut().zip(chunk)
            {
                *slot = [*usage as u8, *r, *g, *b];
            }
            frame
        })
        .collect()
}

/// `None` se o relatório não responde a `sent`.
fn logitech_reply(sent: &[u8], report: &[u8]) -> Option<anyhow::Result<u8>> {
    match report {
        [_, WIRED, 0xFF, feature, function, code, ..] if sent[2..4] == [*feature, *function] => {
            Some(Err(anyhow::anyhow!("o teclado recusou (erro {code})")))
        }
        [_, WIRED, feature, function, value, ..] if sent[2..4] == [*feature, *function] => {
            Some(Ok(*value))
        }
        _ => None,
    }
}

impl HidPp {
    fn call(&self, frame: &[u8]) -> anyhow::Result<u8> {
        let wide = self.wide.as_ref().unwrap_or(&self.long);
        let target = if frame.len() > LONG { wide } else { &self.long };
        target.write(frame)?;
        let end = Instant::now() + TIMEOUT;
        while Instant::now() < end {
            // A resposta pode vir em qualquer um dos dois tamanhos.
            for device in [&self.long, wide] {
                let mut report = [0; 64];
                let size = device.read_timeout(&mut report, 5)?;
                if let Some(reply) = logitech_reply(frame, &report[..size]) {
                    return reply;
                }
            }
        }
        bail!("o teclado não respondeu")
    }

    /// A posição de cada função muda de modelo para modelo: pergunta ao teclado.
    fn feature(&self, id: u16) -> anyhow::Result<u8> {
        let [high, low] = id.to_be_bytes();
        let mut frame = [0; LONG];
        frame[..6].copy_from_slice(&[0x11, WIRED, 0, TAG, high, low]);
        let index = self.call(&frame)?;
        ensure!(index != 0, "este teclado não tem a função {id:04x}");
        Ok(index)
    }

    fn apply(&self, order: &Order) -> anyhow::Result<()> {
        match order {
            Order::Effect(look) => {
                self.call(&logitech_effect(self.feature(EFFECTS)?, *look))?;
            }
            Order::Keys(colors) => {
                let feature = self.feature(PER_KEY)?;
                for frame in logitech_keys(feature, colors) {
                    self.call(&frame)?;
                }
                let mut commit = [0; LONG];
                commit[..4].copy_from_slice(&[0x11, WIRED, feature, 0x50 | TAG]);
                self.call(&commit)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: Look = Look {
        effect: 0x06,
        color: [0xFF, 0x80, 0],
        brightness: 4,
        speed: 1,
        rainbow: false,
    };

    /// Valores capturados do programa do fabricante, publicados no rgb_keyboard.
    #[test]
    fn sonix_frames_match_the_captures() {
        let frames = sonix_frames(&Order::Effect(LOOK));
        let heads: Vec<_> = frames.iter().map(|f| f[..9].to_vec()).collect();
        assert_eq!(heads[0], [4, 1, 0, 1, 0, 0, 0, 0, 0]);
        assert_eq!(heads[1], [4, 0x0D, 0, 6, 1, 0, 0, 0, 6]);
        assert_eq!(heads[2], [4, 0x0C, 0, 6, 1, 1, 0, 0, 4]);
        assert_eq!(heads[3], [4, 0x0C, 0, 6, 1, 2, 0, 0, 3]);
        assert_eq!(frames[5][3..11], [6, 3, 5, 0, 0, 0xFF, 0x80, 0]);
        assert_eq!(heads[6], [4, 2, 0, 2, 0, 0, 0, 0, 0]);
    }

    #[test]
    #[rustfmt::skip]
    fn sonix_key_addresses_match_the_captures() {
        let at = |abnt: bool, label: &str| {
            let keys = keys(abnt, false);
            keys.iter().find(|key| key.label == label).unwrap().led * 3
        };
        for (label, address) in [
            ("Esc", 0x000), ("F12", 0x024), ("Pause", 0x030), ("=", 0x063), ("Back", 0x066), ("PgUp", 0x06F),
            ("P", 0x09C), ("[", 0x0A2), ("PgDn", 0x0AE), ("Ç", 0x0DB), ("~", 0x0DE), ("Enter", 0x0E4), ("\\", 0x0FF),
            ("M", 0x114), (";", 0x11D), ("/", 0x120), ("↑", 0x129), ("Espaço", 0x144), ("Menu", 0x14D), ("→", 0x16B),
        ] {
            assert_eq!(at(true, label), address, "ABNT2 {label}");
        }
        for (label, address) in [
            ("Esc", 0x003), ("F12", 0x027), ("Pause", 0x144), ("=", 0x05A), ("Back", 0x126), ("PgUp", 0x150),
            ("P", 0x087), ("]", 0x08D), ("\\", 0x0C0), ("PgDn", 0x159), ("'", 0x0BD), ("Enter", 0x0F3), ("M", 0x0E4),
            ("/", 0x0ED), ("↑", 0x120), ("←", 0x11A), ("↓", 0x11D), ("→", 0x123), ("Espaço", 0x10B), ("Menu", 0x114),
        ] {
            assert_eq!(at(false, label), address, "ANSI {label}");
        }
    }

    #[test]
    fn keys_do_not_overlap() {
        for (abnt, numpad) in [(true, true), (true, false), (false, true), (false, false)] {
            let keys = keys(abnt, numpad);
            for (i, a) in keys.iter().enumerate() {
                let [x, y, w, h] = a.rect;
                assert!(x + w <= width(numpad) && y + h <= HEIGHT, "{}", a.label);
                for b in &keys[i + 1..] {
                    let [bx, by, bw, bh] = b.rect;
                    let apart = x + w <= bx || bx + bw <= x || y + h <= by || by + bh <= y;
                    assert!(apart, "{} sobre {}", a.label, b.label);
                    assert_ne!(a.usage, b.usage, "{} e {}", a.label, b.label);
                    assert!(numpad || a.led != b.led, "{} e {}", a.label, b.label);
                }
            }
        }
    }

    #[test]
    fn logitech_frames_and_replies() {
        let look = Look {
            effect: 0x41,
            brightness: 2,
            ..LOOK
        };
        let frame = logitech_effect(0x0D, look);
        // 9500 ms = 0x251C.
        assert_eq!(
            frame[..16],
            [
                0x11, 0xFF, 0x0D, 0x3A, 0, 4, 0x7F, 0x40, 0, 0x25, 0x1C, 0x25, 0x1C, 1, 100, 0x25
            ]
        );
        let frames = logitech_keys(0x0C, &[(4, [1, 2, 3]); 15]);
        assert_eq!(frames.len(), 2);
        assert_eq!(
            frames[1][..13],
            [0x12, 0xFF, 0x0C, 0x3A, 0, 1, 0, 14, 4, 1, 2, 3, 0]
        );

        let ok = logitech_reply(&frame, &[0x11, 0xFF, 0x0D, 0x3A, 7, 0]);
        assert_eq!(ok.unwrap().unwrap(), 7);
        let refused = logitech_reply(&frame, &[0x11, 0xFF, 0xFF, 0x0D, 0x3A, 2]);
        assert!(refused.unwrap().is_err());
        assert!(logitech_reply(&frame, &[0x11, 0xFF, 0x0D, 0x2A, 7, 0]).is_none());
        assert!(logitech_reply(&frame, &[]).is_none());
    }
}
