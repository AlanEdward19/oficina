//! Instalador da Oficina para Windows.
//!
//! Um .exe só, que leva dentro o app (`Oficina.exe`), o núcleo (`oficinad.exe`)
//! e o `WebView2Loader.dll`. Instala para a pessoa, sem administrador, em
//! `%LOCALAPPDATA%\Programs\Oficina`: atalhos no Menu Iniciar e na Área de
//! Trabalho, entrada em "Aplicativos instalados" (com desinstalar) e, se ela
//! quiser, começar com o Windows. Rodar de novo atualiza: a Oficina aberta é
//! fechada com calma (ela guarda tudo) antes de trocar os arquivos.
//!
//! `--desinstalar` remove tudo (e pergunta se apaga as conversas e ajustes);
//! `--silencioso` não pergunta nada nem abre a Oficina no fim.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod payload {
    include!(concat!(env!("OUT_DIR"), "/payload.rs"));
}

const NAME: &str = "Oficina";
/// A entrada em "Aplicativos instalados" e a de começar com o Windows.
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Oficina";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const BUILD: Option<&str> = option_env!("OFICINA_BUILD");

/// Ícone da Faísca (a gota laranja com olhos), desenhado aqui: vai como
/// `Oficina.ico` para os atalhos e para "Aplicativos instalados".
pub fn icon_ico() -> Vec<u8> {
    let sizes = [16u32, 32, 48, 256];
    let images: Vec<Vec<u8>> = sizes.iter().map(|&s| bmp_entry(s, &drop_rgba(s))).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, img) in sizes.iter().zip(&images) {
        let dim = if *s >= 256 { 0 } else { *s as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend_from_slice(&img);
    }
    out
}

/// A gota em RGBA, com 4×4 amostras por pixel para a borda ficar lisa.
pub fn drop_rgba(size: u32) -> Vec<u8> {
    let mut px = vec![0u8; (size * size * 4) as usize];
    let n = 4;
    for y in 0..size {
        for x in 0..size {
            let (mut body, mut eye) = (0u32, 0u32);
            for sy in 0..n {
                for sx in 0..n {
                    // Coordenadas de 0 a 96 × 0 a 104, como o desenho da página.
                    let u = (x as f32 + (sx as f32 + 0.5) / n as f32) / size as f32 * 104.0 - 4.0;
                    let v = (y as f32 + (sy as f32 + 0.5) / n as f32) / size as f32 * 104.0;
                    let inside = {
                        let (dx, dy) = (u - 48.0, v - 72.0);
                        let round = dx * dx / (36.0 * 36.0) + dy * dy / (30.0 * 30.0) <= 1.0;
                        // A ponta: um triângulo de 18 a 60 que alarga para baixo.
                        let tip = (16.0..=60.0).contains(&v) && dx.abs() <= (v - 16.0) * 0.82;
                        round || tip
                    };
                    let in_eye = [(37.0, 72.0), (59.0, 72.0)].iter().any(|(ex, ey)| {
                        let (dx, dy) = (u - ex, v - ey);
                        dx * dx / 25.0 + dy * dy / 64.0 <= 1.0
                    });
                    if inside {
                        body += 1;
                        if in_eye && size >= 32 {
                            eye += 1;
                        }
                    }
                }
            }
            let total = (n * n) as f32;
            if body == 0 {
                continue;
            }
            let e = eye as f32 / body as f32;
            let mix = |a: f32, b: f32| (a * (1.0 - e) + b * e).round() as u8;
            let i = ((y * size + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[mix(255.0, 26.0), mix(158.0, 26.0), mix(41.0, 26.0), (body as f32 / total * 255.0).round() as u8]);
        }
    }
    px
}

/// Uma imagem do .ico em BMP de 32 bits (de baixo para cima, BGRA, com a máscara).
fn bmp_entry(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&(size as i32 * 2).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    for y in (0..size).rev() {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    let mask_row = size.div_ceil(32) * 4;
    out.extend(std::iter::repeat_n(0u8, (mask_row * size) as usize));
    out
}

/// Pasta da instalação, dentro de `%LOCALAPPDATA%\Programs`.
pub fn install_dir(local_app_data: &std::path::Path) -> std::path::PathBuf {
    local_app_data.join("Programs").join(NAME)
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        io::{Read, Write},
        os::windows::process::CommandExt,
        path::{Path, PathBuf},
        process::Command,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegSetValueExW,
    };
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, OpenMutexW, ReleaseMutex, SetEvent, WaitForSingleObject};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowW, GetClassNameW, IDOK, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_OKCANCEL, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
        SW_SHOW, ShowWindow,
    };

    const NO_WINDOW: u32 = 0x0800_0000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const DETACHED: u32 = 0x0000_0008;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn ask(text: &str, style: u32) -> i32 {
        // SAFETY: textos terminados em zero; sem janela dona.
        unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(NAME).as_ptr(), style | MB_SETFOREGROUND) }
    }

    fn env_dir(name: &str) -> Option<PathBuf> {
        std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
    }

    // MARK: Registro (só HKEY_CURRENT_USER)

    fn reg_set(key: &str, values: &[(&str, RegValue)]) -> bool {
        // SAFETY: chaves e valores terminados em zero; a chave é fechada no fim.
        unsafe {
            let mut h: HKEY = std::ptr::null_mut();
            if RegCreateKeyExW(HKEY_CURRENT_USER, wide(key).as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, std::ptr::null(), &mut h, std::ptr::null_mut()) != 0 {
                return false;
            }
            let mut ok = true;
            for (name, value) in values {
                let name = wide(name);
                let r = match value {
                    RegValue::Text(t) => {
                        let data = wide(t);
                        RegSetValueExW(h, name.as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32)
                    }
                    RegValue::Number(n) => RegSetValueExW(h, name.as_ptr(), 0, REG_DWORD, n as *const u32 as *const u8, 4),
                };
                ok &= r == 0;
            }
            RegCloseKey(h);
            ok
        }
    }

    enum RegValue {
        Text(String),
        Number(u32),
    }

    // MARK: Fechar a Oficina aberta

    /// Pede à Oficina aberta que feche (ela guarda tudo e desliga o núcleo) e
    /// espera até 12 s. `true` se não havia nenhuma ou se ela fechou.
    fn close_running() -> bool {
        // SAFETY: handles com nome, abertos só para esperar/sinalizar e fechados no fim.
        unsafe {
            let m = OpenMutexW(SYNCHRONIZE, 0, wide(r"Local\OficinaFaisca").as_ptr());
            if m.is_null() {
                return true;
            }
            let e = OpenEventW(EVENT_MODIFY_STATE, 0, wide(r"Local\OficinaFaiscaSair").as_ptr());
            if !e.is_null() {
                SetEvent(e);
                CloseHandle(e);
            }
            let r = WaitForSingleObject(m, 12_000);
            let closed = r == WAIT_OBJECT_0 || r == WAIT_ABANDONED;
            if closed {
                ReleaseMutex(m);
            }
            CloseHandle(m);
            closed
        }
    }

    /// Um `oficinad` que ficou ligado sozinho (as versões antigas não o
    /// desligavam ao sair): pede para sair com o token da pessoa.
    fn stop_core() {
        let Some(token) = env_dir("APPDATA").and_then(|d| std::fs::read_to_string(d.join("Oficina").join("token")).ok()) else { return };
        let token = token.trim();
        let send = || -> Option<()> {
            let mut s = std::net::TcpStream::connect_timeout(&"127.0.0.1:7878".parse().ok()?, Duration::from_secs(2)).ok()?;
            s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
            write!(s, "POST /v1/quit HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").ok()?;
            let _ = s.read(&mut [0u8; 64]);
            Some(())
        };
        if send().is_none() {
            return;
        }
        let until = Instant::now() + Duration::from_secs(5);
        while std::net::TcpStream::connect_timeout(&"127.0.0.1:7878".parse().unwrap(), Duration::from_millis(300)).is_ok() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn kill(exe: &str) {
        let _ = Command::new("taskkill").args(["/F", "/IM", exe]).creation_flags(NO_WINDOW).output();
    }

    /// A barra de tarefas de volta (todas): a Dock a escondia.
    fn show_taskbar() {
        unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 {
            let mut buf = [0u16; 32];
            // SAFETY: buffer com tamanho informado.
            let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
            if String::from_utf16_lossy(&buf[..n]) == "Shell_SecondaryTrayWnd" {
                unsafe { ShowWindow(h, SW_SHOW) };
            }
            1
        }
        // SAFETY: só mostra janelas do Explorer achadas pela classe.
        unsafe {
            let main = FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
            if !main.is_null() {
                ShowWindow(main, SW_SHOW);
            }
            EnumWindows(Some(each), 0);
        }
    }

    fn stop_everything() {
        if !close_running() {
            kill("Oficina.exe");
            show_taskbar();
        }
        stop_core();
        // Ainda de pé (travado ou de outra pasta): à força.
        if std::net::TcpStream::connect_timeout(&"127.0.0.1:7878".parse().unwrap(), Duration::from_millis(300)).is_ok() {
            kill("oficinad.exe");
        }
    }

    // MARK: Atalhos (pelo próprio Shell do Windows, via PowerShell)

    fn shortcuts(create: Option<(&Path, &Path, &Path)>) {
        let script = match create {
            Some(_) => {
                "$s = New-Object -ComObject WScript.Shell; foreach ($d in [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop')) { \
                 $l = $s.CreateShortcut((Join-Path $d 'Oficina.lnk')); $l.TargetPath = $env:OFICINA_EXE; $l.WorkingDirectory = $env:OFICINA_DIR; \
                 $l.IconLocation = $env:OFICINA_ICO + ',0'; $l.Description = 'A Faísca, assistente da Oficina'; $l.Save() }"
            }
            None => {
                "foreach ($d in [Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop')) { \
                 Remove-Item -LiteralPath (Join-Path $d 'Oficina.lnk') -Force -ErrorAction SilentlyContinue }"
            }
        };
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).creation_flags(NO_WINDOW);
        if let Some((exe, dir, ico)) = create {
            cmd.env("OFICINA_EXE", exe).env("OFICINA_DIR", dir).env("OFICINA_ICO", ico);
        }
        let _ = cmd.output();
    }

    // MARK: Instalar

    pub fn install(silent: bool) -> Result<(), String> {
        if payload::FILES.len() < 3 {
            return Err("Este instalador foi compilado sem os arquivos da Oficina (rode scripts/build-windows.sh).".into());
        }
        let local = env_dir("LOCALAPPDATA").ok_or("Não achei a pasta %LOCALAPPDATA%.")?;
        let dir = install_dir(&local);
        if !silent {
            let text = format!(
                "Instalar a Oficina neste computador?\n\nVai para {}\ncom atalhos no Menu Iniciar e na Área de Trabalho. Não precisa de administrador.\n\nSe a Oficina estiver aberta, ela fecha e abre de novo atualizada.",
                dir.display()
            );
            if ask(&text, MB_OKCANCEL | MB_ICONQUESTION) != IDOK {
                return Ok(());
            }
        }
        let autostart = silent || ask("Abrir a Oficina sempre que o Windows iniciar?\n\nDá para mudar depois no menu dela (botão direito na Faísca).", MB_YESNO | MB_ICONQUESTION) == IDYES;

        stop_everything();
        std::fs::create_dir_all(&dir).map_err(|e| format!("Não consegui criar {}: {e}", dir.display()))?;
        for (name, bytes) in payload::FILES {
            let path = dir.join(name);
            // O Windows pode segurar o arquivo por um instante depois que o processo fecha.
            let mut tries = 0;
            while let Err(e) = std::fs::write(&path, bytes) {
                tries += 1;
                if tries > 20 {
                    return Err(format!("Não consegui gravar {}: {e}", path.display()));
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        let ico = dir.join("Oficina.ico");
        std::fs::write(&ico, icon_ico()).map_err(|e| e.to_string())?;
        let uninstaller = dir.join("Desinstalar.exe");
        if let Ok(me) = std::env::current_exe() {
            if me != uninstaller {
                let _ = std::fs::copy(&me, &uninstaller);
            }
        }
        let exe = dir.join("Oficina.exe");
        shortcuts(Some((&exe, &dir, &ico)));

        let size_kb = payload::FILES.iter().map(|(_, b)| b.len()).sum::<usize>() as u32 / 1024 + 64;
        let version = BUILD.map(|b| format!("build {b}")).unwrap_or_else(|| "desenvolvimento".into());
        reg_set(
            UNINSTALL_KEY,
            &[
                ("DisplayName", RegValue::Text("Oficina".into())),
                ("DisplayVersion", RegValue::Text(version)),
                ("Publisher", RegValue::Text("Oficina (código aberto)".into())),
                ("DisplayIcon", RegValue::Text(ico.display().to_string())),
                ("InstallLocation", RegValue::Text(dir.display().to_string())),
                ("UninstallString", RegValue::Text(format!("\"{}\" --desinstalar", uninstaller.display()))),
                ("QuietUninstallString", RegValue::Text(format!("\"{}\" --desinstalar --silencioso", uninstaller.display()))),
                ("URLInfoAbout", RegValue::Text("https://github.com/AlanEdward19/oficina".into())),
                ("EstimatedSize", RegValue::Number(size_kb)),
                ("NoModify", RegValue::Number(1)),
                ("NoRepair", RegValue::Number(1)),
            ],
        );
        set_autostart(&exe, autostart);

        if !silent {
            let _ = Command::new(&exe).current_dir(&dir).creation_flags(DETACHED).spawn();
            ask(
                "Pronto! A Faísca já está aqui.\n\n• Clique nela para conversar.\n• Botão direito na Faísca, na Dock ou no ícone da bandeja (perto do relógio) › Sair da Oficina, para desligar.\n• Para desinstalar: Configurações › Aplicativos › Aplicativos instalados › Oficina.",
                MB_OK | MB_ICONINFORMATION,
            );
        }
        Ok(())
    }

    fn set_autostart(exe: &Path, on: bool) {
        if on {
            reg_set(RUN_KEY, &[(NAME, RegValue::Text(format!("\"{}\"", exe.display())))]);
        } else {
            // SAFETY: nomes terminados em zero.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(NAME).as_ptr()) };
        }
    }

    // MARK: Desinstalar

    pub fn uninstall(silent: bool) -> Result<(), String> {
        let local = env_dir("LOCALAPPDATA").ok_or("Não achei a pasta %LOCALAPPDATA%.")?;
        let dir = install_dir(&local);
        if !silent && ask("Desinstalar a Oficina deste computador?", MB_OKCANCEL | MB_ICONQUESTION) != IDOK {
            return Ok(());
        }
        let data = env_dir("APPDATA").map(|d| d.join("Oficina"));
        let wipe = !silent
            && data.as_ref().is_some_and(|d| d.exists())
            && ask(
                "Apagar também as conversas, a memória da Faísca e os ajustes da Dock?\n\nSe escolher Não, eles ficam guardados para quando instalar de novo.",
                MB_YESNO | MB_ICONQUESTION,
            ) == IDYES;

        stop_everything();
        show_taskbar();
        shortcuts(None);
        set_autostart(Path::new(""), false);
        // SAFETY: chave terminada em zero, só dentro de HKEY_CURRENT_USER.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(UNINSTALL_KEY).as_ptr()) };
        if wipe {
            if let Some(d) = &data {
                let _ = std::fs::remove_dir_all(d);
            }
            if let Some(w) = env_dir("LOCALAPPDATA").map(|l| l.join("Oficina")) {
                let _ = std::fs::remove_dir_all(w);
            }
        }
        for (name, _) in payload::FILES {
            let _ = std::fs::remove_file(dir.join(name));
        }
        let _ = std::fs::remove_file(dir.join("Oficina.ico"));
        // Este programa pode ser o Desinstalar.exe da própria pasta: quem a apaga é
        // um cmd que espera ele fechar.
        let quoted = format!("\"{}\"", dir.display());
        let _ = Command::new("cmd.exe")
            .raw_arg(format!("/c ping 127.0.0.1 -n 3 >nul & rmdir /s /q {quoted}"))
            .creation_flags(NO_WINDOW | DETACHED)
            .spawn();
        if !silent {
            ask("A Oficina foi desinstalada.", MB_OK | MB_ICONINFORMATION);
        }
        Ok(())
    }

    pub fn fail(msg: &str) {
        ask(msg, MB_OK | MB_ICONERROR);
    }
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x.eq_ignore_ascii_case(a) || x.eq_ignore_ascii_case(&format!("/{}", a.trim_start_matches('-'))));
    let silent = has("--silencioso") || args.iter().any(|a| a == "/S");
    let result = if has("--desinstalar") { win::uninstall(silent) } else { win::install(silent) };
    if let Err(e) = result {
        if !silent {
            win::fail(&e);
        }
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("O instalador da Oficina é só para Windows.");
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icone_tem_quatro_tamanhos() {
        let ico = icon_ico();
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 4);
        // A última imagem termina no fim do arquivo.
        let e = 6 + 16 * 3;
        let size = u32::from_le_bytes(ico[e + 8..e + 12].try_into().unwrap()) as usize;
        let off = u32::from_le_bytes(ico[e + 12..e + 16].try_into().unwrap()) as usize;
        assert_eq!(off + size, ico.len());
    }

    #[test]
    fn gota_laranja_no_meio_e_transparente_no_canto() {
        let s = 64;
        let px = drop_rgba(s);
        let at = |x: u32, y: u32| &px[((y * s + x) * 4) as usize..((y * s + x) * 4 + 4) as usize];
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(32, 56), &[255, 158, 41, 255]);
        // Olho escuro.
        assert!(at(25, 44)[0] < 100);
    }

    #[test]
    fn pasta_da_instalacao() {
        let d = install_dir(std::path::Path::new(r"C:\Users\x\AppData\Local"));
        assert!(d.ends_with(r"Programs\Oficina") || d.ends_with("Programs/Oficina"));
    }
}
