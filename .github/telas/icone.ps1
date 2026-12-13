# Um ícone de teste na bandeja do Windows: uma bolinha de cor pura (fácil de
# achar no print) que anota cada clique num arquivo.
# Uso: icone.ps1 <nome> <cor html> <arquivo de registro>
param([string]$Name, [string]$Color, [string]$Log)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$bmp = New-Object System.Drawing.Bitmap 32, 32
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = "AntiAlias"
$g.FillEllipse((New-Object System.Drawing.SolidBrush ([System.Drawing.ColorTranslator]::FromHtml($Color))), 1, 1, 30, 30)
$g.Dispose()

$menu = New-Object System.Windows.Forms.ContextMenuStrip
$menu.Items.Add("Menu de $Name") | Out-Null
$menu.Items.Add("Sair") | Out-Null

$icon = New-Object System.Windows.Forms.NotifyIcon
$icon.Icon = [System.Drawing.Icon]::FromHandle($bmp.GetHicon())
$icon.Text = "Teste $Name"
$icon.ContextMenuStrip = $menu
$icon.add_MouseClick({ param($s, $e) Add-Content $Log "$Name clique $($e.Button)" })
$icon.add_MouseDoubleClick({ param($s, $e) Add-Content $Log "$Name duplo $($e.Button)" })
$icon.Visible = $true
Add-Content $Log "$Name criado"
[System.Windows.Forms.Application]::Run()
