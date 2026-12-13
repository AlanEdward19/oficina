//! O que está tocando (título, artista e capa), para o widget de mídia da
//! Dock. No Windows, quem sabe é a sessão de mídia do sistema (a mesma do
//! painel de volume); lemos com um PowerShell que já vem no Windows, sem
//! biblioteca nova. Só roda enquanto o widget está na Dock, e o que ele lê
//! fica na Dock: não vai para a Faísca nem para lugar nenhum.

use serde_json::Value;

/// Capa maior que isso não vem (em base64).
const MAX_ART: usize = 600_000;

/// O script fica de olho na sessão atual e escreve uma linha JSON quando ela
/// muda. Sai sozinho quando a Oficina (`$parent`) fecha.
#[cfg_attr(not(windows), allow(dead_code))]
const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Await($op, [Type]$t) { $task = $asTask.MakeGenericMethod($t).Invoke($null, @($op)); [void]$task.Wait(5000); $task.Result }
[void][Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
[void][Windows.Storage.Streams.DataReader, Windows.Storage.Streams, ContentType = WindowsRuntime]
$mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
$last = $null
while ($true) {
  if (-not (Get-Process -Id $parent -ErrorAction SilentlyContinue)) { exit }
  $out = @{ title = ''; artist = ''; playing = $false; art = '' }
  $s = $mgr.GetCurrentSession()
  if ($s) {
    $p = Await ($s.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
    $out.title = [string]$p.Title
    $out.artist = [string]$p.Artist
    $out.playing = ($s.GetPlaybackInfo().PlaybackStatus -eq 'Playing')
    $key = "$($out.title)|$($out.artist)"
    if ($p.Thumbnail -and $key -ne $artKey) {
      $artKey = $key
      $art = ''
      $st = Await ($p.Thumbnail.OpenReadAsync()) ([Windows.Storage.Streams.IRandomAccessStreamWithContentType])
      if ($st -and $st.Size -gt 0 -and $st.Size -lt 400000) {
        $r = [Windows.Storage.Streams.DataReader]::new($st)
        $n = Await ($r.LoadAsync([uint32]$st.Size)) ([uint32])
        $b = New-Object byte[] $n
        $r.ReadBytes($b)
        $art = 'data:' + $st.ContentType + ';base64,' + [Convert]::ToBase64String($b)
      }
    }
    if ($p.Thumbnail) { $out.art = $art }
  }
  # Compara uma chave pequena; o JSON (com a capa) só é montado quando algo muda.
  $now = "$($out.title)|$($out.artist)|$($out.playing)|$($out.art.Length)"
  if ($now -ne $last) {
    $last = $now
    $line = $out | ConvertTo-Json -Compress
    try { [Console]::Out.WriteLine($line); [Console]::Out.Flush() } catch { exit }
  }
  # Tocando, confere a cada 1,5 s; parado ou sem nada, a cada 5 s.
  if ($out.playing) { Start-Sleep -Milliseconds 1500 } else { Start-Sleep -Milliseconds 5000 }
}
"#;

/// Confere e limpa uma linha do script: só os campos esperados, com limite
/// de tamanho, e a capa só se for imagem em base64.
pub fn parse(line: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(line.trim().trim_start_matches('\u{feff}')).ok()?;
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").chars().take(200).collect::<String>();
    let art = v.get("art").and_then(|x| x.as_str()).unwrap_or("");
    let art = if art.len() <= MAX_ART && art.starts_with("data:image/") && art.contains(";base64,") { art } else { "" };
    Some(serde_json::json!({
        "title": text("title"),
        "artist": text("artist"),
        "playing": v.get("playing").and_then(|x| x.as_bool()).unwrap_or(false),
        "art": art,
    }))
}

/// O widget de mídia está na Dock (sozinho ou numa pilha)?
pub fn wanted(look: &Value) -> bool {
    look.get("widgets").and_then(|w| w.as_array()).is_some_and(|ws| {
        ws.iter().any(|w| w.as_str() == Some("midia") || w.as_array().is_some_and(|s| s.iter().any(|x| x.as_str() == Some("midia"))))
    })
}

/// Começa a olhar a mídia; cada mudança vira uma chamada de `send` com o JSON
/// já conferido. Devolve o processo, para parar quando o widget sair.
#[cfg(windows)]
pub fn watch(send: impl Fn(String) + Send + 'static) -> Option<std::process::Child> {
    use std::io::BufRead;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = format!("$parent = {}\n{}", std::process::id(), SCRIPT);
    // -EncodedCommand: o script inteiro de uma vez, em UTF-16 e base64.
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut child = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &crate::dock::base64(&utf16)])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(v) = parse(&line) {
                send(v.to_string());
            }
        }
    });
    Some(child)
}

#[cfg(not(windows))]
pub fn watch(_send: impl Fn(String) + Send + 'static) -> Option<std::process::Child> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_do_script() {
        let v = parse(r#"{"title":"Águas de Março","artist":"Elis","playing":true,"art":"data:image/jpeg;base64,AAAA"}"#).unwrap();
        assert_eq!(v["title"], "Águas de Março");
        assert_eq!(v["playing"], true);
        assert_eq!(v["art"], "data:image/jpeg;base64,AAAA");
        // Capa que não é imagem não passa.
        let v = parse(r#"{"title":"x","art":"javascript:alert(1)"}"#).unwrap();
        assert_eq!(v["art"], "");
        assert!(parse("não é json").is_none());
    }

    #[test]
    fn widget_de_midia_na_dock() {
        assert!(wanted(&serde_json::json!({"widgets": ["relogio", "midia"]})));
        assert!(wanted(&serde_json::json!({"widgets": [["clima", "midia"]]})));
        assert!(!wanted(&serde_json::json!({"widgets": ["relogio"]})));
        assert!(!wanted(&serde_json::json!({})));
    }
}
