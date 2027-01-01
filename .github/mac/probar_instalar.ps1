# install.ps1 en un Windows limpio: instala, abre, se quita, y Defender revisa las dos descargas. Solo en GitHub.
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'solo en GitHub' }
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$p = "$PWD\publicado"; mkdir $p, x | Out-Null
foreach ($a in 'flexDive-Windows-actualizacion.tar.gz', 'flexDive-Linux.tar.xz', 'flexDive-Windows.exe') { Invoke-WebRequest "$env:DE/$a" -UseBasicParsing -OutFile $a }
tar -xzf flexDive-Windows-actualizacion.tar.gz -C x
& 'C:\Program Files\7-Zip\7z.exe' x flexDive-Linux.tar.xz -y | Out-Null; & 'C:\Program Files\7-Zip\7z.exe' x flexDive-Linux.tar 'flexDive\datos' -y | Out-Null
python -X utf8 instalador/paquete.py x flexDive/datos/voz 9.9.9 "$p\flexDive-Windows.zip"; python -X utf8 instalador/paquete.py sumas $p
$srv = Start-Process python "-m http.server 8767 --bind 127.0.0.1 --directory `"$p`"" -PassThru -WindowStyle Hidden; Start-Sleep 2
$env:FLEXDIVE_FROM = 'http://127.0.0.1:8767'; $guion = Get-Content install.ps1 -Raw
Push-Location C:\; Invoke-Expression $guion; Pop-Location
$d = "$env:LOCALAPPDATA\Programs\flexDive"; $k = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B0B0E0C-6C1B-4E57-9B0E-5B8C1D0A7C11}_is1'
Get-ItemProperty $k | Format-List Display*, *Location, Quiet*
Start-Sleep 12; $v = Get-Process flexdive; "abierto: $($v.Path)"
try { Get-Content install.ps1 -Raw | Invoke-Expression; $mal = 1 } catch { "abierto, no pisa: $_" }; if ($mal) { throw 'instalo encima estando abierto' }
"== Defender"; $mp = 'C:\Program Files\Windows Defender\MpCmdRun.exe'
& $mp -SignatureUpdate | Select-Object -Last 2
foreach ($f in $d, "$p\flexDive-Windows.zip", "$PWD\flexDive-Windows.exe") { $f; & $mp -Scan -ScanType 3 -File $f -DisableRemediation | Select-Object -Last 6; "codigo $LASTEXITCODE" }
"== quitar"; $q = (Get-ItemProperty $k).QuietUninstallString; cmd /c $q
if ((Test-Path "$d\flexdive.exe") -or (Test-Path $k)) { throw 'no se quito' }; "queda: $(Get-ChildItem $d -Recurse -File -ErrorAction SilentlyContinue | % Name)"
Stop-Process $srv -Force; 'TODO BIEN'; exit 0
