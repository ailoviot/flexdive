# Quita flexDive de este usuario. Lo llama Windows desde Aplicaciones. Solo borra lo que puso el instalador (archivos.txt).
# -Quiet: sin preguntas; conserva tu configuracion.
param([switch]$Quiet)
$ErrorActionPreference = 'Stop'
$dir = $PSScriptRoot
$list = Join-Path $dir 'archivos.txt'
if (-not (Test-Path -LiteralPath $list)) { throw "flexDive: $list" }
Set-Location $env:TEMP
$es = (Get-UICulture).TwoLetterISOLanguageName -eq 'es'
function T($a, $b) { if ($es) { [regex]::Unescape($a) } else { $b } }
$data = $false
if (-not $Quiet) {
    Add-Type -AssemblyName System.Windows.Forms
    $box = [System.Windows.Forms.MessageBox]
    if ($box::Show((T '\u00bfQuitar flexDive?' 'Remove flexDive?'), 'flexDive', 'YesNo', 'Question') -ne 'Yes') { return }
    $data = $box::Show((T '\u00bfBorrar tambi\u00e9n tu configuraci\u00f3n y lo que aprendi\u00f3?' 'Also delete your settings and what it learned?'), 'flexDive', 'YesNo', 'Question', 'Button2') -eq 'Yes'
}
Get-Process | Where-Object { $_.Path -and (Split-Path $_.Path) -eq $dir } | Stop-Process -Force
Start-Sleep -Seconds 1
foreach ($f in Get-Content -LiteralPath $list) { Remove-Item -LiteralPath (Join-Path $dir $f) -Force -ErrorAction SilentlyContinue }
# Los oidos bajados son del programa, no de la persona.
Remove-Item -LiteralPath (Join-Path $dir 'datos\voz') -Recurse -Force -ErrorAction SilentlyContinue
if ($data) { Remove-Item -LiteralPath (Join-Path $dir 'datos') -Recurse -Force -ErrorAction SilentlyContinue }
foreach ($d in 'licencias', 'datos', '') {
    $p = if ($d) { Join-Path $dir $d } else { $dir }
    if ((Test-Path -LiteralPath $p) -and -not (Get-ChildItem -LiteralPath $p -Force | Select-Object -First 1)) { Remove-Item -LiteralPath $p -Force }
}
foreach ($d in 'Programs', 'Desktop') {
    $link = Join-Path ([Environment]::GetFolderPath($d)) 'flexDive.lnk'
    if (Test-Path -LiteralPath $link) { Remove-Item -LiteralPath $link -Force }
}
Remove-Item -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B0B0E0C-6C1B-4E57-9B0E-5B8C1D0A7C11}_is1' -Recurse -Force -ErrorAction SilentlyContinue
