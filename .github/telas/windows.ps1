# Abre a Oficina num Windows de verdade (o runner do GitHub), tira prints da Dock,
# passa o mouse pelos ícones para ver a prévia das janelas, mede CPU e memória parada
# e testa a bandeja do Windows dentro da Dock.
# Uso: windows.ps1 <pasta com Oficina.exe> <pasta de saída>
param([string]$App, [string]$Out)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force -Path $Out | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
}
"@
[W]::SetProcessDPIAware() | Out-Null
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
"tela: $($screen.Width)x$($screen.Height)" | Tee-Object -Append "$Out/relatorio.txt"

function Shot([string]$name) {
  $bmp = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
  $bmp.Save("$Out/$name.png", [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}

function Usage([string]$label, [int]$secs) {
  $names = "Oficina", "oficinad", "msedgewebview2"
  $a = @{}; Get-Process -Name $names -ErrorAction SilentlyContinue | ForEach-Object { $a[$_.Id] = $_.TotalProcessorTime.TotalSeconds }
  Start-Sleep -Seconds $secs
  $cores = [Environment]::ProcessorCount
  "== $label ($secs s, $cores núcleos; % de um núcleo) ==" | Tee-Object -Append "$Out/relatorio.txt"
  $total = 0.0; $mem = 0.0
  Get-Process -Name $names -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object {
    $before = if ($a.ContainsKey($_.Id)) { $a[$_.Id] } else { 0 }
    $pct = 100 * ($_.TotalProcessorTime.TotalSeconds - $before) / $secs
    $mb = $_.PrivateMemorySize64 / 1MB
    $total += $pct; $mem += $mb
    ("{0,7:N2}%  {1,7:N0} MB  {2} ({3})" -f $pct, $mb, $_.Name, $_.Id) | Tee-Object -Append "$Out/relatorio.txt"
  }
  ("{0,7:N2}%  {1,7:N0} MB  total" -f $total, $mem) | Tee-Object -Append "$Out/relatorio.txt"
}

# Umas janelas abertas, para a Dock ter o que mostrar depois do separador.
Start-Process notepad.exe
Start-Process explorer.exe "C:\Windows"
Start-Sleep -Seconds 3

$p = Start-Process -FilePath "$App/Oficina.exe" -WorkingDirectory $App -PassThru `
  -RedirectStandardError "$Out/oficina-erros.txt" -RedirectStandardOutput "$Out/oficina-saida.txt"
Start-Sleep -Seconds 25
if ($p.HasExited) { "A Oficina fechou sozinha (código $($p.ExitCode))" | Tee-Object -Append "$Out/relatorio.txt" }
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null
Start-Sleep -Seconds 2
Shot "01-dock"

# Passa o mouse pela barra, da esquerda para a direita: onde houver um app aberto,
# a prévia das janelas aparece por cima.
$y = $screen.Height - 36
$i = 0
for ($x = [int]($screen.Width * 0.12); $x -le [int]($screen.Width * 0.88); $x += 44) {
  [W]::SetCursorPos($x, $y) | Out-Null
  Start-Sleep -Milliseconds 1400
  Shot ("02-mouse-{0:D2}-x{1}" -f $i, $x)
  $i++
}
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null

# CPU e memória com tudo parado.
Start-Sleep -Seconds 20
Usage "parada, Dock visível" 60

Shot "03-fim"
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3
# Esta é a build 0: meio minuto depois de abrir, o app acha a release mais nova e a Faísca avisa.
$nova = Select-String -Path "$Out/oficina-erros.txt" -Pattern "build nova" -ErrorAction SilentlyContinue | Select-Object -First 1
$(if ($nova) { $nova.Line } else { "aviso de build nova: não apareceu" }) | Tee-Object -Append "$Out/relatorio.txt"

# ---- Bandeja: os ícones da bandeja do Windows dentro da Dock ----
# Liga o widget Bandeja na Dock salva.
$cfg = "$env:APPDATA/Oficina/dock.json"
$widgets = @("iniciar", "relogio", "bandeja", "lixeira")
if (Test-Path $cfg) {
  $d = Get-Content -Raw $cfg | ConvertFrom-Json
  if ($null -eq $d.look) { $d | Add-Member -Force look ([pscustomobject]@{ widgets = $widgets }) }
  else { $d.look | Add-Member -Force widgets $widgets }
  $d | ConvertTo-Json -Depth 30 | Set-Content -Encoding UTF8 $cfg
  "dock.json: widget Bandeja ligado" | Tee-Object -Append "$Out/relatorio.txt"
} else { "dock.json não existe; a Dock não salvou nada" | Tee-Object -Append "$Out/relatorio.txt" }

$log = "$Out/cliques.txt"
$icons = @()
function Icon([string]$name, [string]$color) {
  $script:icons += Start-Process powershell.exe -PassThru -WindowStyle Hidden -ArgumentList "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "$PSScriptRoot/icone.ps1", $name, $color, $log
}
# Um ícone antes da Oficina (ela pede de novo a todos ao abrir) e outro depois.
Icon "A" "#FF00FF"
Start-Sleep -Seconds 6
$p = Start-Process -FilePath "$App/Oficina.exe" -WorkingDirectory $App -PassThru `
  -RedirectStandardError "$Out/oficina-erros-2.txt" -RedirectStandardOutput "$Out/oficina-saida-2.txt"
Start-Sleep -Seconds 25
Icon "B" "#00FFFF"
Start-Sleep -Seconds 8
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null
Start-Sleep -Seconds 2
Shot "04-bandeja"

# Acha uma cor pura na faixa de baixo da tela (onde fica a Dock).
function Find([int]$r, [int]$g, [int]$b) {
  $bmp = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
  $gr = [System.Drawing.Graphics]::FromImage($bmp)
  $gr.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
  $sx = 0; $sy = 0; $n = 0
  for ($y = $screen.Height - 200; $y -lt $screen.Height; $y += 2) {
    for ($x = 0; $x -lt $screen.Width; $x += 2) {
      $c = $bmp.GetPixel($x, $y)
      if ([Math]::Abs($c.R - $r) -lt 50 -and [Math]::Abs($c.G - $g) -lt 50 -and [Math]::Abs($c.B - $b) -lt 50) { $sx += $x; $sy += $y; $n++ }
    }
  }
  $gr.Dispose(); $bmp.Dispose()
  if ($n -lt 4) { return $null }
  return @([int]($sx / $n), [int]($sy / $n))
}
function Click([string]$button) {
  $down, $up = if ($button -eq "r") { 0x8, 0x10 } else { 0x2, 0x4 }
  [W]::mouse_event($down, 0, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
  [W]::mouse_event($up, 0, 0, 0, [IntPtr]::Zero)
}
function Key([byte]$k) {
  [W]::keybd_event($k, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 60
  [W]::keybd_event($k, 0, 2, [IntPtr]::Zero)
}

foreach ($t in @(@("A", 255, 0, 255), @("B", 0, 255, 255))) {
  $at = Find $t[1] $t[2] $t[3]
  if ($null -eq $at) { "ícone $($t[0]): não está na Dock" | Tee-Object -Append "$Out/relatorio.txt"; continue }
  "ícone $($t[0]): na Dock em $($at[0]),$($at[1])" | Tee-Object -Append "$Out/relatorio.txt"
  # O mouse em cima amplia o widget: procura de novo antes de clicar.
  [W]::SetCursorPos($at[0], $at[1]) | Out-Null; Start-Sleep -Milliseconds 900
  $at2 = Find $t[1] $t[2] $t[3]; if ($null -ne $at2) { $at = $at2 }
  [W]::SetCursorPos($at[0], $at[1]) | Out-Null; Start-Sleep -Milliseconds 900
  Shot "05-dica-$($t[0])"
  Click "l"; Start-Sleep -Seconds 2
  Click "r"; Start-Sleep -Seconds 2
  Shot "06-menu-$($t[0])"
  Key 0x1B; Start-Sleep -Seconds 1
}
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null
Start-Sleep -Seconds 3
"== cliques que os ícones receberam ==" | Tee-Object -Append "$Out/relatorio.txt"
Get-Content $log -ErrorAction SilentlyContinue | Tee-Object -Append "$Out/relatorio.txt"

Usage "parada, com a bandeja na Dock" 60

# O menu Iniciar continua abrindo com a Oficina no lugar da bandeja?
Key 0x5B; Start-Sleep -Seconds 3
Shot "07-iniciar"
Key 0x1B; Start-Sleep -Seconds 2

Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3
# Sem a Oficina, a barra do Windows volta com os ícones de teste nela.
[W]::ShowWindow([W]::FindWindow("Shell_TrayWnd", $null), 5) | Out-Null
Start-Sleep -Seconds 2
Shot "08-barra-windows"
# A bandeja escondida (o "^"): Win+B foca a bandeja e Enter abre.
[W]::keybd_event(0x5B, 0, 0, [IntPtr]::Zero); Key 0x42; [W]::keybd_event(0x5B, 0, 2, [IntPtr]::Zero)
Start-Sleep -Milliseconds 600; Key 0x0D; Start-Sleep -Seconds 2
Shot "09-bandeja-windows"
Key 0x1B
$icons | ForEach-Object { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue }
Get-Process -Name oficinad, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# ---- Widgets novos: temporizador, contagem, rede (com tráfego), captura, favoritos e coleção ----
if (Test-Path $cfg) {
  $d = Get-Content -Raw $cfg | ConvertFrom-Json
  $first = @($d.envs[0].apps | Select-Object -First 4 | ForEach-Object { [pscustomobject]@{ name = $_.name; path = $_.path } })
  $extra = [ordered]@{
    widgets = @("relogio", "temporizador", "contagem", "rede", "captura", "favoritos", "colecao", "lixeira"); theme = "meia-noite"
    countdown = [pscustomobject]@{ t = "Férias"; date = (Get-Date).AddDays(28).ToString("yyyy-MM-dd") }
    bookmarks = @([pscustomobject]@{ t = "GitHub"; url = "https://github.com" }); collection = $first
  }
  foreach ($k in $extra.Keys) { $d.look | Add-Member -Force $k $extra[$k] }
  $d | ConvertTo-Json -Depth 30 | Set-Content -Encoding UTF8 $cfg
}
$p = Start-Process -FilePath "$App/Oficina.exe" -WorkingDirectory $App -PassThru `
  -RedirectStandardError "$Out/oficina-erros-3.txt" -RedirectStandardOutput "$Out/oficina-saida-3.txt"
Start-Sleep -Seconds 20
# Tráfego de verdade para o widget Rede mostrar.
$job = Start-Job { 1..3 | ForEach-Object { try { Invoke-WebRequest -UseBasicParsing -Uri "https://www.microsoft.com/" -OutFile "$env:TEMP/rede.bin" } catch {} } }
Start-Sleep -Seconds 8
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null
Start-Sleep -Seconds 2
Shot "10-widgets-novos"
Wait-Job $job -Timeout 30 | Out-Null
Usage "parada, com os widgets novos (Rede medindo)" 60
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Get-Process -Name oficinad, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-ChildItem "$env:APPDATA/Oficina" -ErrorAction SilentlyContinue | Select-Object Name, Length | Out-String | Add-Content "$Out/relatorio.txt"

# ---- Mascote: com o processador ocupado ele sai passeando pela barra ----
if (Test-Path $cfg) {
  $d = Get-Content -Raw $cfg | ConvertFrom-Json
  $d.look | Add-Member -Force widgets @("iniciar", "relogio", "sistema", "lixeira")
  $d.look | Add-Member -Force theme "vidro"
  $d.look | Add-Member -Force pet ([pscustomobject]@{ kind = "raposa"; coat = 0; size = 1.35; follows = "cpu" })
  $d | ConvertTo-Json -Depth 30 | Set-Content -Encoding UTF8 $cfg
}
$load = 1..2 | ForEach-Object { Start-Job { $end = (Get-Date).AddSeconds(150); while ((Get-Date) -lt $end) { [math]::Sqrt(7) | Out-Null } } }
$p = Start-Process -FilePath "$App/Oficina.exe" -WorkingDirectory $App -PassThru `
  -RedirectStandardError "$Out/oficina-erros-4.txt" -RedirectStandardOutput "$Out/oficina-saida-4.txt"
Start-Sleep -Seconds 25
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null
Start-Sleep -Seconds 2
Shot "11-mascote"
Usage "com o mascote passeando (processador ocupado por outro programa)" 60
Stop-Job $load -ErrorAction SilentlyContinue; Remove-Job $load -Force -ErrorAction SilentlyContinue
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Get-Process -Name oficinad, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# ---- Tema Juízo Final: as faíscas sobem uns segundos a cada 90 s ----
if (Test-Path $cfg) {
  $d = Get-Content -Raw $cfg | ConvertFrom-Json
  $d.look | Add-Member -Force widgets @("iniciar", "relogio", "clima", "downloads", "lixeira")
  $d.look | Add-Member -Force theme "juizo-final"
  $d.look.PSObject.Properties.Remove('pet')
  $d | ConvertTo-Json -Depth 30 | Set-Content -Encoding UTF8 $cfg
}
$p = Start-Process -FilePath "$App/Oficina.exe" -WorkingDirectory $App -PassThru `
  -RedirectStandardError "$Out/oficina-erros-5.txt" -RedirectStandardOutput "$Out/oficina-saida-5.txt"
Start-Sleep -Seconds 20
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null
Start-Sleep -Seconds 2
Shot "12-juizo-final"
Usage "tema Juízo Final (pega uma subida das faíscas)" 95
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Get-Process -Name oficinad, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

# ---- Abertura e Dock escondida: o que a pessoa sente ao ligar e o que a Oficina gasta sem ser vista ----
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class Janela {
  public delegate bool EP(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EP f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static bool Visivel(uint pid, string titulo) {
    bool achou = false;
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { var s = new StringBuilder(128); GetWindowText(h, s, 128); if (s.ToString() == titulo) achou = true; } return true; }, IntPtr.Zero);
    return achou;
  }
  public static uint Dono(uint pid, string titulo) {
    uint t = 0;
    EnumWindows((h, l) => { uint p; uint th = GetWindowThreadProcessId(h, out p); if (p == pid) { var s = new StringBuilder(128); GetWindowText(h, s, 128); if (s.ToString() == titulo) t = th; } return true; }, IntPtr.Zero);
    return t;
  }
}
"@
function Edit-Dock([scriptblock]$change) {
  if (-not (Test-Path $cfg)) { return }
  $d = Get-Content -Raw $cfg | ConvertFrom-Json
  & $change $d
  $d | ConvertTo-Json -Depth 30 | Set-Content -Encoding UTF8 $cfg
}
Edit-Dock { param($d) $d.look | Add-Member -Force widgets @("iniciar", "relogio", "sistema", "ajustes", "lixeira"); $d.look | Add-Member -Force theme "vidro"; $d | Add-Member -Force autohide $false }
# Três aberturas com tudo já salvo (ícones em disco): do processo até a janela da Dock à vista.
foreach ($i in 1..3) {
  $t = [Diagnostics.Stopwatch]::StartNew()
  $p = Start-Process -FilePath "$App/Oficina.exe" -WorkingDirectory $App -PassThru
  $ms = 0
  while ($t.ElapsedMilliseconds -lt 30000) { if ([Janela]::Visivel([uint32]$p.Id, "Dock da Faísca")) { $ms = $t.ElapsedMilliseconds; break }; Start-Sleep -Milliseconds 10 }
  "abertura $($i): Dock à vista em $ms ms" | Tee-Object -Append "$Out/relatorio.txt"
  Start-Sleep -Seconds 8
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  Get-Process -Name oficinad, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 3
}

# Auto-ocultar ligado e o mouse longe: a Dock some e a página fica suspensa.
Edit-Dock { param($d) $d | Add-Member -Force autohide $true }
$p = Start-Process -FilePath "$App/Oficina.exe" -WorkingDirectory $App -PassThru `
  -RedirectStandardError "$Out/oficina-erros-6.txt" -RedirectStandardOutput "$Out/oficina-saida-6.txt"
Start-Sleep -Seconds 20
[W]::SetCursorPos([int]($screen.Width / 2), 200) | Out-Null
Start-Sleep -Seconds 15
Shot "13-dock-escondida"
# Por thread do app, para saber quem acorda: a principal é a dona das janelas.
$main = [Janela]::Dono([uint32]$p.Id, "Dock da Faísca")
$th = @{}; foreach ($x in (Get-Process -Id $p.Id).Threads) { try { $th[$x.Id] = $x.TotalProcessorTime.TotalMilliseconds } catch {} }
Usage "parada, Dock escondida (auto-ocultar)" 120
"-- threads do app nesses 120 s (ms de processador) --" | Tee-Object -Append "$Out/relatorio.txt"
(Get-Process -Id $p.Id).Threads | ForEach-Object { try { [pscustomobject]@{ id = $_.Id; ms = [math]::Round($_.TotalProcessorTime.TotalMilliseconds - $th[$_.Id]); quem = $(if ($_.Id -eq $main) { "principal" } else { "$($_.WaitReason)" }) } } catch {} } |
  Where-Object ms -gt 0 | Sort-Object ms -Descending | ForEach-Object { "{0,7} ms  {1} ({2})" -f $_.ms, $_.quem, $_.id } | Tee-Object -Append "$Out/relatorio.txt"
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Get-Process -Name oficinad, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
