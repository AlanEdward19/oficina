# Abre a Oficina num Windows de verdade (o runner do GitHub), tira prints da Dock,
# passa o mouse pelos ícones para ver a prévia das janelas e mede CPU e memória parada.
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
Get-Process -Name oficinad, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-ChildItem "$env:APPDATA/Oficina" -ErrorAction SilentlyContinue | Select-Object Name, Length | Out-String | Add-Content "$Out/relatorio.txt"
