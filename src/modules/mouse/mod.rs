//! Mouse: iluminação, taxa de atualização e função dos botões, pela interface de configuração USB.
//!
//! Controlador Holtek `04d9:a09f` com firmware 3.x. O protocolo vem da
//! documentação do sm809-control e do holtek-a09f-config (MIT). A interface não
//! tem ponto de entrada e por isso o Linux não cria um hidraw para ela: o acesso
//! é por USB direto. Nada aqui mexe na tabela de DPI.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, ensure};
use eframe::egui;
use nusb::MaybeFuture;
use nusb::transfer::{ControlIn, ControlOut, ControlType, Interrupt, Out, Recipient};

mod ui;

const VENDOR: u16 = 0x04D9;
const PRODUCT: u16 = 0xA09F;
/// A 0 e a 1 carregam o movimento e os botões: não se toca nelas.
const CONFIG: u8 = 2;
/// Relatório de função número 0.
const FEATURE: u16 = 0x0300;
const SET_REPORT: u8 = 0x09;
const GET_REPORT: u8 = 0x01;
const TIMEOUT: Duration = Duration::from_secs(1);

// Só estes grupos: ler 09, 10, 11 ou 12 trava a interface até reconectar o mouse.
const FIRMWARE: u8 = 0x00;
const RATE: u8 = 0x01;
const COLOR: u8 = 0x0C;
const EFFECT: u8 = 0x0D;
/// Só escrita: o mouse confirma que recebeu, mas não devolve o conteúdo.
const BUTTONS: u8 = 0x12;
/// O programa do fabricante grava aqui o mapa principal; a 2 é outra camada.
const BUTTONS_PAGE: u8 = 1;
/// Também só escrita: 128 bytes por macro.
const MACRO: u8 = 0x13;
/// Por onde vão os blocos de 32 bytes.
const BLOCKS: u8 = 0x03;
const READ: u8 = 0x80;

const OFFSETS: [u8; 8] = [0x25, 0xF6, 0xE4, 0x76, 0x47, 0x54, 0xE6, 0x76];
/// Seis caracteres hexadecimais, próprios de cada modelo.
type Key = [u8; 6];
type Packet = [u8; 8];

/// Comando, seis valores e a soma de conferência.
fn packet(command: u8, values: &[u8]) -> Packet {
    let mut packet = [0; 8];
    packet[0] = command;
    packet[1..=values.len()].copy_from_slice(values);
    let sum = packet.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    packet[7] = 0xFF - sum;
    packet
}

/// O mouse só fala embaralhado: troca de posições, chave, rotação e soma.
fn scramble(p: Packet, k: Key) -> Packet {
    let mixed = u64::from_be_bytes([
        p[5],
        p[4] ^ k[0],
        p[7] ^ k[1],
        p[6] ^ k[2],
        p[1] ^ k[3],
        p[0] ^ k[4],
        p[3] ^ k[5],
        p[2],
    ]);
    let mut wire = mixed.rotate_left(3).to_be_bytes();
    for (byte, offset) in wire.iter_mut().zip(OFFSETS) {
        *byte = byte.wrapping_add(offset);
    }
    wire
}

/// Desfaz a soma e a rotação, que não dependem da chave.
fn unwind(mut wire: Packet) -> Packet {
    for (byte, offset) in wire.iter_mut().zip(OFFSETS) {
        *byte = byte.wrapping_sub(offset);
    }
    u64::from_be_bytes(wire).rotate_right(3).to_be_bytes()
}

fn unscramble(wire: Packet, k: Key) -> Packet {
    let v = unwind(wire);
    [
        v[5] ^ k[4],
        v[4] ^ k[3],
        v[7],
        v[6] ^ k[5],
        v[1] ^ k[0],
        v[0],
        v[3] ^ k[2],
        v[2] ^ k[1],
    ]
}

/// Chaves possíveis para o que o mouse tem parado na saída. Nas respostas usadas
/// aqui só o comando e o primeiro valor podem não ser zero, e eles escondem dois
/// dos seis caracteres; os outros quatro aparecem direto.
///
/// Testar as 256 com um pedido de leitura é seguro: errar esses dois caracteres
/// mantém o bit de leitura e nunca fecha a soma, então o mouse ignora o pacote.
fn candidates(idle: Packet) -> Vec<Key> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let v = unwind(idle);
    if ![v[1], v[2], v[3], v[6]].iter().all(|c| HEX.contains(c)) {
        return Vec::new();
    }
    let mut keys: Vec<Key> = HEX
        .iter()
        .flat_map(|a| HEX.iter().map(move |b| [v[1], v[2], v[3], *a, *b, v[6]]))
        .collect();
    // Mouse recém-ligado: tudo zero, a chave inteira à vista. Depois, as já publicadas.
    keys.sort_by_key(|k| {
        (
            k[3..5] != v[4..6],
            !matches!(k, b"FB1570" | b"C178FF" | b"FB1313"),
        )
    });
    keys
}

/// Tipo e três valores: `00 modificadores tecla 00`, `01 00 clique 00`,
/// `03 00 mídia 00`, `04 00 roda 00`, `07 00 DPI 00`, `09 modo macro 00`, `0A clique intervalo vezes`.
type Button = [u8; 4];
pub(crate) type Buttons = [Button; 16];

const LEFT_CLICK: Button = [1, 0, 0xF0, 0];
/// Só no SM809 se sabe qual botão ocupa cada posição; em outro modelo, gravar
/// apagaria funções que o mouse não deixa ler de volta.
const SM809: Key = *b"FB1570";
/// Ponto de partida para o SM809. Não é o de fábrica: o mapa do fabricante
/// (firmware 2.1) troca os botões de lugar no 3.01.
const SUGGESTED: Buttons = [
    LEFT_CLICK,
    [1, 0, 0xF1, 0],
    [1, 0, 0xF2, 0],
    [7, 0, 1, 0],
    [7, 0, 2, 0],
    [0, 0, 0x1E, 0],
    [0, 0, 0x1F, 0],
    [0, 0, 0x20, 0],
    [1, 0, 0xF4, 0],
    [0, 0, 0x22, 0],
    [0, 0, 0x23, 0],
    [1, 0, 0xF3, 0],
    [0, 0, 0x24, 0],
    [0, 0, 0x25, 0],
    [0x0A, 0xF0, 50, 2],
    TURBO,
];

/// Macro 1, repetida até soltar o botão.
const TURBO: Button = [9, 2, 1, 0];

/// Uma volta da macro: aperta e solta o clique esquerdo, 10 vezes por segundo.
/// shortcut: velocidade fixa; virar ajuste se alguém pedir outra.
fn turbo_macro() -> [u8; 128] {
    const RELEASE: u8 = 0x80;
    /// Em passos de 10 ms.
    const WAIT: u8 = 5;
    let mut data = [0; 128];
    // Número de repetições (dois bytes) e pares de espera e tecla.
    data[..6].copy_from_slice(&[0, 1, WAIT, LEFT_CLICK[2], RELEASE | WAIT, LEFT_CLICK[2]]);
    data
}

/// Do primeiro botão que pode não mandar nada ao computador (DPI) em diante.
const PROBED: std::ops::Range<usize> = 3..16;

/// Mapa provisório da identificação: uma letra por botão, a partir do A.
fn probe_map() -> Buttons {
    let mut map = SUGGESTED;
    for (letter, slot) in (0x04..).zip(PROBED) {
        map[slot] = [0, 0, letter, 0];
    }
    map
}

/// O que a tela pede para gravar.
#[derive(Clone, Copy)]
enum Change {
    Setup(Setup),
    Buttons(Buttons),
    /// Uma letra em cada botão, até o próximo `Buttons`.
    Probe,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Setup {
    color: [u8; 3],
    effect: u8,
    /// Brilho ou velocidade, conforme o efeito.
    level: u8,
    /// Muda de sentido a cada efeito e não é documentado: volta como veio.
    extra: u8,
    /// 1000 Hz dividido por este número.
    divisor: u8,
}

#[derive(Clone, PartialEq, Debug)]
struct Board {
    name: String,
    firmware: String,
    setup: Setup,
    /// Se a posição de cada botão é conhecida neste modelo.
    mapped: bool,
}

struct Link {
    interface: nusb::Interface,
    key: Key,
}

impl Link {
    fn receive(&self) -> anyhow::Result<Packet> {
        let data = self
            .interface
            .control_in(
                ControlIn {
                    control_type: ControlType::Class,
                    recipient: Recipient::Interface,
                    request: GET_REPORT,
                    value: FEATURE,
                    index: CONFIG.into(),
                    length: 8,
                },
                TIMEOUT,
            )
            .wait()?;
        Packet::try_from(data.as_slice()).context("resposta incompleta do mouse")
    }

    /// Manda e espera a resposta ao mesmo comando; `None` se o mouse ignorou.
    fn ask(&self, command: u8, values: &[u8], tries: u8) -> anyhow::Result<Option<Packet>> {
        self.interface
            .control_out(
                ControlOut {
                    control_type: ControlType::Class,
                    recipient: Recipient::Interface,
                    request: SET_REPORT,
                    value: FEATURE,
                    index: CONFIG.into(),
                    data: &scramble(packet(command, values), self.key),
                },
                TIMEOUT,
            )
            .wait()?;
        for _ in 0..tries {
            std::thread::sleep(Duration::from_millis(5));
            let reply = unscramble(self.receive()?, self.key);
            if reply[0] == command {
                return Ok(Some(reply));
            }
        }
        Ok(None)
    }

    fn read(&self, group: u8) -> anyhow::Result<Packet> {
        self.ask(group | READ, &[], 20)?
            .context("o mouse não respondeu")
    }

    fn write(&self, group: u8, values: &[u8]) -> anyhow::Result<()> {
        self.ask(group, values, 20)?
            .context("o mouse não confirmou a gravação")?;
        std::thread::sleep(Duration::from_millis(30));
        Ok(())
    }

    fn write_buttons(&self, buttons: &Buttons) -> anyhow::Result<()> {
        ensure!(
            self.key == SM809,
            "os botões deste modelo não são conhecidos"
        );
        // Sem o clique esquerdo não dá nem para desfazer.
        ensure!(buttons[0] == LEFT_CLICK, "o clique esquerdo não pode mudar");
        // Antes do mapa: o botão nunca aponta para uma macro que ainda não existe.
        if buttons.contains(&TURBO) {
            self.write_table(MACRO, TURBO[2], &turbo_macro())?;
        }
        self.write_table(BUTTONS, BUTTONS_PAGE, buttons.as_flattened())
    }

    fn write_table(&self, group: u8, page: u8, table: &[u8]) -> anyhow::Result<()> {
        let mut blocks = self.interface.endpoint::<Interrupt, Out>(BLOCKS)?;
        self.write(group, &[page, table.len() as u8])?;
        for block in table.chunks(32) {
            let sent = blocks.transfer_blocking(block.to_vec().into(), TIMEOUT);
            sent.status
                .context("gravação interrompida; aplique de novo")?;
            ensure!(
                sent.actual_len == block.len(),
                "gravação incompleta; aplique de novo"
            );
            std::thread::sleep(Duration::from_millis(30));
        }
        Ok(())
    }

    fn setup(&self) -> anyhow::Result<Setup> {
        let color = self.read(COLOR)?;
        let effect = self.read(EFFECT)?;
        // Por último: a resposta da taxa fica parada na saída, e `candidates`
        // conta com ela ter um valor só.
        let rate = self.read(RATE)?;
        Ok(Setup {
            color: [color[1], color[2], color[3]],
            effect: effect[1],
            level: effect[2],
            extra: effect[3],
            divisor: rate[1],
        })
    }
}

/// Acompanha o cabo até o `Mouse` sumir. Só lista os aparelhos, sem abrir nenhum.
fn watch(present: &Arc<AtomicBool>, ctx: egui::Context) {
    let present = Arc::downgrade(present);
    std::thread::spawn(move || {
        while let Some(flag) = present.upgrade() {
            let now = matches!(find(), Ok(Some(info)) if info.device_version() >> 8 == 3);
            if flag.swap(now, Ordering::Relaxed) != now {
                ctx.request_repaint();
            }
            drop(flag);
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// `None` quando não há mouse compatível ligado.
fn find() -> anyhow::Result<Option<nusb::DeviceInfo>> {
    Ok(nusb::list_devices()
        .wait()
        .context("falha ao procurar mouses USB")?
        .find(|d| d.vendor_id() == VENDOR && d.product_id() == PRODUCT))
}

fn connect(info: &nusb::DeviceInfo) -> anyhow::Result<Link> {
    let [major, minor] = info.device_version().to_be_bytes();
    ensure!(
        major == 3,
        "firmware {major:x}.{minor:02x} ainda não suportado: só conheço o 3.x"
    );
    let interface = info
        .open()
        .wait()
        .context("não foi possível abrir o mouse")?
        .claim_interface(CONFIG)
        .wait()
        .context("a interface de ajuste do mouse está em uso")?;
    let mut link = Link {
        interface,
        key: [0; 6],
    };
    // A primeira leitura só descarta uma resposta pendente.
    link.receive()?;
    std::thread::sleep(Duration::from_millis(20));
    for key in candidates(link.receive()?) {
        link.key = key;
        if let Some(reply) = link.ask(FIRMWARE | READ, &[], 3)?
            && reply[1..3] == [major, minor]
        {
            return Ok(link);
        }
    }
    anyhow::bail!("o mouse não se identificou; desconecte, conecte de novo e recarregue")
}

/// Grava só o que mudou e relê: no mouse a gravação é permanente.
fn apply(link: &Link, wanted: Setup) -> anyhow::Result<()> {
    let now = link.setup()?;
    if wanted.color != now.color {
        link.write(COLOR, &wanted.color)?;
    }
    if (wanted.effect, wanted.level, wanted.extra) != (now.effect, now.level, now.extra) {
        link.write(EFFECT, &[wanted.effect, wanted.level, wanted.extra])?;
    }
    if wanted.divisor != now.divisor {
        link.write(RATE, &[wanted.divisor])?;
    }
    ensure!(
        link.setup()? == wanted,
        "o mouse não guardou todos os ajustes"
    );
    Ok(())
}

/// Lê o mouse, aplicando antes o que houver.
fn run(change: Option<Change>) -> anyhow::Result<Option<Board>> {
    let Some(info) = find()? else {
        ensure!(change.is_none(), "mouse desconectado");
        return Ok(None);
    };
    let link = connect(&info)?;
    let buttons = match change {
        Some(Change::Buttons(buttons)) => Some(buttons),
        Some(Change::Probe) => Some(probe_map()),
        Some(Change::Setup(wanted)) => {
            apply(&link, wanted)?;
            None
        }
        None => None,
    };
    if let Some(buttons) = buttons {
        let written = link.write_buttons(&buttons);
        // Mesmo com falha: deixa na saída a resposta com que `candidates` conta.
        link.read(RATE)?;
        written?;
    }
    let version = info.device_version();
    Ok(Some(Board {
        name: info.product_string().unwrap_or("Mouse").trim().to_string(),
        firmware: format!("{:x}.{:02x}", version >> 8, version & 0xFF),
        setup: link.setup()?,
        mapped: link.key == SM809,
    }))
}

fn is_denied(err: &anyhow::Error) -> bool {
    err.downcast_ref::<nusb::Error>()
        .is_some_and(|err| err.kind() == nusb::ErrorKind::PermissionDenied)
}

#[derive(Default)]
struct State {
    board: Option<Board>,
    /// Mapa que o mouse acabou de aceitar; a tela recolhe para guardar.
    written: Option<Buttons>,
    message: Option<String>,
    /// O mouse está com as letras da identificação.
    probing: bool,
    denied: bool,
    busy: bool,
}

pub(crate) struct Mouse {
    state: Arc<Mutex<State>>,
    /// Há um mouse compatível no cabo agora; sem ele o módulo some do menu.
    present: Arc<AtomicBool>,
    loaded: bool,
    /// Última leitura que a tela recebeu; quando muda, o rascunho recomeça dela.
    seen: Option<Board>,
    draft: Option<Setup>,
    tab: usize,
    /// Último mapa gravado pelo app, já que o mouse não informa o que tem.
    pub(crate) saved: Option<Buttons>,
    buttons: Buttons,
    /// Último botão reconhecido na identificação.
    pressed: Option<usize>,
    ctx: egui::Context,
}

impl Mouse {
    pub(crate) fn new(ctx: egui::Context, saved: Option<Buttons>) -> Self {
        let present = Arc::new(AtomicBool::new(false));
        // Nos testes não: o resultado dependeria do que está ligado no PC.
        if cfg!(target_os = "linux") && !cfg!(test) {
            watch(&present, ctx.clone());
        }
        Self {
            state: Arc::default(),
            present,
            loaded: false,
            seen: None,
            draft: None,
            tab: 0,
            saved,
            buttons: saved.unwrap_or(SUGGESTED),
            pressed: None,
            ctx,
        }
    }

    pub(crate) fn is_present(&self) -> bool {
        self.present.load(Ordering::Relaxed)
    }

    /// Sem o mouse, a próxima visita à tela lê tudo de novo.
    pub(crate) fn forget(&mut self) {
        self.loaded = false;
    }

    pub(crate) fn refresh(&mut self) {
        self.loaded = true;
        // Descarta o que não foi aplicado: a tela volta ao que está no mouse.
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
            let result = run(change);
            if let Ok(mut state) = state.lock() {
                state.busy = false;
                state.denied = result.as_ref().is_err_and(is_denied);
                state.message = match &result {
                    Err(err) => Some(format!("Falha: {err:#}")),
                    Ok(_) => change.map(|change| match change {
                        Change::Setup(_) => "Aplicado e conferido no mouse.".to_string(),
                        Change::Probe => "Aperte um botão do mouse.".to_string(),
                        Change::Buttons(_) => "Gravado: o mouse confirmou.".to_string(),
                    }),
                };
                match change {
                    // Mesmo com falha: parte das letras pode ter sido gravada.
                    Some(Change::Probe) => state.probing = true,
                    Some(Change::Buttons(_)) if result.is_ok() => state.probing = false,
                    _ => {}
                }
                if let (Ok(_), Some(Change::Buttons(buttons))) = (&result, change) {
                    state.written = Some(buttons);
                }
                state.board = result.ok().flatten();
            }
            ctx.request_repaint();
        });
    }
}

/// Fechar o app no meio da identificação não deixa as letras no mouse.
impl Drop for Mouse {
    fn drop(&mut self) {
        // Nos testes não: gravaria no mouse ligado de verdade.
        if !cfg!(test) && self.state.lock().is_ok_and(|state| state.probing) {
            let back = self.saved.unwrap_or(self.buttons);
            if let Err(err) = run(Some(Change::Buttons(back))) {
                eprintln!("mouse: as funções dos botões não voltaram: {err:#}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Capturas publicadas de mouses com firmware 3.01 e chaves diferentes.
    #[test]
    fn packets_match_the_captures() {
        assert_eq!(packet(0x83, &[]), [0x83, 0, 0, 0, 0, 0, 0, 0x7C]);
        assert_eq!(
            scramble(packet(0x83, &[]), *b"FB1313"),
            [0x27, 0x27, 0xD5, 0xFF, 0xE4, 0xE5, 0x7E, 0x76]
        );
        let idle = [0x27, 0x28, 0xF5, 0xFF, 0xF0, 0x0D, 0x66, 0x76];
        assert_eq!(scramble([0; 8], *b"FB1570"), idle);
        assert_eq!(candidates(idle)[0], *b"FB1570");
        let color = packet(COLOR, &[1, 2, 255]);
        assert_eq!(unscramble(scramble(color, *b"C178FF"), *b"C178FF"), color);
    }

    #[test]
    fn turbo_presses_and_releases_the_left_click() {
        let data = turbo_macro();
        assert_eq!(data[..8], [0, 1, 5, 0xF0, 0x85, 0xF0, 0, 0]);
        assert!(data[8..].iter().all(|b| *b == 0));
    }

    #[test]
    fn key_is_found_after_a_reply_and_wrong_guesses_are_harmless() {
        let key = *b"A0B1C2";
        let keys = candidates(scramble([RATE | READ, 8, 0, 0, 0, 0, 0, 0], key));
        assert!(keys.contains(&key));
        for guess in keys.into_iter().filter(|guess| *guess != key) {
            let seen = unscramble(scramble(packet(FIRMWARE | READ, &[]), guess), key);
            let sum = seen.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
            assert!(sum != 0xFF && seen[0] & READ != 0);
        }
        assert!(candidates([0; 8]).is_empty());
    }

    /// Muda e devolve cor, efeito e taxa: `cargo test real_mouse -- --ignored`.
    #[test]
    #[ignore = "precisa do mouse ligado"]
    fn real_mouse_round_trip() {
        let before = run(None).unwrap().expect("mouse ligado");
        println!("{before:?}");
        let red = Setup {
            color: [255, 0, 0],
            effect: 1,
            level: 255,
            extra: 0,
            divisor: 2,
        };
        let changed = run(Some(Change::Setup(red)));
        println!("{changed:?}");
        let restored = run(Some(Change::Setup(before.setup)));
        assert_eq!(changed.unwrap().unwrap().setup, red);
        assert_eq!(restored.unwrap().unwrap(), before);
    }
}
