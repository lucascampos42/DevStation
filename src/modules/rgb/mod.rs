//! RGB do PC: placa-mãe, memória, GPU e o que mais o OpenRGB conhecer.
//!
//! Quem fala com o hardware é o OpenRGB, por um servidor local: escrever errado
//! no barramento da memória pode estragar o módulo, e ele já trata os cuidados
//! de cada fabricante. Aqui só vai o protocolo de rede dele (versões 3 a 5).

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, bail, ensure};
use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::proc;

mod ui;

const PORT: u16 = 6742;
/// A 5 mostra portas de tamanho ajustável que as anteriores dizem ter zero LEDs.
const PROTOCOL: u32 = 5;
const OLDEST: u32 = 3;
const MAX_PACKET: usize = 4 * 1024 * 1024;
/// O OpenRGB leva perto de 8 s para achar tudo; a lista cresce nesse meio tempo.
const SEARCH: Duration = Duration::from_secs(12);

const COUNT: u32 = 0;
const DATA: u32 = 1;
const VERSION: u32 = 40;
const CLIENT_NAME: u32 = 50;
const LIST_CHANGED: u32 = 100;
const RESIZE_ZONE: u32 = 1000;
const UPDATE_LEDS: u32 = 1050;
const UPDATE_MODE: u32 = 1101;

const HAS_SPEED: u32 = 1;
const HAS_BRIGHTNESS: u32 = 1 << 4;
const HAS_PER_LED: u32 = 1 << 5;
const HAS_OWN_COLORS: u32 = 1 << 6;
const HAS_RANDOM: u32 = 1 << 7;

/// Marca da zona que muda de tamanho mas só aceita uma cor.
const ONE_COLOR_ZONE: u32 = 1;

const PER_LED: u32 = 1;
const FROM_MODE: u32 = 2;
const RANDOM: u32 = 3;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Mode {
    name: String,
    value: i32,
    flags: u32,
    /// Do mais lento ao mais rápido; o maior número pode ser o mais lento.
    speed_range: [u32; 2],
    brightness_range: [u32; 2],
    colors_range: [u32; 2],
    speed: u32,
    brightness: u32,
    direction: u32,
    color_mode: u32,
    colors: Vec<[u8; 3]>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Zone {
    name: String,
    min: u32,
    max: u32,
    leds: u32,
    /// A porta tem vários LEDs, mas todos seguem uma cor só.
    single: bool,
    /// Uma por LED, ou uma para a porta inteira.
    colors: Vec<[u8; 3]>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Device {
    index: u32,
    kind: i32,
    name: String,
    /// Qual deles, quando há mais de um com o mesmo nome.
    nth: usize,
    location: String,
    mode: usize,
    modes: Vec<Mode>,
    zones: Vec<Zone>,
}

/// Efeito pedido para o PC inteiro; cada fabricante dá outro nome ao mesmo.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Scene {
    Solid,
    Breathing,
    Wave,
    Cycle,
    Off,
}

impl Scene {
    const ALL: [Self; 4] = [Self::Solid, Self::Breathing, Self::Wave, Self::Cycle];

    /// Nomes no OpenRGB, do mais fiel ao mais parecido.
    fn modes(self) -> &'static [&'static str] {
        match self {
            Self::Solid => &["Static", "Direct", "Custom"],
            Self::Breathing => &["Breathing", "Color Pulse", "Color pulse"],
            Self::Wave => &["Rainbow Wave", "Rainbow wave", "Rainbow", "Neon"],
            Self::Cycle => &[
                "Spectrum Cycle",
                "Color Cycle",
                "Neon",
                "Rainbow",
                "Color shift",
                "Color Shift",
            ],
            Self::Off => &["Off", "Static", "Direct", "Custom"],
        }
    }

    fn has_color(self) -> bool {
        matches!(self, Self::Solid | Self::Breathing)
    }
}

impl Mode {
    fn accepts(&self, color_mode: u32) -> bool {
        match color_mode {
            PER_LED => self.flags & HAS_PER_LED != 0,
            FROM_MODE => self.flags & HAS_OWN_COLORS != 0,
            RANDOM => self.flags & HAS_RANDOM != 0,
            _ => true,
        }
    }
}

impl Device {
    fn is(&self, name: &str, nth: usize) -> bool {
        self.name == name && self.nth == nth
    }

    /// Alguns controladores não contam a cor atual e respondem tudo preto.
    fn is_dark(&self) -> bool {
        self.modes[self.mode].color_mode == PER_LED
            && self
                .zones
                .iter()
                .all(|zone| zone.colors.iter().all(|color| *color == [0; 3]))
    }

    /// Cópia com o efeito pedido; `None` se o dispositivo não tem nada parecido.
    fn with_scene(&self, scene: Scene, color: [u8; 3], percent: u32) -> Option<Self> {
        let index = scene
            .modes()
            .iter()
            .find_map(|name| self.modes.iter().position(|mode| mode.name == *name))?;
        let mut device = self.clone();
        device.mode = index;
        for zone in &mut device.zones {
            // Numa porta de cor única, LED a mais não atrapalha: liga todos.
            if zone.single && zone.leds == 0 {
                zone.resize(zone.max);
            }
        }
        let mode = &mut device.modes[index];
        let mut color = if scene == Scene::Off { [0; 3] } else { color };
        if mode.flags & HAS_BRIGHTNESS != 0 {
            let [low, high] = mode.brightness_range;
            mode.brightness = low + high.saturating_sub(low) * percent.min(100) / 100;
        } else {
            // Sem brilho próprio, escurece a cor.
            color = color.map(|c| (u32::from(c) * percent.min(100) / 100) as u8);
        }
        if scene.has_color() || scene == Scene::Off {
            if let Some(kind) = [PER_LED, FROM_MODE].into_iter().find(|k| mode.accepts(*k)) {
                mode.color_mode = kind;
            }
            mode.colors.fill(color);
            for zone in &mut device.zones {
                zone.colors.fill(color);
            }
        }
        Some(device)
    }
}

/// Aparência guardada de um dispositivo, independente da ordem em que o
/// OpenRGB o encontrar da próxima vez.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    device: String,
    /// Qual deles, quando há mais de um com o mesmo nome.
    nth: usize,
    mode: String,
    speed: u32,
    brightness: u32,
    color_mode: u32,
    colors: Vec<[u8; 3]>,
    zones: Vec<Vec<[u8; 3]>>,
    /// LEDs de cada zona.
    sizes: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// Reaplicar ao abrir o app.
    pub restore: bool,
    pub looks: Vec<Look>,
    /// Nomes dados pelo usuário.
    pub names: Vec<Name>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Name {
    device: String,
    nth: usize,
    label: String,
}

impl Saved {
    fn look(&self, device: &Device) -> Option<&Look> {
        self.looks
            .iter()
            .find(|look| device.is(&look.device, look.nth))
    }

    fn remember(&mut self, looks: &[Look]) {
        for look in looks {
            self.looks
                .retain(|old| old.device != look.device || old.nth != look.nth);
            self.looks.push(look.clone());
        }
    }

    fn name(&self, device: &Device) -> Option<&str> {
        self.names
            .iter()
            .find(|name| device.is(&name.device, name.nth))
            .map(|name| name.label.as_str())
    }

    /// Vazio devolve o nome original.
    fn rename(&mut self, device: &Device, label: &str) {
        self.names.retain(|name| !device.is(&name.device, name.nth));
        let label = label.trim();
        if !label.is_empty() && label != device.name {
            self.names.push(Name {
                device: device.name.clone(),
                nth: device.nth,
                label: label.to_string(),
            });
        }
    }
}

impl Look {
    fn of(device: &Device) -> Self {
        let mode = &device.modes[device.mode];
        Self {
            device: device.name.clone(),
            nth: device.nth,
            mode: mode.name.clone(),
            speed: mode.speed,
            brightness: mode.brightness,
            color_mode: mode.color_mode,
            colors: mode.colors.clone(),
            zones: device.zones.iter().map(|z| z.colors.clone()).collect(),
            sizes: device.zones.iter().map(|z| z.leds).collect(),
        }
    }

    /// Passa a aparência para `device`, respeitando o que ele aceita.
    fn onto(&self, device: &Device) -> Option<Device> {
        let index = device
            .modes
            .iter()
            .position(|mode| mode.name == self.mode)?;
        let mut device = device.clone();
        device.mode = index;
        let mode = &mut device.modes[index];
        mode.speed = within(self.speed, mode.speed_range);
        mode.brightness = within(self.brightness, mode.brightness_range);
        if mode.accepts(self.color_mode) {
            mode.color_mode = self.color_mode;
        }
        if mode.colors.len() == self.colors.len() {
            mode.colors.clone_from(&self.colors);
        }
        for (at, (zone, colors)) in device.zones.iter_mut().zip(&self.zones).enumerate() {
            zone.colors.clone_from(colors);
            zone.resize(self.sizes.get(at).copied().unwrap_or(zone.leds));
        }
        Some(device)
    }
}

impl Zone {
    /// Muda a quantidade de LEDs dentro do que a porta permite, repetindo a última cor.
    fn resize(&mut self, leds: u32) {
        self.leds = leds.clamp(self.min, self.max.max(self.min));
        let last = self.colors.last().copied().unwrap_or_default();
        self.colors.resize(self.color_count(), last);
    }

    fn color_count(&self) -> usize {
        if self.single {
            self.leds.min(1) as usize
        } else {
            self.leds as usize
        }
    }

    fn is_resizable(&self) -> bool {
        self.max > self.min
    }
}

/// Numera os dispositivos de mesmo nome na ordem em que aparecem.
fn number(devices: &mut [Device]) {
    for at in 1..devices.len() {
        let (before, rest) = devices.split_at_mut(at);
        rest[0].nth = before.iter().filter(|d| d.name == rest[0].name).count();
    }
}

/// Lista achada da última vez, para a tela abrir sem esperar a busca.
fn load(path: &Path) -> Vec<Device> {
    let devices: Vec<Device> = std::fs::read(path)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    // Arquivo editado à mão não pode derrubar a tela.
    if devices
        .iter()
        .all(|device| device.mode < device.modes.len())
    {
        devices
    } else {
        Vec::new()
    }
}

fn store(path: &Path, devices: &[Device]) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(devices)?)?;
    Ok(std::fs::rename(&tmp, path)?)
}

fn within(value: u32, [a, b]: [u32; 2]) -> u32 {
    value.clamp(a.min(b), a.max(b))
}

/// Leitura sequencial de um pacote; acabar antes da hora é erro, nunca pânico.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> anyhow::Result<[u8; N]> {
        let (head, rest) = self
            .0
            .split_first_chunk::<N>()
            .context("resposta incompleta do OpenRGB")?;
        self.0 = rest;
        Ok(*head)
    }

    fn skip(&mut self, len: usize) -> anyhow::Result<&[u8]> {
        let (head, rest) = self
            .0
            .split_at_checked(len)
            .context("resposta incompleta do OpenRGB")?;
        self.0 = rest;
        Ok(head)
    }

    fn u16(&mut self) -> anyhow::Result<u16> {
        Ok(u16::from_le_bytes(self.take()?))
    }

    fn u32(&mut self) -> anyhow::Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }

    fn i32(&mut self) -> anyhow::Result<i32> {
        Ok(i32::from_le_bytes(self.take()?))
    }

    fn pair(&mut self) -> anyhow::Result<[u32; 2]> {
        Ok([self.u32()?, self.u32()?])
    }

    fn text(&mut self) -> anyhow::Result<String> {
        let len = self.u16()?.into();
        let text = String::from_utf8_lossy(self.skip(len)?).into_owned();
        Ok(text.trim_end_matches('\0').to_string())
    }

    fn colors(&mut self) -> anyhow::Result<Vec<[u8; 3]>> {
        (0..self.u16()?)
            .map(|_| self.take::<4>().map(|[r, g, b, _]| [r, g, b]))
            .collect()
    }

    fn mode(&mut self) -> anyhow::Result<Mode> {
        let mut mode = Mode {
            name: self.text()?,
            value: self.i32()?,
            flags: self.u32()?,
            speed_range: self.pair()?,
            brightness_range: self.pair()?,
            colors_range: self.pair()?,
            speed: self.u32()?,
            brightness: self.u32()?,
            direction: self.u32()?,
            color_mode: self.u32()?,
            colors: self.colors()?,
        };
        // Alguns modos vêm com valor fora da própria faixa, e o servidor
        // ignora calado a gravação se ele voltar assim.
        mode.speed = within(mode.speed, mode.speed_range);
        mode.brightness = within(mode.brightness, mode.brightness_range);
        Ok(mode)
    }

    fn device(&mut self, index: u32, version: u32) -> anyhow::Result<Device> {
        self.u32()?; // tamanho, já conhecido pelo cabeçalho
        let kind = self.i32()?;
        let name = self.text()?;
        for _ in 0..4 {
            self.text()?; // fabricante, descrição, versão e série
        }
        let location = self.text()?;
        let count = self.u16()?;
        let mode = usize::try_from(self.i32()?).unwrap_or(0);
        let modes = (0..count)
            .map(|_| self.mode())
            .collect::<anyhow::Result<Vec<_>>>()?;
        let mut zones: Vec<Zone> = Vec::new();
        for _ in 0..self.u16()? {
            let name = self.text()?;
            self.i32()?; // formato da zona
            let [min, max] = self.pair()?;
            let leds = self.u32()?;
            let matrix = self.u16()?.into();
            self.skip(matrix)?;
            if version >= 4 {
                for _ in 0..self.u16()? {
                    self.text()?;
                    self.skip(12)?; // tipo, início e quantidade do segmento
                }
            }
            let flags = if version >= 5 { self.u32()? } else { 0 };
            zones.push(Zone {
                name,
                min,
                max,
                leds,
                single: flags & ONE_COLOR_ZONE != 0,
                // O tamanho vem de fora: reserva só depois de conferir com as cores.
                colors: Vec::new(),
            });
        }
        for _ in 0..self.u16()? {
            self.text()?;
            self.u32()?;
        }
        let colors = self.colors()?;
        let mut left = colors.as_slice();
        for zone in &mut zones {
            let (mine, rest) = left
                .split_at_checked(zone.color_count())
                .with_context(|| format!("{name} informou LEDs a menos"))?;
            zone.colors = mine.to_vec();
            left = rest;
        }
        ensure!(mode < modes.len(), "{name} não informou os modos");
        Ok(Device {
            index,
            kind,
            name,
            nth: 0, // só a lista inteira sabe
            location,
            mode,
            modes,
            zones,
        })
    }
}

fn put_colors(out: &mut Vec<u8>, colors: &[[u8; 3]]) -> anyhow::Result<()> {
    out.extend(u16::try_from(colors.len())?.to_le_bytes());
    for [r, g, b] in colors {
        out.extend([*r, *g, *b, 0]);
    }
    Ok(())
}

fn put_mode(out: &mut Vec<u8>, mode: &Mode) -> anyhow::Result<()> {
    out.extend(u16::try_from(mode.name.len() + 1)?.to_le_bytes());
    out.extend(mode.name.as_bytes());
    out.push(0);
    out.extend(mode.value.to_le_bytes());
    for value in [
        mode.flags,
        mode.speed_range[0],
        mode.speed_range[1],
        mode.brightness_range[0],
        mode.brightness_range[1],
        mode.colors_range[0],
        mode.colors_range[1],
        mode.speed,
        mode.brightness,
        mode.direction,
        mode.color_mode,
    ] {
        out.extend(value.to_le_bytes());
    }
    put_colors(out, &mode.colors)
}

/// Prefixa o corpo com o próprio tamanho, contando os 4 bytes do prefixo.
fn sized(body: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut out = u32::try_from(body.len() + 4)?.to_le_bytes().to_vec();
    out.extend(body);
    Ok(out)
}

struct Link {
    stream: TcpStream,
    /// Versão do protocolo que os dois lados entendem.
    version: u32,
    /// O servidor avisou que a lista de dispositivos mudou.
    changed: bool,
}

impl Link {
    fn open() -> anyhow::Result<Self> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
        let stream = TcpStream::connect_timeout(&address, Duration::from_secs(1))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut link = Self {
            stream,
            version: PROTOCOL,
            changed: false,
        };
        link.send(0, VERSION, &PROTOCOL.to_le_bytes())?;
        let server = Reader(&link.wait(VERSION)?).u32()?;
        ensure!(
            server >= OLDEST,
            "esta versão do OpenRGB é antiga; atualize para a 0.9 ou mais nova"
        );
        link.version = server.min(PROTOCOL);
        link.send(0, CLIENT_NAME, b"DevStation\0")?;
        Ok(link)
    }

    fn send(&mut self, device: u32, packet: u32, body: &[u8]) -> anyhow::Result<()> {
        let mut out = b"ORGB".to_vec();
        out.extend(device.to_le_bytes());
        out.extend(packet.to_le_bytes());
        out.extend(u32::try_from(body.len())?.to_le_bytes());
        out.extend(body);
        Ok(self.stream.write_all(&out)?)
    }

    fn receive(&mut self) -> anyhow::Result<(u32, Vec<u8>)> {
        self.stream
            .set_read_timeout(Some(Duration::from_secs(10)))?;
        let mut header = [0; 16];
        self.stream.read_exact(&mut header)?;
        let mut reader = Reader(&header);
        ensure!(
            reader.take::<4>()? == *b"ORGB",
            "a porta {PORT} está em uso por outro programa"
        );
        reader.u32()?;
        let packet = reader.u32()?;
        let len = reader.u32()? as usize;
        ensure!(len <= MAX_PACKET, "resposta grande demais do OpenRGB");
        let mut body = vec![0; len];
        self.stream.read_exact(&mut body)?;
        if packet == LIST_CHANGED {
            self.changed = true;
        }
        Ok((packet, body))
    }

    /// Resposta a `packet`, atendendo os avisos que chegarem antes.
    fn wait(&mut self, packet: u32) -> anyhow::Result<Vec<u8>> {
        loop {
            let (kind, body) = self.receive()?;
            if kind == packet {
                return Ok(body);
            }
        }
    }

    /// Atende avisos por até `time`, sem bloquear no meio de um pacote.
    fn idle(&mut self, time: Duration) -> anyhow::Result<()> {
        self.stream.set_read_timeout(Some(time))?;
        match self.stream.peek(&mut [0]) {
            Ok(0) => bail!("o OpenRGB foi fechado"),
            Ok(_) => self.receive().map(|_| ()),
            Err(err) if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Ok(()),
            Err(err) => Err(err.into()),
        }
    }

    fn devices(&mut self) -> anyhow::Result<Vec<Device>> {
        self.changed = false;
        self.send(0, COUNT, &[])?;
        let count = Reader(&self.wait(COUNT)?).u32()?;
        let mut devices = (0..count)
            .map(|index| {
                self.send(index, DATA, &self.version.to_le_bytes())?;
                Reader(&self.wait(DATA)?).device(index, self.version)
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        number(&mut devices);
        Ok(devices)
    }

    fn apply(&mut self, device: &Device, current: &Device) -> anyhow::Result<()> {
        for (number, (zone, now)) in device.zones.iter().zip(&current.zones).enumerate() {
            if zone.leds != now.leds && zone.is_resizable() {
                let mut body = u32::try_from(number)?.to_le_bytes().to_vec();
                body.extend(zone.leds.to_le_bytes());
                self.send(device.index, RESIZE_ZONE, &body)?;
            }
        }

        let mode = &device.modes[device.mode];
        let mut body = u32::try_from(device.mode)?.to_le_bytes().to_vec();
        put_mode(&mut body, mode)?;
        self.send(device.index, UPDATE_MODE, &sized(&body)?)?;

        if mode.color_mode == PER_LED {
            let colors: Vec<[u8; 3]> = device
                .zones
                .iter()
                .flat_map(|zone| zone.colors.iter().copied())
                .collect();
            let mut body = Vec::new();
            put_colors(&mut body, &colors)?;
            self.send(device.index, UPDATE_LEDS, &sized(&body)?)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct State {
    devices: Vec<Device>,
    message: Option<String>,
    /// Há um pedido sendo aplicado ou esperando a conexão.
    busy: bool,
    phase: Phase,
    /// Servidor que este app abriu; um que já estava rodando não é nosso para fechar.
    server: Option<Child>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Phase {
    #[default]
    Offline,
    Searching,
    Ready,
}

pub(crate) struct Rgb {
    state: Arc<Mutex<State>>,
    orders: Option<Sender<Vec<Look>>>,
    /// Última lista recebida, como veio.
    raw: Vec<Device>,
    /// A mesma lista, com o último visual aplicado onde a peça não informa a cor.
    seen: Vec<Device>,
    /// Cópias editadas na tela, na ordem de `seen`.
    drafts: Vec<Device>,
    selected: usize,
    /// Nome em edição do dispositivo escolhido.
    renaming: Option<String>,
    /// Cor do pincel, usada no PC inteiro e nos LEDs.
    color: [u8; 3],
    scene: usize,
    percent: u32,
    note: String,
    pub(crate) saved: Saved,
    /// Ainda falta reaplicar o que estava guardado.
    restoring: bool,
    /// A lista na tela veio de antes desta conexão.
    from_before: bool,
    /// Onde fica a lista achada; os testes não têm.
    cache: Option<PathBuf>,
    ctx: egui::Context,
}

impl Drop for Rgb {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Rgb {
    pub(crate) fn new(ctx: egui::Context, saved: Saved) -> Self {
        let cache = directories::BaseDirs::new()
            .filter(|_| !cfg!(test))
            .map(|base| base.data_dir().join("devstation").join("rgb.json"));
        let state = State {
            devices: cache.as_deref().map(load).unwrap_or_default(),
            ..State::default()
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            orders: None,
            raw: Vec::new(),
            seen: Vec::new(),
            drafts: Vec::new(),
            selected: 0,
            renaming: None,
            color: [255, 0, 0],
            scene: 0,
            percent: 100,
            note: String::new(),
            restoring: saved.restore && !saved.looks.is_empty(),
            saved,
            from_before: false,
            cache,
            ctx,
        }
    }

    fn stop(&mut self) {
        self.orders = None;
        if let Some(mut server) = self.state.lock().ok().and_then(|mut s| s.server.take()) {
            let _ = server.kill();
            let _ = server.wait();
        }
    }

    /// Esquece a lista salva e procura tudo de novo.
    pub(crate) fn refresh(&mut self) {
        self.start(Vec::new());
    }

    /// Conecta por trás; `known` continua na tela até a lista nova ficar pronta.
    fn start(&mut self, known: Vec<Device>) {
        self.stop();
        self.from_before = !known.is_empty();
        self.state = Arc::new(Mutex::new(State {
            devices: known.clone(),
            phase: Phase::Searching,
            ..State::default()
        }));
        let (orders, inbox) = channel();
        self.orders = Some(orders);
        let state = self.state.clone();
        let cache = self.cache.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            if let Err(err) = serve(&inbox, &state, &known, cache.as_deref(), &ctx)
                && let Ok(mut state) = state.lock()
            {
                state.busy = false;
                state.phase = Phase::Offline;
                state.message = Some(format!("{err:#}"));
            }
            ctx.request_repaint();
        });
    }

    fn reconnect(&mut self) {
        let known = self.state.lock().map(|s| s.devices.clone());
        self.start(known.unwrap_or_default());
    }

    /// Reaplica o visual guardado, uma vez por abertura do app.
    pub(crate) fn restore(&mut self) {
        if std::mem::take(&mut self.restoring) {
            self.send(&self.saved.looks.clone());
        }
    }

    /// O pedido espera a conexão terminar; se ela caiu, abre outra.
    fn send(&mut self, looks: &[Look]) {
        self.saved.remember(looks);
        let deliver = |rgb: &Self| {
            rgb.orders
                .as_ref()
                .is_some_and(|orders| orders.send(looks.to_vec()).is_ok())
        };
        if !deliver(self) {
            self.reconnect();
            deliver(self);
        }
        if let Ok(mut state) = self.state.lock()
            && state.phase != Phase::Offline
        {
            state.busy = true;
            state.message = None;
        }
    }
}

/// Usa um OpenRGB já aberto com servidor ou abre um, só para esta máquina.
/// Devolve também até quando ainda podem aparecer dispositivos.
fn connect(state: &Mutex<State>) -> anyhow::Result<(Link, Option<Instant>)> {
    if let Ok(link) = Link::open() {
        return Ok((link, None));
    }
    ensure!(
        proc::on_path("openrgb"),
        "Este módulo usa o OpenRGB, que não está instalado. No Arch: sudo pacman -S openrgb"
    );
    let server = Command::new("openrgb")
        .args(["--server", "--server-host", "127.0.0.1", "--noautoconnect"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("falha ao abrir o OpenRGB")?;
    if let Ok(mut state) = state.lock() {
        state.server = Some(server);
    }
    let found = Instant::now() + SEARCH;
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        std::thread::sleep(Duration::from_millis(250));
        match Link::open() {
            Ok(link) => return Ok((link, Some(found))),
            Err(err) if Instant::now() > end => return Err(err.context("o OpenRGB não respondeu")),
            Err(_) => {}
        }
    }
}

/// O servidor não responde às gravações: compara o pedido com o que ficou.
fn outcome(wanted: &[Device], now: &[Device], missing: &[String]) -> String {
    let refused: Vec<&str> = wanted
        .iter()
        .filter(|device| {
            let mode = &device.modes[device.mode];
            !now.iter().any(|now| {
                let current = &now.modes[now.mode];
                now.index == device.index
                    && now.mode == device.mode
                    && (current.brightness, current.speed) == (mode.brightness, mode.speed)
                    && now
                        .zones
                        .iter()
                        .map(|zone| zone.leds)
                        .eq(device.zones.iter().map(|zone| zone.leds))
            })
        })
        .map(|device| device.name.as_str())
        .collect();
    match (refused.as_slice(), missing) {
        ([], []) => "Aplicado.".to_string(),
        ([], missing) => format!("Não encontrado agora: {}", missing.join(", ")),
        (refused, _) => format!("Não aceitou o ajuste: {}", refused.join(", ")),
    }
}

/// Aplica cada aparência ao dispositivo de mesmo nome na lista atual, que pode
/// ter mudado desde que a tela a recebeu.
fn fulfil(link: &mut Link, looks: &[Look]) -> anyhow::Result<String> {
    let now = link.devices()?;
    let mut applied = Vec::new();
    let mut missing = Vec::new();
    for look in looks {
        let target = now
            .iter()
            .find(|device| device.is(&look.device, look.nth))
            .and_then(|device| Some((look.onto(device)?, device)));
        let Some((mut device, current)) = target else {
            missing.push(look.device.clone());
            continue;
        };
        if device.modes[device.mode].name == "Direct" {
            // O driver MSI do OpenRGB 1.1 lê além da lista de LEDs se a porta de
            // cor única tiver mais de um neste modo.
            for zone in device.zones.iter_mut().filter(|zone| zone.single) {
                zone.resize(zone.leds.min(1));
            }
        }
        link.apply(&device, current)?;
        applied.push(device);
    }
    // O servidor aplica em segundo plano; relê depois que ele assentar.
    std::thread::sleep(Duration::from_millis(400));
    let now = link.devices()?;
    link.changed = true;
    Ok(outcome(&applied, &now, &missing))
}

fn serve(
    inbox: &Receiver<Vec<Look>>,
    state: &Mutex<State>,
    known: &[Device],
    cache: Option<&Path>,
    ctx: &egui::Context,
) -> anyhow::Result<()> {
    let (mut link, mut until) = connect(state)?;
    link.changed = true;
    let mut devices = Vec::new();
    loop {
        let mut message = None;
        if until.is_none() {
            match inbox.try_recv() {
                Ok(looks) => message = Some(fulfil(&mut link, &looks)?),
                Err(TryRecvError::Disconnected) => return Ok(()),
                Err(TryRecvError::Empty) => {}
            }
        }
        let mut publish = std::mem::take(&mut link.changed);
        if publish {
            devices = link.devices()?;
        }
        // A busca acaba quando reaparece tudo o que já se conhecia, ou no prazo.
        if let Some(end) = until {
            let complete = !known.is_empty()
                && known
                    .iter()
                    .all(|old| devices.iter().any(|now| now.is(&old.name, old.nth)));
            if complete || Instant::now() > end {
                until = None;
                publish = true;
            } else if !known.is_empty() {
                publish = false;
            }
        }
        if publish {
            if until.is_none()
                && !devices.is_empty()
                && let Some(path) = cache
            {
                // Sem o arquivo, a próxima abertura só demora mais.
                let _ = store(path, &devices);
            }
            if let Ok(mut state) = state.lock() {
                state.devices.clone_from(&devices);
                if until.is_none() {
                    state.phase = Phase::Ready;
                }
                if message.is_some() {
                    state.busy = false;
                    state.message = message;
                }
            }
            ctx.request_repaint();
        }
        link.idle(Duration::from_millis(150))?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(out: &mut Vec<u8>, value: &str) {
        out.extend(u16::try_from(value.len() + 1).unwrap().to_le_bytes());
        out.extend(value.as_bytes());
        out.push(0);
    }

    pub(super) fn mode(name: &str, flags: u32, color_mode: u32) -> Mode {
        Mode {
            name: name.into(),
            value: 1,
            flags,
            speed_range: [4, 0],
            brightness_range: [0, 255],
            colors_range: [0, 0],
            speed: 2,
            brightness: 108,
            direction: 0,
            color_mode,
            colors: if color_mode == FROM_MODE {
                vec![[1, 2, 3]]
            } else {
                Vec::new()
            },
        }
    }

    fn packet() -> Vec<u8> {
        packet_v(PROTOCOL)
    }

    /// Pacote no formato que o servidor manda em cada versão do protocolo: duas
    /// zonas comuns e uma porta de 12 LEDs que só aceita uma cor.
    fn packet_v(version: u32) -> Vec<u8> {
        let mut b = 2_i32.to_le_bytes().to_vec();
        for value in ["GPU de teste", "Marca", "Descrição", "1.0", "", "I2C: 0x22"] {
            text(&mut b, value);
        }
        b.extend(2_u16.to_le_bytes());
        b.extend(1_i32.to_le_bytes());
        put_mode(&mut b, &mode("Off", 0, 0)).unwrap();
        put_mode(&mut b, &mode("Static", HAS_BRIGHTNESS, PER_LED)).unwrap();
        b.extend(3_u16.to_le_bytes());
        for (name, leds, flags) in [("A", 2_u32, 2_u32), ("B", 1, 2), ("JRAINBOW1", 12, 1)] {
            let leds = if version < 5 { leds.min(2) } else { leds };
            text(&mut b, name);
            b.extend(1_i32.to_le_bytes());
            for value in [0, 120, leds] {
                b.extend(value.to_le_bytes());
            }
            b.extend(0_u16.to_le_bytes());
            if version >= 4 {
                b.extend(1_u16.to_le_bytes());
                text(&mut b, "segmento");
                b.extend([0; 12]);
            }
            if version >= 5 {
                b.extend(flags.to_le_bytes());
            }
        }
        b.extend(3_u16.to_le_bytes());
        for led in 0..3_u32 {
            text(&mut b, "LED");
            b.extend(led.to_le_bytes());
        }
        let mut colors = vec![[9, 8, 7], [0, 0, 0], [255, 0, 1], [4, 4, 4]];
        if version < 5 {
            colors.push([4, 4, 4]);
        }
        put_colors(&mut b, &colors).unwrap();
        if version >= 5 {
            // Nomes de LED e marcas do dispositivo, que não usamos.
            b.extend(0_u16.to_le_bytes());
            b.extend(0_u32.to_le_bytes());
        }
        sized(&b).unwrap()
    }

    #[test]
    fn device_packet_is_read_whole() {
        let packet = packet();
        let mut reader = Reader(&packet);
        let device = reader.device(4, PROTOCOL).unwrap();
        assert_eq!(reader.0.len(), 6);
        assert_eq!((device.name.as_str(), device.mode), ("GPU de teste", 1));
        assert_eq!(device.location, "I2C: 0x22");
        assert_eq!(device.modes[1], mode("Static", HAS_BRIGHTNESS, PER_LED));
        // A segunda zona começa no terceiro LED.
        assert_eq!(device.zones[0].colors, [[9, 8, 7], [0, 0, 0]]);
        assert_eq!(device.zones[1].colors, [[255, 0, 1]]);
        // Cortado em qualquer ponto, vira erro.
        for len in 0..packet.len() - 6 {
            let cut = Reader(&packet[..len]).device(4, PROTOCOL);
            assert!(cut.is_err(), "{len}");
        }
        // A porta de cor única tem 12 LEDs e uma cor.
        let port = &device.zones[2];
        assert_eq!((port.leds, port.single, port.colors.len()), (12, true, 1));
        for version in [3, 4] {
            let packet = packet_v(version);
            let mut reader = Reader(&packet);
            let device = reader.device(4, version).unwrap();
            assert!(reader.0.is_empty());
            assert_eq!(device.zones[1].colors, [[255, 0, 1]]);
        }
    }

    #[test]
    fn scenes_use_what_the_device_has() {
        let device = Reader(&packet()).device(0, PROTOCOL).unwrap();
        let red = device.with_scene(Scene::Solid, [255, 0, 0], 50).unwrap();
        // Tem brilho próprio: a cor fica inteira.
        assert_eq!((red.mode, red.modes[1].brightness), (1, 127));
        assert_eq!(red.zones[0].colors, [[255, 0, 0]; 2]);
        // Porta ainda sem tamanho: acende inteira.
        let mut empty = device.clone();
        empty.zones[2].resize(0);
        assert!(empty.zones[2].colors.is_empty());
        let lit = empty.with_scene(Scene::Solid, [255, 0, 0], 100).unwrap();
        let port = &lit.zones[2];
        assert_eq!(
            (port.leds, port.colors.as_slice()),
            (120, &[[255, 0, 0]][..])
        );
        let off = device.with_scene(Scene::Off, [255, 0, 0], 100).unwrap();
        assert_eq!(off.mode, 0);
        assert!(device.with_scene(Scene::Wave, [1; 3], 100).is_none());
        let wanted = [red];
        let now = [device];
        assert_eq!(outcome(&wanted, &wanted, &[]), "Aplicado.");
        assert!(outcome(&wanted, &now, &[]).contains("GPU de teste"));

        // Como a Corsair: sem "Static" nem brilho, e com outro nome para respirar.
        let [mut corsair] = now;
        corsair.modes = vec![
            mode("Direct", HAS_PER_LED, PER_LED),
            mode("Color Pulse", HAS_OWN_COLORS | HAS_BRIGHTNESS, FROM_MODE),
        ];
        let dim = corsair.with_scene(Scene::Solid, [200, 0, 0], 50).unwrap();
        assert_eq!(dim.zones[1].colors, [[100, 0, 0]]);
        let pulse = corsair
            .with_scene(Scene::Breathing, [200, 0, 0], 50)
            .unwrap();
        assert_eq!((pulse.mode, pulse.modes[1].colors[0]), (1, [200, 0, 0]));
    }

    #[test]
    fn saved_data_finds_its_device_again() {
        let first = Reader(&packet()).device(0, PROTOCOL).unwrap();
        let mut other = first.clone();
        other.name = "Outro".into();
        let mut all = [first.clone(), first.clone()];
        number(&mut all);
        let blue = all[1].with_scene(Scene::Solid, [0, 0, 255], 100).unwrap();
        let mut saved = Saved::default();
        saved.remember(&[Look::of(&blue)]);
        saved.remember(&[Look::of(&blue)]);
        assert_eq!(saved.looks.len(), 1);
        saved.rename(&all[1], "  Pente da direita ");

        // Um dispositivo novo entrou na frente e deslocou os índices.
        let mut all = [other.clone(), first.clone(), first];
        number(&mut all);
        let found: Vec<bool> = all.iter().map(|d| saved.look(d).is_some()).collect();
        assert_eq!(found, [false, false, true]);
        assert_eq!(saved.name(&all[2]), Some("Pente da direita"));
        assert_eq!(saved.name(&all[1]), None);
        saved.rename(&all[2], " ");
        assert!(saved.names.is_empty());

        // Configuração editada à mão não passa dos limites do dispositivo.
        saved.looks[0].zones[0] = vec![[1; 3]; 900];
        saved.looks[0].sizes[0] = 900;
        saved.looks[0].speed = 99;
        let huge = saved.looks[0].onto(&other).unwrap();
        assert_eq!(huge.zones[0].colors.len(), 120);
        assert_eq!(huge.modes[1].speed, 4);
    }

    #[test]
    fn found_devices_are_kept_for_next_time() {
        let dir = std::env::temp_dir().join(format!("devstation-rgb-{}", std::process::id()));
        let path = dir.join("rgb.json");
        assert!(load(&path).is_empty());
        let mut devices = vec![Reader(&packet()).device(3, PROTOCOL).unwrap()];
        store(&path, &devices).unwrap();
        assert_eq!(load(&path), devices);
        // Modo que não existe: descarta em vez de quebrar a tela.
        devices[0].mode = 9;
        store(&path, &devices).unwrap();
        assert!(load(&path).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// O caso real da RX 5700 XT: velocidade 1 numa faixa de 0 a 0.
    #[test]
    fn out_of_range_values_are_clamped() {
        let mut strange = mode("Static", 0, PER_LED);
        strange.speed_range = [0, 0];
        strange.speed = 1;
        let mut raw = Vec::new();
        put_mode(&mut raw, &strange).unwrap();
        assert_eq!(Reader(&raw).mode().unwrap().speed, 0);
    }

    /// Muda a cor da GPU e devolve: `cargo test real_gpu -- --ignored --nocapture`.
    #[test]
    #[ignore = "precisa do OpenRGB e de uma GPU com RGB"]
    fn real_gpu_round_trip() {
        let mut rgb = Rgb::new(egui::Context::default(), Saved::default());
        rgb.refresh();
        let state = rgb.state.clone();
        let devices = || state.lock().unwrap().devices.clone();
        let gpu = || devices().into_iter().find(|device| device.kind == 2);
        let wait = |test: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(20);
            while !test() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            let message = state.lock().unwrap().message.clone();
            assert!(test(), "{message:?}");
        };
        wait(&|| gpu().is_some());
        let before = gpu().unwrap();
        println!("{} em {:?}", before.name, before.zones);
        // Uma cor diferente da atual, senão o teste passaria sem mudar nada.
        let other = before.zones[0].colors[0].map(|c| 255 - c);
        let changed = before.with_scene(Scene::Solid, other, 100).unwrap();
        assert_ne!(changed, before);
        rgb.send(&[Look::of(&changed)]);
        wait(&|| gpu() == Some(changed.clone()));
        rgb.send(&[Look::of(&before)]);
        wait(&|| gpu() == Some(before.clone()));
    }

    /// Liga as portas ARGB da placa-mãe na cor que ela já usa, e deixa ligadas:
    /// `cargo test real_ports -- --ignored --nocapture`.
    #[test]
    #[ignore = "precisa do OpenRGB e de uma placa-mãe com portas ARGB"]
    fn real_ports_light_up() {
        let mut rgb = Rgb::new(egui::Context::default(), Saved::default());
        rgb.refresh();
        let state = rgb.state.clone();
        let board = || {
            let state = state.lock().unwrap();
            state.devices.iter().find(|d| d.kind == 0).cloned()
        };
        let wait = |test: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(20);
            while !test() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(100));
            }
            assert!(test(), "{:?}", state.lock().unwrap().message);
        };
        wait(&|| board().is_some());
        let before = board().unwrap();
        let color = before.zones[0].colors[0];
        let lit = before.with_scene(Scene::Solid, color, 100).unwrap();
        rgb.send(&[Look::of(&lit)]);
        wait(&|| state.lock().unwrap().message.is_some());
        println!("{:?}", state.lock().unwrap().message);
        for zone in board().unwrap().zones {
            println!("{} {} LEDs {:?}", zone.name, zone.leds, zone.colors);
        }
        assert_eq!(board().unwrap(), lit);
    }
}
