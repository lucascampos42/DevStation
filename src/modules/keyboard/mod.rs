//! Teclado magnético: atuação, função e cor de cada tecla, mais a iluminação,
//! pela interface de configuração HID.
//!
//! Plataforma W669/Artery (`2e3c:c365`), testada num Redragon K686 ABNT2. O
//! protocolo vem da documentação do aulactl e do PeriHub (MIT) e do AulaControl
//! (Apache-2.0). Nada aqui manda calibração, macro, reset ou firmware.

use std::ffi::{CStr, CString};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, bail, ensure};
use eframe::egui;
use hidapi::{HidApi, HidDevice};

mod layout;
mod ui;
mod wired;

pub(in crate::modules) use ui::usb_keys;

use layout::{FN, KEYS};

const VENDOR: u16 = 0x2E3C;
const PRODUCT: u16 = 0xC365;
/// Página de uso FF1B: a interface de configuração. As outras carregam as teclas digitadas.
const CONFIG_PAGE: u16 = 0xFF1B;

/// Número do relatório e mais 63 bytes.
const REPORT: usize = 64;
const REPORT_ID: u8 = 0x01;
const DEVICE_INFO: u8 = 0x0D;
const LIGHT: u8 = 0x07;
const COLORS: u8 = 0x09;
const KEYMAP: u8 = 0x18;
const TRIGGER: u8 = 0x21;
/// Código do produto cuja disposição de teclas conhecemos. Outros só têm a iluminação.
const K686_BR: &str = "7431BRHEXYXJCARGB";

/// O firmware guarda tudo numa matriz de 6 x 22 posições.
const COLUMNS: usize = 22;
const SLOTS: usize = 6 * COLUMNS;
/// Cor (3 bytes por posição) e função (4 bytes), em páginas.
const COLORS_LEN: usize = SLOTS * 3;
const COLORS_PAGE: usize = 54;
const MAP_LEN: usize = SLOTS * 4;
const MAP_PAGE: usize = 56;
const VALUES: usize = 12;
/// Velocidade e brilho vão de 0 a 4.
const MAX_LEVEL: u8 = 4;

const TIMEOUT: Duration = Duration::from_millis(500);
/// O teclado nem sempre responde a uma escrita; a releitura é que confirma.
const ACK: Duration = Duration::from_millis(300);

/// Curso em centésimos de milímetro, nos limites que o K686 informa.
const TRAVEL: std::ops::RangeInclusive<u16> = 10..=340;
const SENSITIVITY: std::ops::RangeInclusive<u16> = 1..=170;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// Aciona e solta sempre no mesmo ponto.
    Fixed = 0,
    /// Rapid trigger: solta e reaciona conforme a tecla sobe e desce.
    Rapid = 12,
    /// Rapid trigger com sensibilidades separadas para descer e subir.
    RapidSplit = 13,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Trigger {
    mode: Mode,
    travel: u16,
    press: u16,
    release: u16,
}

impl Trigger {
    /// Resposta: eco, modo, quatro bytes baixos, quatro altos, linha e coluna.
    fn parse(answer: &[u8; REPORT], index: usize) -> anyhow::Result<Self> {
        let b = &answer[6..18];
        ensure!(
            b[0] == 5 && usize::from(b[10]) * COLUMNS + usize::from(b[11]) == index,
            "resposta de outra tecla"
        );
        let value = |at: usize| u16::from_le_bytes([b[at], b[at + 4]]);
        Ok(Self {
            mode: match b[1] {
                0 => Mode::Fixed,
                12 => Mode::Rapid,
                13 => Mode::RapidSplit,
                other => bail!("modo de atuação {other} desconhecido"),
            },
            travel: value(2),
            press: value(4),
            release: value(5),
        })
    }

    /// Dentro dos limites, e com uma sensibilidade só fora do modo separado.
    fn normalized(self) -> Self {
        let press = self.press.clamp(*SENSITIVITY.start(), *SENSITIVITY.end());
        Self {
            mode: self.mode,
            travel: self.travel.clamp(*TRAVEL.start(), *TRAVEL.end()),
            press,
            release: if self.mode == Mode::Rapid {
                press
            } else {
                self.release.clamp(*SENSITIVITY.start(), *SENSITIVITY.end())
            },
        }
    }

    /// Um quadro vale para todas as teclas marcadas na máscara (bit = linha, byte = coluna).
    fn frame(self, keys: &[usize]) -> [u8; REPORT] {
        let mut frame = request(TRIGGER, 0);
        frame[5] = 0x18;
        frame[6] = self.mode as u8;
        for index in keys {
            frame[7 + index % COLUMNS] |= 1 << (index / COLUMNS);
        }
        for (at, value) in [self.travel, self.travel, self.press, self.release]
            .into_iter()
            .enumerate()
        {
            let [low, high] = value.to_le_bytes();
            frame[29 + at] = low;
            frame[33 + at] = high;
        }
        frame
    }
}

/// O que a tela pede para gravar. As teclas vão pelo índice da matriz.
#[derive(Clone)]
enum Change {
    Light(Light),
    Trigger(Vec<usize>, Trigger),
    /// `None` devolve a função de fábrica.
    Map(Vec<usize>, Option<[u8; 4]>),
    /// Cor das marcadas e das demais; `None` mantém as demais como estão.
    Color(Vec<usize>, [u8; 3], Option<[u8; 3]>),
    /// Iluminação de um teclado comum.
    Wired(&'static wired::Model, wired::Order),
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Light {
    mode: u8,
    brightness: u8,
    speed: u8,
    color: [u8; 3],
    second: [u8; 3],
    /// O que cada número faz depende do efeito e não é documentado: volta como veio.
    direction: u8,
    /// 1: o efeito percorre todas as cores.
    rainbow: u8,
    /// 0 aceso, 1 apagado: volta como veio.
    power: u8,
}

impl Light {
    /// Comando, `00 00 00`, tamanho e os 12 valores.
    fn parse(answer: &[u8; REPORT]) -> anyhow::Result<Self> {
        let v = &answer[6..6 + VALUES];
        ensure!(
            usize::from(answer[5]) >= VALUES && v[1] <= MAX_LEVEL && v[2] <= MAX_LEVEL,
            "o teclado respondeu fora do formato conhecido"
        );
        Ok(Self {
            mode: v[0],
            brightness: v[1],
            speed: v[2],
            color: [v[3], v[4], v[5]],
            second: [v[6], v[7], v[8]],
            direction: v[9],
            rainbow: v[10],
            power: v[11],
        })
    }

    fn frame(&self) -> [u8; REPORT] {
        let mut frame = request(LIGHT, 0);
        // A escrita declara 14 bytes, embora a leitura devolva 12.
        frame[5] = 0x0E;
        let [r, g, b] = self.color;
        let [r2, g2, b2] = self.second;
        frame[6..6 + VALUES].copy_from_slice(&[
            self.mode,
            self.brightness,
            self.speed,
            r,
            g,
            b,
            r2,
            g2,
            b2,
            self.direction,
            self.rainbow,
            self.power,
        ]);
        frame
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Board {
    name: String,
    /// Último campo do modelo, como `V3.18.03`.
    firmware: String,
    light: Light,
    /// Só quando a disposição das teclas é conhecida.
    keys: Option<Keys>,
}

#[derive(Clone, PartialEq, Debug)]
struct Keys {
    /// Na ordem de `KEYS`.
    triggers: Vec<Trigger>,
    map: Vec<u8>,
    /// O teclado guarda dois conjuntos de cores; este é o que está em uso.
    color_slot: u8,
    colors: Vec<u8>,
}

impl Keys {
    /// Função gravada na tecla; zerada significa a de fábrica.
    fn entry(&self, key: &layout::Key) -> [u8; 4] {
        let at = key.index * 4;
        let entry = [0, 1, 2, 3].map(|i| self.map[at + i]);
        if entry == [0; 4] { factory(key) } else { entry }
    }

    fn color(&self, index: usize) -> [u8; 3] {
        [0, 1, 2].map(|i| self.colors[index * 3 + i])
    }
}

fn factory(key: &layout::Key) -> [u8; 4] {
    [u8::from(key.usage == FN), key.usage, 0, 0]
}

#[derive(Default)]
struct State {
    board: Option<Board>,
    /// Teclado comum, quando há um conhecido.
    other: Option<&'static wired::Model>,
    message: Option<String>,
    denied: bool,
    busy: bool,
}

pub(crate) struct Keyboard {
    state: Arc<Mutex<State>>,
    loaded: bool,
    /// Última leitura que a tela recebeu; quando muda, o rascunho recomeça dela.
    seen: Option<Board>,
    light: Option<Light>,
    tab: usize,
    selected: std::collections::BTreeSet<usize>,
    trigger: Trigger,
    /// Função escolhida para as teclas marcadas; `None` é a de fábrica.
    action: Option<[u8; 4]>,
    color: [u8; 3],
    rest: Option<[u8; 3]>,
    wired: ui::Wired,
    ctx: egui::Context,
}

impl Keyboard {
    pub(crate) fn new(ctx: egui::Context) -> Self {
        Self {
            state: Arc::default(),
            loaded: false,
            seen: None,
            light: None,
            tab: 0,
            selected: std::collections::BTreeSet::new(),
            trigger: Trigger {
                mode: Mode::Fixed,
                travel: 170,
                press: 50,
                release: 50,
            },
            action: None,
            color: [255, 0, 0],
            rest: Some([255; 3]),
            wired: ui::Wired::default(),
            ctx,
        }
    }

    pub(crate) fn refresh(&mut self) {
        self.loaded = true;
        // Descarta o que não foi aplicado: a tela volta ao que está no teclado.
        self.seen = None;
        self.spawn(None);
    }

    /// Aplica (se houver o quê) e relê, fora da thread da tela e uma vez por vez.
    fn spawn(&self, change: Option<Change>) {
        {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            if state.busy {
                return;
            }
            state.busy = true;
        }
        let state = self.state.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let api = HidApi::new().context("falha ao procurar teclados USB");
            let result = match (&api, &change) {
                (Ok(api), Some(Change::Wired(model, order))) => wired::apply(api, model, order)
                    .map(|()| Some("Enviado ao teclado.".to_string())),
                (Ok(api), Some(change)) => apply(api, change)
                    .map(|()| Some("Aplicado e conferido no teclado.".to_string())),
                _ => Ok(None),
            };
            let other = api.as_ref().ok().and_then(wired::find);
            let board = api.and_then(|api| read(&api));
            if let Ok(mut state) = state.lock() {
                state.busy = false;
                state.denied =
                    board.as_ref().is_err_and(is_denied) || result.as_ref().is_err_and(is_denied);
                state.other = other;
                state.message = match (&result, &board) {
                    (Err(err), _) | (_, Err(err)) => Some(format!("Falha: {err:#}")),
                    (Ok(message), Ok(_)) => message.clone(),
                };
                state.board = board.ok().flatten();
            }
            ctx.request_repaint();
        });
    }
}

fn is_denied(err: &anyhow::Error) -> bool {
    // A hidapi só entrega o erro de abertura como texto.
    format!("{err:#}").contains("os error 13")
}

/// Nome do teclado e o caminho da interface de configuração.
fn find(api: &HidApi) -> Option<(String, CString)> {
    api.device_list()
        .find(|d| {
            d.vendor_id() == VENDOR && d.product_id() == PRODUCT && d.usage_page() == CONFIG_PAGE
        })
        .map(|d| {
            let name = d.product_string().unwrap_or("Teclado").trim();
            (name.to_string(), d.path().to_owned())
        })
}

fn open(api: &HidApi, path: &CStr) -> anyhow::Result<HidDevice> {
    api.open_path(path)
        .context("não foi possível abrir o teclado")
}

fn request(command: u8, second: u8) -> [u8; REPORT] {
    let mut frame = [0; REPORT];
    frame[..3].copy_from_slice(&[REPORT_ID, command, second]);
    frame
}

/// Próxima resposta a `command` dentro do prazo; pula relatórios espontâneos.
fn answer(file: &HidDevice, command: u8, wait: Duration) -> anyhow::Result<Option<[u8; REPORT]>> {
    let end = Instant::now() + wait;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        let mut report = [0; REPORT];
        let size = file.read_timeout(&mut report, left.as_millis() as i32 + 1)?;
        if size == REPORT && report[..2] == [REPORT_ID, command] {
            return Ok(Some(report));
        }
    }
}

fn ask(file: &HidDevice, frame: &[u8; REPORT]) -> anyhow::Result<[u8; REPORT]> {
    file.write(frame)?;
    answer(file, frame[1], TIMEOUT)?.context("o teclado não respondeu")
}

/// Uma leitura devolve a tabela inteira em páginas numeradas.
fn read_table(
    file: &HidDevice,
    command: u8,
    selector: u8,
    len: usize,
    page: usize,
) -> anyhow::Result<Vec<u8>> {
    file.write(&request(command, 0x80 | selector))?;
    let mut table = Vec::with_capacity(len);
    while table.len() < len {
        let report = answer(file, command, TIMEOUT)?.context("o teclado não respondeu")?;
        let size = page.min(len - table.len());
        ensure!(
            report[2] == 0x80 | selector
                && usize::from(report[4]) == table.len() / page
                && usize::from(report[5]) == size,
            "página fora de ordem na leitura do teclado"
        );
        table.extend_from_slice(&report[6..6 + size]);
    }
    Ok(table)
}

fn write_table(
    file: &HidDevice,
    command: u8,
    selector: u8,
    table: &[u8],
    page: usize,
) -> anyhow::Result<()> {
    for (number, chunk) in table.chunks(page).enumerate() {
        let mut frame = request(command, selector);
        frame[4] = u8::try_from(number)?;
        frame[5] = u8::try_from(chunk.len())?;
        frame[6..6 + chunk.len()].copy_from_slice(chunk);
        ask(file, &frame)?;
    }
    Ok(())
}

fn read_light(file: &HidDevice) -> anyhow::Result<Light> {
    Light::parse(&ask(file, &request(LIGHT, 1))?)
}

fn write_light(file: &HidDevice, light: &Light) -> anyhow::Result<()> {
    file.write(&light.frame())?;
    // Se vier confirmação, ela tem o mesmo comando da leitura seguinte.
    while answer(file, LIGHT, ACK)?.is_some() {}
    ensure!(
        read_light(file)? == *light,
        "o teclado não aceitou essa iluminação"
    );
    Ok(())
}

fn read_trigger(file: &HidDevice, index: usize) -> anyhow::Result<Trigger> {
    let mut frame = request(TRIGGER, 0);
    frame[5..9].copy_from_slice(&[
        0x18,
        5,
        u8::try_from(index / COLUMNS)?,
        u8::try_from(index % COLUMNS)?,
    ]);
    Trigger::parse(&ask(file, &frame)?, index)
}

fn read_map(file: &HidDevice) -> anyhow::Result<Vec<u8>> {
    read_table(file, KEYMAP, 0, MAP_LEN, MAP_PAGE)
}

/// Conjunto de cores em uso e o conteúdo dele.
fn read_colors(file: &HidDevice) -> anyhow::Result<(u8, Vec<u8>)> {
    let slot = ask(file, &request(COLORS, 0x20))?[2];
    ensure!(slot < 2, "conjunto de cores {slot} desconhecido");
    Ok((
        slot,
        read_table(file, COLORS, slot, COLORS_LEN, COLORS_PAGE)?,
    ))
}

/// Produto e firmware, se for da plataforma: `W669,34,KB,FR,<produto>,V3.18.03`.
fn identity(report: &[u8; REPORT]) -> Option<(String, String)> {
    let text = String::from_utf8_lossy(&report[6..]);
    let fields: Vec<&str> = text.split('\0').next()?.split(',').collect();
    match fields[..] {
        ["W669", _, _, _, product, firmware] => Some((product.to_string(), firmware.to_string())),
        _ => None,
    }
}

/// Abre o teclado e confere a plataforma antes de qualquer outra coisa.
fn connect(api: &HidApi, path: &CStr) -> anyhow::Result<(HidDevice, String, String)> {
    let file = open(api, path)?;
    file.write(&request(DEVICE_INFO, 0))?;
    // Duas respostas, em qualquer ordem: modelo e data do firmware.
    let mut found = None;
    for _ in 0..2 {
        if let Some(report) = answer(&file, DEVICE_INFO, TIMEOUT)? {
            found = found.or(identity(&report));
        }
    }
    let (product, firmware) =
        found.context("o teclado não se identificou como um modelo conhecido")?;
    Ok((file, product, firmware))
}

/// `None` quando não há teclado compatível ligado.
fn read(api: &HidApi) -> anyhow::Result<Option<Board>> {
    let Some((name, path)) = find(api) else {
        return Ok(None);
    };
    let (file, product, firmware) = connect(api, &path)?;
    let light = read_light(&file)?;
    let keys = if product == K686_BR {
        let triggers = KEYS
            .iter()
            .map(|key| read_trigger(&file, key.index))
            .collect::<anyhow::Result<_>>()?;
        let map = read_map(&file)?;
        let (color_slot, colors) = read_colors(&file)?;
        Some(Keys {
            triggers,
            map,
            color_slot,
            colors,
        })
    } else {
        None
    };
    Ok(Some(Board {
        name,
        firmware,
        light,
        keys,
    }))
}

/// Tabela de funções com as teclas trocadas. Parte das funções de fábrica
/// onde a tabela está zerada, como o programa do fabricante faz.
fn remapped(current: &[u8], keys: &[usize], action: Option<[u8; 4]>) -> Vec<u8> {
    let mut table = current.to_vec();
    for key in &KEYS {
        let entry = &mut table[key.index * 4..key.index * 4 + 4];
        // A Fn não muda: sem ela as funções do próprio teclado ficam inacessíveis.
        let chosen = keys.contains(&key.index) && key.usage != FN;
        if chosen {
            entry.copy_from_slice(&action.unwrap_or(factory(key)));
        } else if *entry == [0; 4] || key.usage == FN {
            entry.copy_from_slice(&factory(key));
        }
    }
    table
}

fn painted(current: &[u8], keys: &[usize], color: [u8; 3], rest: Option<[u8; 3]>) -> Vec<u8> {
    let mut table = current.to_vec();
    for key in &KEYS {
        let chosen = if keys.contains(&key.index) {
            Some(color)
        } else {
            rest
        };
        if let Some(chosen) = chosen {
            table[key.index * 3..key.index * 3 + 3].copy_from_slice(&chosen);
        }
    }
    table
}

fn apply(api: &HidApi, change: &Change) -> anyhow::Result<()> {
    let (_, path) = find(api).context("teclado desconectado")?;
    let (file, product, _) = connect(api, &path)?;
    let file = &file;
    ensure!(
        product == K686_BR || matches!(change, Change::Light(_)),
        "ajuste por tecla não disponível neste modelo"
    );
    match change {
        Change::Wired(..) => bail!("ajuste de outro teclado"),
        Change::Light(light) => write_light(file, light),
        Change::Trigger(keys, trigger) => {
            let trigger = trigger.normalized();
            ask(file, &trigger.frame(keys))?;
            for index in keys {
                ensure!(
                    read_trigger(file, *index)? == trigger,
                    "o teclado não guardou a atuação"
                );
            }
            Ok(())
        }
        Change::Map(keys, action) => {
            let table = remapped(&read_map(file)?, keys, *action);
            write_table(file, KEYMAP, 0, &table, MAP_PAGE)?;
            ensure!(
                read_map(file)? == table,
                "o teclado não guardou a função das teclas"
            );
            Ok(())
        }
        Change::Color(keys, color, rest) => {
            let (slot, current) = read_colors(file)?;
            let table = painted(&current, keys, *color, *rest);
            // Gravar as cores também liga o efeito "Cor por tecla".
            write_table(file, COLORS, slot, &table, COLORS_PAGE)?;
            ensure!(
                read_colors(file)?.1 == table,
                "o teclado não guardou as cores"
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(bytes: &[u8]) -> [u8; REPORT] {
        let mut report = [0; REPORT];
        report[..bytes.len()].copy_from_slice(bytes);
        report
    }

    /// Respostas reais de um K686 ABNT2, firmware V3.18.03.
    #[test]
    fn light_parses_and_goes_back_unchanged() {
        let bytes = [2, 4, 3, 0xFF, 0, 0, 0, 0, 0, 0, 1, 0];
        let mut raw = vec![1, 7, 0, 0, 0, 0x0C];
        raw.extend(bytes);
        let light = Light::parse(&report(&raw)).unwrap();
        assert_eq!((light.mode, light.brightness, light.speed), (2, 4, 3));
        let frame = light.frame();
        assert_eq!(frame[..6], [1, 7, 0, 0, 0, 0x0E]);
        assert_eq!(frame[6..18], bytes);
        assert!(frame[18..].iter().all(|b| *b == 0));
        assert!(Light::parse(&report(&[1, 7, 0, 0, 0, 3, 0, 4, 4])).is_err());
        assert!(Light::parse(&report(&[1, 7, 0, 0, 0, 0x0C, 0, 9, 4])).is_err());
    }

    #[test]
    fn identity_needs_the_platform() {
        let mut model = vec![1, 0x0D, 0, 0, 0, 0x32];
        model.extend(b"W669,34,KB,FR,7431BRHEXYXJCARGB,V3.18.03");
        let expected = (K686_BR.to_string(), "V3.18.03".to_string());
        assert_eq!(identity(&report(&model)), Some(expected));
        model[6] = b'X';
        assert_eq!(identity(&report(&model)), None);
    }

    #[test]
    fn trigger_frames_match_the_protocol() {
        // Tecla 45 (Q), atuação em 1,70 mm: resposta lida do teclado.
        let raw = [
            1, 0x21, 0, 0, 0, 0x0C, 5, 0, 0xAA, 0xAA, 1, 1, 0, 0, 0, 0, 2, 1,
        ];
        let trigger = Trigger::parse(&report(&raw), 45).unwrap();
        assert_eq!((trigger.mode, trigger.travel), (Mode::Fixed, 170));
        assert!(Trigger::parse(&report(&raw), 46).is_err());

        let frame = Trigger {
            mode: Mode::Rapid,
            travel: 999,
            press: 30,
            release: 5,
        }
        .normalized()
        .frame(&[22, 45]);
        assert_eq!(frame[5..9], [0x18, 12, 1 << 1, 1 << 2]);
        // 3,40 mm = 0x0154, e a sensibilidade de subida segue a de descida.
        assert_eq!(frame[29..37], [0x54, 0x54, 30, 30, 1, 1, 0, 0]);
    }

    #[test]
    fn remap_fills_factory_functions_and_keeps_fn() {
        let fn_key = KEYS.iter().find(|key| key.usage == FN).unwrap().index;
        let caps = 66;
        let table = remapped(&[0; MAP_LEN], &[caps, fn_key], Some([0, 0x29, 0, 0]));
        assert_eq!(table[caps * 4..caps * 4 + 4], [0, 0x29, 0, 0]);
        assert_eq!(table[fn_key * 4..fn_key * 4 + 4], [1, FN, 0, 0]);
        assert_eq!(table[45 * 4..45 * 4 + 4], [0, 0x14, 0, 0]);
        // O botão giratório (18) não é tecla: segue zerado.
        assert_eq!(table[18 * 4..18 * 4 + 4], [0; 4]);
        // Uma segunda troca preserva a primeira; "fábrica" desfaz.
        let table = remapped(&table, &[45], Some([0, 4, 0, 0]));
        assert_eq!(table[caps * 4 + 1], 0x29);
        assert_eq!(remapped(&table, &[caps], None)[caps * 4 + 1], 0x39);
    }

    #[test]
    fn painting_covers_the_rest_only_when_asked() {
        let current = [9; COLORS_LEN];
        let red = [255, 0, 0];
        let at = |table: &[u8], index: usize| [0, 1, 2].map(|i| table[index * 3 + i]);
        let table = painted(&current, &[46], red, Some([255; 3]));
        assert_eq!((at(&table, 46), at(&table, 45)), (red, [255; 3]));
        // Posições sem tecla não mudam.
        assert_eq!(at(&table, 18), [9; 3]);
        let table = painted(&current, &[46], red, None);
        assert_eq!((at(&table, 46), at(&table, 45)), (red, [9; 3]));
    }

    /// Muda e devolve F12 (atuação, função, cor): `cargo test real_keyboard -- --ignored`.
    #[test]
    #[ignore = "precisa do teclado ligado"]
    fn real_keyboard_round_trip() {
        const F12: usize = 13;
        let api = HidApi::new().unwrap();
        let before = read(&api).unwrap().expect("teclado ligado");
        let keys = before.keys.clone().expect("modelo com teclas conhecidas");
        let at = KEYS.iter().position(|key| key.index == F12).unwrap();
        let old = keys.triggers[at];
        let new = Trigger {
            mode: Mode::RapidSplit,
            travel: 260,
            press: 20,
            release: 30,
        };
        let results = [
            apply(&api, &Change::Trigger(vec![F12], new)),
            apply(&api, &Change::Trigger(vec![F12], old)),
            apply(&api, &Change::Map(vec![F12], Some([0, 0x68, 0, 0]))),
            apply(&api, &Change::Map(vec![F12], None)),
            apply(&api, &Change::Color(vec![F12], [255, 0, 0], Some([255; 3]))),
            apply(&api, &Change::Color(vec![F12], [255, 0, 0], Some([0; 3]))),
            connect(&api, &find(&api).unwrap().1).and_then(|(file, ..)| {
                write_table(&file, COLORS, keys.color_slot, &keys.colors, COLORS_PAGE)
            }),
            apply(&api, &Change::Light(before.light)),
        ];
        println!("{results:?}");
        assert!(results.iter().all(Result::is_ok));
        let after = read(&api).unwrap().unwrap();
        let after_keys = after.keys.unwrap();
        assert_eq!(after.light, before.light);
        assert_eq!(after_keys.triggers, keys.triggers);
        assert_eq!(after_keys.colors, keys.colors);
        for key in &KEYS {
            assert_eq!(
                after_keys.entry(key)[1],
                keys.entry(key)[1],
                "{}",
                key.label
            );
        }
    }
}
