//! Os painéis da central rápida que não são Wi-Fi: Bluetooth, Projetar, brilho
//! e os rádios. Tudo é lido só quando o painel abre, nunca de tempos em tempos.
//!
//! - Rádios (ligar e desligar Wi-Fi e Bluetooth): `Windows.Devices.Radios`, a
//!   mesma API dos ajustes rápidos do Windows, por um PowerShell que já vem nele
//!   (como o widget de mídia), só na hora do clique.
//! - Bluetooth: os pareados pela API clássica (`BluetoothFindFirstDevice`), sem
//!   procurar aparelhos novos. Conectar e desconectar um aparelho não tem API
//!   pública no Windows; "Adicionar dispositivo…" abre as Configurações.
//! - Projetar: os quatro modos do Win+P, com `SetDisplayConfig`.
//! - Brilho: o painel interno do notebook (`\\.\LCD`); sem ele, não aparece.
//! - Luz noturna: o Windows não tem API pública para ela. A central diz isso e
//!   oferece as Configurações.

#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::{Value, json};

/// Os quatro modos de projetar, na ordem do Win+P.
#[cfg_attr(not(test), allow(dead_code))]
pub const MODES: [&str; 4] = ["internal", "clone", "extend", "external"];

/// O modo pelo número de topologia do Windows (`DISPLAYCONFIG_TOPOLOGY_*`).
pub fn mode_of(topology: i32) -> Option<&'static str> {
    match topology {
        1 => Some("internal"),
        2 => Some("clone"),
        4 => Some("extend"),
        8 => Some("external"),
        _ => None,
    }
}

/// O pedido para o `SetDisplayConfig` (`SDC_TOPOLOGY_*`) de um modo.
pub fn topology_of(mode: &str) -> Option<u32> {
    match mode {
        "internal" => Some(1),
        "clone" => Some(2),
        "extend" => Some(4),
        "external" => Some(8),
        _ => None,
    }
}

/// O tipo do aparelho pela classe Bluetooth (o "major class" e um pouco do menor).
pub fn bt_kind(class: u32) -> &'static str {
    let major = (class >> 8) & 0x1f;
    let minor = (class >> 2) & 0x3f;
    match major {
        1 => "computador",
        2 => "telefone",
        4 if matches!(minor, 1 | 2 | 6) => "fone",
        4 => "som",
        5 if minor & 0x10 != 0 => "teclado",
        5 => "mouse",
        _ => "aparelho",
    }
}

/// Um aparelho pareado, para a página.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    pub class: u32,
    pub connected: bool,
}

pub fn bt_json(radio: Option<bool>, devices: &[Device]) -> Value {
    let mut list: Vec<&Device> = devices.iter().filter(|d| !d.name.trim().is_empty()).collect();
    list.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    json!({
        "radio": radio,
        "devices": list.iter().map(|d| json!({ "name": d.name, "kind": bt_kind(d.class), "on": d.connected })).collect::<Vec<_>>(),
    })
}

/// O script que liga ou desliga um rádio (`WiFi` ou `Bluetooth`) e escreve o
/// estado depois: "On", "Off" ou nada (sem esse rádio).
pub fn radio_script(kind: &str, on: Option<bool>) -> Option<String> {
    if !matches!(kind, "WiFi" | "Bluetooth") {
        return None;
    }
    let set = match on {
        Some(true) => "[void](Await ($r.SetStateAsync('On')) ([Windows.Devices.Radios.RadioAccessStatus]))",
        Some(false) => "[void](Await ($r.SetStateAsync('Off')) ([Windows.Devices.Radios.RadioAccessStatus]))",
        None => "",
    };
    Some(format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }} | Select-Object -First 1
function Await($op, [Type]$t) {{ $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op)); [void]$task.Wait(5000); $task.Result }}
[void][Windows.Devices.Radios.Radio, Windows.System.Devices, ContentType = WindowsRuntime]
[void](Await ([Windows.Devices.Radios.Radio]::RequestAccessAsync()) ([Windows.Devices.Radios.RadioAccessStatus]))
$radios = Await ([Windows.Devices.Radios.Radio]::GetRadiosAsync()) ([System.Collections.Generic.IReadOnlyList[Windows.Devices.Radios.Radio]])
$r = $radios | Where-Object {{ $_.Kind -eq '{kind}' }} | Select-Object -First 1
if ($r) {{ {set}; Write-Output $r.State }}
"#
    ))
}

/// A resposta do script: o rádio ligado, desligado ou ausente.
pub fn radio_state(out: &str) -> Option<bool> {
    match out.trim() {
        "On" => Some(true),
        "Off" | "Disabled" => Some(false),
        _ => None,
    }
}

/// O brilho mais perto do pedido entre os níveis que o painel aceita.
pub fn nearest_level(levels: &[u8], want: u8) -> Option<u8> {
    levels.iter().copied().min_by_key(|&l| (l as i32 - want as i32).abs())
}

/// Um pedido de um painel da central (`painel:<o quê>[:<arg>]`). Roda numa
/// thread; cada resposta vai para a página como `Dock.painel(nome, dados)`.
pub fn painel(arg: &str, send: &dyn Fn(&str, Value)) {
    let (cmd, rest) = arg.split_once(':').unwrap_or((arg, ""));
    let wifi = |send: &dyn Fn(&str, Value)| crate::wifi::read(|v| send("wifi", v));
    match cmd {
        "wifi" => wifi(send),
        "wifi-radio" => {
            imp::radio("WiFi", Some(rest == "1"));
            wifi(send);
        }
        // {"ssid": "…", "senha": "…"}: a senha só existe aqui até o WlanConnect.
        "wifi-entrar" => {
            let v: Value = serde_json::from_str(rest).unwrap_or_default();
            let ssid = v["ssid"].as_str().unwrap_or("").to_string();
            let ok = !ssid.is_empty() && crate::wifi::connect(&ssid, v["senha"].as_str().filter(|s| !s.is_empty()));
            send("wifi-fim", json!({ "ok": ok, "ssid": ssid }));
            wifi(send);
        }
        "wifi-sair" => {
            crate::wifi::disconnect();
            wifi(send);
        }
        "bt" => imp::bluetooth(send),
        "bt-radio" => {
            imp::radio("Bluetooth", Some(rest == "1"));
            imp::bluetooth(send);
        }
        "projetar" => {
            if let Some(t) = topology_of(rest) {
                imp::project(t);
            }
            send("projetar", json!({ "mode": imp::projecting() }));
        }
        "brilho" => {
            if let Ok(n) = rest.parse::<u8>() {
                imp::set_brightness(n.min(100));
            }
            send("brilho", json!({ "level": imp::brightness() }));
        }
        // A ferramenta de captura do sistema (no Windows, o Recorte).
        "capturar" => {
            #[cfg(windows)]
            crate::system::open_path("ms-screenclip:");
            #[cfg(not(windows))]
            crate::system::press("shot");
        }
        // Parear aparelho novo e a Luz noturna: só as Configurações do Windows fazem.
        "bt-novo" => crate::system::open_path("ms-settings:bluetooth"),
        "noite" => crate::system::open_path("ms-settings:nightlight"),
        _ => {}
    }
}

#[cfg(windows)]
mod imp {
    use super::{Device, Value, bt_json, mode_of, nearest_level, radio_script, radio_state};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Devices::{
            Bluetooth::*,
            Display::{GetDisplayConfigBufferSizes, QDC_DATABASE_CURRENT, QueryDisplayConfig, SDC_APPLY, SetDisplayConfig},
        },
        Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
        System::IO::DeviceIoControl,
    };

    /// Roda um script no PowerShell do Windows (sem janela) e devolve a saída.
    fn ps(script: &str) -> Option<String> {
        use std::os::windows::process::CommandExt;
        let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &crate::dock::base64(&utf16)])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Liga, desliga (ou só lê, com `None`) um rádio. Devolve o estado depois.
    pub fn radio(kind: &str, on: Option<bool>) -> Option<bool> {
        radio_state(&ps(&radio_script(kind, on)?)?)
    }

    /// Algum rádio Bluetooth ligado, pela API clássica (rápido).
    fn bt_found() -> bool {
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio: HANDLE = null_mut();
        // SAFETY: busca e alças fechadas aqui mesmo.
        unsafe {
            let find = BluetoothFindFirstRadio(&p, &mut radio);
            if find.is_null() {
                return false;
            }
            CloseHandle(radio);
            BluetoothFindRadioClose(find);
        }
        true
    }

    /// Os aparelhos pareados, sem procurar novos.
    fn bt_devices() -> Vec<Device> {
        let mut out = Vec::new();
        let p = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: 1,
            fReturnRemembered: 1,
            fReturnUnknown: 0,
            fReturnConnected: 1,
            fIssueInquiry: 0,
            cTimeoutMultiplier: 0,
            hRadio: null_mut(),
        };
        let mut info = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        // SAFETY: a busca é fechada no fim; o nome tem tamanho fixo.
        unsafe {
            let find = BluetoothFindFirstDevice(&p, &mut info);
            if find.is_null() {
                return out;
            }
            loop {
                let name: Vec<u16> = info.szName.iter().copied().take_while(|&c| c != 0).collect();
                out.push(Device { name: String::from_utf16_lossy(&name), class: info.ulClassofDevice, connected: info.fConnected != 0 });
                if out.len() >= 40 || BluetoothFindNextDevice(find, &mut info) == 0 {
                    break;
                }
            }
            BluetoothFindDeviceClose(find);
        }
        out
    }

    /// Manda os pareados na hora e, depois, o estado certo do rádio (o
    /// PowerShell leva um segundo).
    pub fn bluetooth(send: &dyn Fn(&str, Value)) {
        let devices = bt_devices();
        let found = bt_found();
        send("bt", bt_json(found.then_some(true), &devices));
        let state = radio("Bluetooth", None);
        if state != found.then_some(true) {
            send("bt", bt_json(state, &devices));
        }
    }

    /// O modo de projetar agora.
    pub fn projecting() -> Option<&'static str> {
        let (mut np, mut nm) = (0u32, 0u32);
        // SAFETY: vetores do tamanho que o Windows pediu; só leitura.
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_DATABASE_CURRENT, &mut np, &mut nm) != 0 {
                return None;
            }
            let mut paths = vec![std::mem::zeroed(); np as usize];
            let mut modes = vec![std::mem::zeroed(); nm as usize];
            let mut topo = 0;
            if QueryDisplayConfig(QDC_DATABASE_CURRENT, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), &mut topo) != 0 {
                return None;
            }
            mode_of(topo)
        }
    }

    /// Troca o modo, como o Win+P.
    pub fn project(topology: u32) {
        // SAFETY: sem caminhos próprios; o Windows usa os da topologia pedida.
        unsafe { SetDisplayConfig(0, null(), 0, null(), SDC_APPLY | topology) };
    }

    const QUERY_LEVELS: u32 = 0x0023_0494;
    const QUERY_NOW: u32 = 0x0023_0498;
    const SET_NOW: u32 = 0x0023_049C;

    /// O painel interno (notebook); sem ele, nada.
    fn lcd() -> Option<HANDLE> {
        let name: Vec<u16> = r"\\.\LCD".encode_utf16().chain(Some(0)).collect();
        // SAFETY: abre o dispositivo do painel; quem chama fecha.
        let h = unsafe { CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
        (h != INVALID_HANDLE_VALUE && !h.is_null()).then_some(h)
    }

    fn ioctl(h: HANDLE, code: u32, input: &[u8], out: &mut [u8]) -> Option<usize> {
        let mut got = 0u32;
        // SAFETY: buffers com o tamanho informado; chamada síncrona.
        let ok = unsafe { DeviceIoControl(h, code, input.as_ptr().cast(), input.len() as u32, out.as_mut_ptr().cast(), out.len() as u32, &mut got, null_mut()) };
        (ok != 0).then_some(got as usize)
    }

    /// Brilho do painel interno (0 a 100).
    pub fn brightness() -> Option<u8> {
        let h = lcd()?;
        let mut b = [0u8; 3];
        let n = ioctl(h, QUERY_NOW, &[], &mut b);
        // SAFETY: alça aberta em `lcd`.
        unsafe { CloseHandle(h) };
        // Política, na tomada, na bateria: vale a da tomada (as duas mudam juntas aqui).
        n.filter(|&n| n >= 3).map(|_| b[1].min(100))
    }

    pub fn set_brightness(want: u8) {
        let Some(h) = lcd() else { return };
        let mut levels = [0u8; 256];
        if let Some(n) = ioctl(h, QUERY_LEVELS, &[], &mut levels)
            && let Some(level) = nearest_level(&levels[..n], want)
        {
            // Política 3: tomada e bateria.
            ioctl(h, SET_NOW, &[3, level, level], &mut []);
        }
        // SAFETY: alça aberta em `lcd`.
        unsafe { CloseHandle(h) };
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Value;
    pub fn radio(_kind: &str, _on: Option<bool>) -> Option<bool> {
        None
    }
    pub fn bluetooth(send: &dyn Fn(&str, Value)) {
        send("bt", super::bt_json(None, &[]));
    }
    pub fn projecting() -> Option<&'static str> {
        None
    }
    pub fn project(_topology: u32) {}
    pub fn brightness() -> Option<u8> {
        None
    }
    pub fn set_brightness(_want: u8) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modos_de_projetar_ida_e_volta() {
        for m in MODES {
            assert_eq!(mode_of(topology_of(m).unwrap() as i32), Some(m));
        }
        assert_eq!(topology_of("tudo"), None);
        assert_eq!(mode_of(16), None);
    }

    #[test]
    fn tipo_do_aparelho_bluetooth() {
        // Fone de ouvido (áudio, "headphones"), mouse, teclado, telefone.
        assert_eq!(bt_kind(0x240418), "fone");
        assert_eq!(bt_kind(0x002580), "mouse");
        assert_eq!(bt_kind(0x002540), "teclado");
        assert_eq!(bt_kind(0x5a020c), "telefone");
        assert_eq!(bt_kind(0x240414), "som");
        assert_eq!(bt_kind(0), "aparelho");
    }

    #[test]
    fn pareados_conectados_primeiro() {
        let d = |n: &str, on| Device { name: n.into(), class: 0x240418, connected: on };
        let v = bt_json(Some(true), &[d("zeta", false), d("Alfa", false), d("Fone", true), d("  ", true)]);
        let names: Vec<&str> = v["devices"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Fone", "Alfa", "zeta"]);
        assert_eq!(v["devices"][0]["on"], true);
        assert_eq!(v["radio"], true);
    }

    #[test]
    fn script_do_radio() {
        let s = radio_script("Bluetooth", Some(false)).unwrap();
        assert!(s.contains("$_.Kind -eq 'Bluetooth'"));
        assert!(s.contains("SetStateAsync('Off')"));
        assert!(!radio_script("WiFi", None).unwrap().contains("SetStateAsync"));
        assert!(radio_script("'; Remove-Item", Some(true)).is_none());
        assert_eq!(radio_state("On\r\n"), Some(true));
        assert_eq!(radio_state("Off"), Some(false));
        assert_eq!(radio_state(""), None);
    }

    #[test]
    fn brilho_no_nivel_mais_perto() {
        assert_eq!(nearest_level(&[0, 25, 50, 75, 100], 60), Some(50));
        assert_eq!(nearest_level(&[10, 40, 100], 90), Some(100));
        assert_eq!(nearest_level(&[], 50), None);
    }

    #[test]
    fn painel_desconhecido_nao_responde() {
        let got = std::cell::Cell::new(0);
        painel("formatar:c", &|_, _| got.set(got.get() + 1));
        painel("bt-radio-x", &|_, _| got.set(got.get() + 1));
        assert_eq!(got.get(), 0);
    }
}
