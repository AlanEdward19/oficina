//! Wi-Fi na central rápida da Dock, sem o painel do Windows: redes por perto,
//! a rede atual com o sinal, conectar (com o perfil salvo ou, numa rede nova,
//! com a senha num perfil temporário) e desconectar. Pela WLAN API do Windows,
//! que já vem nele. Nada é lido enquanto o painel está fechado; a varredura
//! roda numa thread e manda a lista duas vezes: a que o Windows já tinha, na
//! hora, e a nova quando ela termina.
//!
//! A senha só passa pela memória até o `WlanConnect`: não é salva nem escrita
//! em lugar nenhum, e a Faísca não fica sabendo.

#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::{Value, json};

/// Uma rede por perto, já juntada (o mesmo nome em vários pontos de acesso vira uma).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub ssid: String,
    /// 0 a 100.
    pub signal: u32,
    pub secure: bool,
    /// O perfil salvo no Windows, se houver (conecta sem pedir senha).
    pub profile: String,
    pub connected: bool,
    /// Autenticação e cifra como o perfil espera (ex.: "WPA2PSK", "AES").
    pub auth: String,
    pub cipher: String,
}

/// Junta as redes do mesmo nome (fica a mais forte, com o perfil e a conexão de
/// qualquer uma) e ordena: a conectada, as salvas e o resto pelo sinal. Redes
/// sem nome (ocultas) ficam de fora.
pub fn merge(list: Vec<Net>) -> Vec<Net> {
    let mut out: Vec<Net> = Vec::new();
    for n in list.into_iter().filter(|n| !n.ssid.trim().is_empty()) {
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) => {
                if n.signal > o.signal {
                    o.signal = n.signal;
                }
                if o.profile.is_empty() {
                    o.profile = n.profile.clone();
                }
                o.connected |= n.connected;
            }
            None => out.push(n),
        }
    }
    out.sort_by(|a, b| b.connected.cmp(&a.connected).then((!b.profile.is_empty()).cmp(&!a.profile.is_empty())).then(b.signal.cmp(&a.signal)).then(a.ssid.cmp(&b.ssid)));
    out
}

/// Barras de sinal (0 a 4), como no Windows.
pub fn bars(signal: u32) -> u32 {
    match signal {
        0..=10 => 0,
        11..=35 => 1,
        36..=60 => 2,
        61..=80 => 3,
        _ => 4,
    }
}

/// A lista que vai para a página.
pub fn json(radio: Option<bool>, nets: &[Net], scanning: bool) -> Value {
    json!({
        "radio": radio,
        "scanning": scanning,
        "nets": nets.iter().map(|n| json!({ "ssid": n.ssid, "bars": bars(n.signal), "secure": n.secure, "known": !n.profile.is_empty(), "on": n.connected })).collect::<Vec<_>>(),
    })
}

fn xml(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&apos;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

/// O perfil (XML do Windows) para entrar numa rede nova com senha, sem salvar.
/// O nome vai também em hexadecimal, que vale para qualquer caractere.
pub fn profile_xml(ssid: &str, password: &str, auth: &str, cipher: &str) -> Option<String> {
    let hex: String = ssid.bytes().map(|b| format!("{b:02X}")).collect();
    let open = auth == "open";
    if auth.is_empty() || ssid.is_empty() || ssid.len() > 32 || (!open && !(8..=63).contains(&password.chars().count())) {
        return None;
    }
    let key = if open {
        String::new()
    } else {
        format!("<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", xml(password))
    };
    let (auth, cipher) = if open { ("open", "none") } else { (auth, cipher) };
    Some(format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>manual</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM></WLANProfile>",
        name = xml(ssid)
    ))
}

/// Autenticação e cifra do perfil a partir dos números da WLAN API
/// (`DOT11_AUTH_ALGO_*`, `DOT11_CIPHER_ALGO_*`). Redes corporativas (com
/// usuário) ficam sem nome: só entram pelo perfil salvo.
pub fn auth_names(auth: i32, cipher: i32) -> (&'static str, &'static str) {
    let a = match auth {
        1 => "open",
        4 => "WPAPSK",
        7 => "WPA2PSK",
        9 => "WPA3SAE",
        _ => "",
    };
    let c = match cipher {
        0 => "none",
        2 => "TKIP",
        _ => "AES",
    };
    (a, c)
}

#[cfg(windows)]
pub use imp::{connect, disconnect, read};

#[cfg(windows)]
mod imp {
    use super::{Net, auth_names, json, merge, profile_xml};
    use serde_json::Value;
    use std::{
        ffi::c_void,
        ptr::{null, null_mut},
        sync::mpsc,
        time::{Duration, Instant},
    };
    use windows_sys::{
        Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*},
        core::GUID,
    };

    /// A sessão com o serviço de Wi-Fi; fecha sozinha.
    struct Wlan(HANDLE);

    impl Drop for Wlan {
        fn drop(&mut self) {
            // SAFETY: alça aberta por `open`, fechada uma vez só.
            unsafe { WlanCloseHandle(self.0, null()) };
        }
    }

    /// Abre a sessão e acha o primeiro adaptador de Wi-Fi.
    fn open() -> Option<(Wlan, GUID)> {
        // SAFETY: a lista volta alocada pela WLAN API e é solta com WlanFreeMemory.
        unsafe {
            let (mut ver, mut h) = (0u32, null_mut());
            if WlanOpenHandle(2, null(), &mut ver, &mut h) != 0 {
                return None;
            }
            let w = Wlan(h);
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = null_mut();
            if WlanEnumInterfaces(w.0, null(), &mut list) != 0 || list.is_null() {
                return None;
            }
            let g = ((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
            WlanFreeMemory(list as *const c_void);
            Some((w, g?))
        }
    }

    /// O rádio está ligado (por software e pela tecla do notebook)?
    fn radio(w: &Wlan, g: &GUID) -> Option<bool> {
        // SAFETY: a resposta é um WLAN_RADIO_STATE alocado pela API, solto no fim.
        unsafe {
            let (mut size, mut data) = (0u32, null_mut());
            if WlanQueryInterface(w.0, g, wlan_intf_opcode_radio_state, null(), &mut size, &mut data, null_mut()) != 0 || data.is_null() {
                return None;
            }
            let st = &*(data as *const WLAN_RADIO_STATE);
            let n = (st.dwNumberOfPhys as usize).min(64);
            let on = st.PhyRadioState[..n].iter().any(|p| p.dot11SoftwareRadioState == dot11_radio_state_on && p.dot11HardwareRadioState == dot11_radio_state_on);
            WlanFreeMemory(data);
            Some(on)
        }
    }

    /// As redes que o Windows conhece agora (da última varredura).
    fn nets(w: &Wlan, g: &GUID) -> Vec<Net> {
        let mut out = Vec::new();
        // SAFETY: a lista tem `dwNumberOfItems` itens seguidos; solta no fim.
        unsafe {
            let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = null_mut();
            if WlanGetAvailableNetworkList(w.0, g, 0, null(), &mut list) != 0 || list.is_null() {
                return out;
            }
            let first = (*list).Network.as_ptr();
            for i in 0..(*list).dwNumberOfItems as usize {
                let a = &*first.add(i);
                let len = (a.dot11Ssid.uSSIDLength as usize).min(32);
                let profile: Vec<u16> = a.strProfileName.iter().copied().take_while(|&c| c != 0).collect();
                let (auth, cipher) = auth_names(a.dot11DefaultAuthAlgorithm, a.dot11DefaultCipherAlgorithm);
                out.push(Net {
                    ssid: String::from_utf8_lossy(&a.dot11Ssid.ucSSID[..len]).into_owned(),
                    signal: a.wlanSignalQuality.min(100),
                    secure: a.bSecurityEnabled != 0,
                    profile: String::from_utf16_lossy(&profile),
                    connected: a.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    auth: auth.into(),
                    cipher: cipher.into(),
                });
            }
            WlanFreeMemory(list as *const c_void);
        }
        out
    }

    unsafe extern "system" fn note(d: *mut L2_NOTIFICATION_DATA, ctx: *mut c_void) {
        // SAFETY: `ctx` é o Sender de `listen`, vivo até `unlisten` voltar.
        unsafe {
            if !d.is_null() && !ctx.is_null() && (*d).NotificationSource == WLAN_NOTIFICATION_SOURCE_ACM {
                let _ = (*(ctx as *const mpsc::Sender<u32>)).send((*d).NotificationCode);
            }
        }
    }

    /// Passa a receber os avisos do serviço (varredura, conexão) em `tx`.
    fn listen(w: &Wlan, tx: &mpsc::Sender<u32>) -> bool {
        // SAFETY: `tx` vive até `unlisten`, que espera um aviso em andamento acabar.
        unsafe { WlanRegisterNotification(w.0, WLAN_NOTIFICATION_SOURCE_ACM, 1, Some(note), tx as *const _ as *const c_void, null(), null_mut()) == 0 }
    }

    fn unlisten(w: &Wlan) {
        // SAFETY: tira o registro feito em `listen`.
        unsafe { WlanRegisterNotification(w.0, WLAN_NOTIFICATION_SOURCE_NONE, 1, None, null(), null(), null_mut()) };
    }

    /// Espera um dos avisos, até o prazo.
    fn wait(rx: &mpsc::Receiver<u32>, codes: &[i32], limit: Duration) {
        let end = Instant::now() + limit;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(c) if codes.contains(&(c as i32)) => return,
                Ok(_) => {}
                Err(_) => return,
            }
        }
    }

    /// Lê o rádio e as redes: manda na hora a lista que o Windows já tem e,
    /// depois de varrer (até 8 s), a nova. Roda numa thread.
    pub fn read(send: impl Fn(Value)) {
        let Some((w, g)) = open() else {
            send(json(None, &[], false));
            return;
        };
        let on = radio(&w, &g);
        let on_now = on == Some(true);
        send(json(on, &if on_now { merge(nets(&w, &g)) } else { Vec::new() }, on_now));
        if !on_now {
            return;
        }
        let (tx, rx) = mpsc::channel();
        // SAFETY: varredura no adaptador achado; o resultado chega por aviso.
        if listen(&w, &tx) && unsafe { WlanScan(w.0, &g, null(), null(), null()) } == 0 {
            wait(&rx, &[wlan_notification_acm_scan_complete, wlan_notification_acm_scan_fail], Duration::from_secs(8));
        }
        unlisten(&w);
        send(json(on, &merge(nets(&w, &g)), false));
    }

    /// Entra numa rede: com o perfil salvo ou, com a senha, num perfil
    /// temporário (o Windows não guarda). Espera até 20 s e diz se conectou.
    pub fn connect(ssid: &str, password: Option<&str>) -> bool {
        let Some((w, g)) = open() else { return false };
        let Some(net) = merge(nets(&w, &g)).into_iter().find(|n| n.ssid == ssid) else { return false };
        let saved = !net.profile.is_empty() && password.is_none();
        let profile = if saved {
            net.profile.clone()
        } else {
            let auth = if net.secure { net.auth.as_str() } else { "open" };
            match profile_xml(ssid, password.unwrap_or(""), auth, &net.cipher) {
                Some(x) => x,
                None => return false,
            }
        };
        let wide: Vec<u16> = profile.encode_utf16().chain(Some(0)).collect();
        let params = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: if saved { wlan_connection_mode_profile } else { wlan_connection_mode_temporary_profile },
            strProfile: wide.as_ptr(),
            pDot11Ssid: null_mut(),
            pDesiredBssidList: null_mut(),
            dot11BssType: dot11_BSS_type_infrastructure,
            dwFlags: 0,
        };
        let (tx, rx) = mpsc::channel();
        let listening = listen(&w, &tx);
        // SAFETY: parâmetros e perfil vivem até a chamada voltar.
        let asked = unsafe { WlanConnect(w.0, &g, &params, null()) } == 0;
        if asked && listening {
            wait(&rx, &[wlan_notification_acm_connection_complete, wlan_notification_acm_connection_attempt_fail], Duration::from_secs(20));
        }
        unlisten(&w);
        asked && nets(&w, &g).iter().any(|n| n.ssid == ssid && n.connected)
    }

    /// Sai da rede atual.
    pub fn disconnect() {
        if let Some((w, g)) = open() {
            // SAFETY: adaptador achado agora; se não estiver conectado, só falha.
            unsafe { WlanDisconnect(w.0, &g, null()) };
        }
    }
}

#[cfg(not(windows))]
pub fn read(send: impl Fn(Value)) {
    send(json(None, &[], false));
}
#[cfg(not(windows))]
pub fn connect(_ssid: &str, _password: Option<&str>) -> bool {
    false
}
#[cfg(not(windows))]
pub fn disconnect() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(ssid: &str, signal: u32, profile: &str, connected: bool) -> Net {
        Net { ssid: ssid.into(), signal, secure: true, profile: profile.into(), connected, auth: "WPA2PSK".into(), cipher: "AES".into() }
    }

    #[test]
    fn junta_e_ordena_as_redes() {
        let list = merge(vec![
            net("Vizinho", 90, "", false),
            net("Casa", 40, "Casa", false),
            net("Casa", 70, "", true),
            net("", 99, "", false),
            net("Café", 20, "Café", false),
            net("Rua", 60, "", false),
        ]);
        let names: Vec<&str> = list.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(names, ["Casa", "Café", "Vizinho", "Rua"]);
        assert_eq!((list[0].signal, list[0].profile.as_str(), list[0].connected), (70, "Casa", true));
    }

    #[test]
    fn barras_de_sinal() {
        assert_eq!([0, 10, 11, 50, 70, 81, 100].map(bars), [0, 0, 1, 2, 3, 4, 4]);
    }

    #[test]
    fn lista_para_a_pagina() {
        let v = json(Some(true), &[net("Casa", 70, "Casa", true)], true);
        assert_eq!(v["radio"], true);
        assert_eq!(v["scanning"], true);
        assert_eq!(v["nets"][0], serde_json::json!({ "ssid": "Casa", "bars": 3, "secure": true, "known": true, "on": true }));
        // Sem adaptador: rádio desconhecido, lista vazia.
        assert_eq!(json(None, &[], false)["radio"], Value::Null);
    }

    #[test]
    fn perfil_temporario_com_senha() {
        let x = profile_xml("Casa & <Cia>", "senha\"forte'1", "WPA2PSK", "AES").unwrap();
        assert!(x.contains("<name>Casa &amp; &lt;Cia&gt;</name>"));
        assert!(x.contains("<hex>436173612026203C4369613E</hex>"));
        assert!(x.contains("<keyMaterial>senha&quot;forte&apos;1</keyMaterial>"));
        assert!(x.contains("<authentication>WPA2PSK</authentication><encryption>AES</encryption>"));
        assert!(x.contains("<connectionMode>manual</connectionMode>"));
    }

    #[test]
    fn senha_fora_do_tamanho_ou_rede_aberta() {
        assert!(profile_xml("Casa", "curta", "WPA2PSK", "AES").is_none());
        assert!(profile_xml("Casa", &"x".repeat(64), "WPA2PSK", "AES").is_none());
        assert!(profile_xml("", "12345678", "WPA2PSK", "AES").is_none());
        let open = profile_xml("Praça", "", "open", "none").unwrap();
        assert!(open.contains("<authentication>open</authentication><encryption>none</encryption>"));
        assert!(!open.contains("sharedKey"));
    }

    #[test]
    fn autenticacao_pelos_numeros_da_api() {
        assert_eq!(auth_names(1, 0), ("open", "none"));
        assert_eq!(auth_names(7, 4), ("WPA2PSK", "AES"));
        assert_eq!(auth_names(9, 4), ("WPA3SAE", "AES"));
        assert_eq!(auth_names(4, 2), ("WPAPSK", "TKIP"));
        // Corporativa (usuário e senha): sem perfil temporário.
        assert_eq!(auth_names(6, 4).0, "");
        assert!(profile_xml("Empresa", "12345678", "", "AES").is_none());
    }
}
