# Installs flexDive for the current user, without administrator rights. It only asks whether you
# want a desktop shortcut, and does not wait for an answer when no person is at the terminal.
#   irm https://raw.githubusercontent.com/ailoviot/flexdive/main/install.ps1 | iex
# Optional, before running it:
#   $env:FLEXDIVE_DIR = 'D:\flexDive'    another folder
#   $env:FLEXDIVE_DESKTOP = '1'          desktop shortcut without asking ('0': no shortcut)
#   $env:FLEXDIVE_NO_OPEN = '1'          do not open it when done
# It never touches your antivirus: if the antivirus blocks a file, the installation stops and says so.
# ASCII only: Windows PowerShell 5.1 misreads accents in files without a BOM.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $es = (Get-UICulture).TwoLetterISOLanguageName -eq 'es'
    function T($a, $b) { if ($es) { [regex]::Unescape($a) } else { $b } }
    function Say($a, $b) { Write-Host (T $a $b) }

    $from = if ($env:FLEXDIVE_FROM) { $env:FLEXDIVE_FROM } else { 'https://github.com/ailoviot/flexdive/releases/latest/download' }
    $name = 'flexDive-Windows.zip'
    # The same key as the .exe installer, so either one can update or replace the other.
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6B0B0E0C-6C1B-4E57-9B0E-5B8C1D0A7C11}_is1'

    if (-not [Environment]::Is64BitOperatingSystem -or [Environment]::OSVersion.Version.Build -lt 17763) {
        throw (T 'flexDive necesita Windows 10 (1809) o m\u00e1s nuevo, de 64 bits.' 'flexDive needs 64-bit Windows 10 (1809) or newer.')
    }
    $cpu = Add-Type -PassThru -Namespace FlexDive -Name Cpu -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool IsProcessorFeaturePresent(uint f);'
    if (-not $cpu::IsProcessorFeaturePresent(40)) {
        throw (T 'flexDive necesita un procesador con AVX2 (Intel desde 2013, AMD desde 2015).' 'flexDive needs a processor with AVX2 (Intel since 2013, AMD since 2015).')
    }

    $old = Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue
    $dir = if ($env:FLEXDIVE_DIR) { $env:FLEXDIVE_DIR }
           elseif ($old.InstallLocation -and (Test-Path -LiteralPath (Join-Path $old.InstallLocation 'flexdive.exe'))) { $old.InstallLocation }
           else { Join-Path $env:LOCALAPPDATA 'Programs\flexDive' }
    if ($dir -notmatch '^[A-Za-z]:\\.') { throw (T "Escribe la carpeta completa, por ejemplo D:\\flexDive" 'Use a full folder path, for example D:\flexDive') }
    $dir = [IO.Path]::GetFullPath($dir).TrimEnd('\')
    $exe = Join-Path $dir 'flexdive.exe'
    if ((Test-Path -LiteralPath $dir) -and -not (Test-Path -LiteralPath $exe) -and -not (Test-Path -LiteralPath (Join-Path $dir 'datos')) -and (Get-ChildItem -LiteralPath $dir -Force | Select-Object -First 1)) {
        throw ((T 'Esa carpeta ya tiene otras cosas; elige una nueva: ' 'That folder already has other things in it; choose a new one: ') + $dir)
    }
    if (Get-Process flexdive -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
        throw (T 'flexDive est\u00e1 abierto. Ci\u00e9rralo con su bot\u00f3n de apagar y repite el comando.' 'flexDive is open. Close it with its power button and run the command again.')
    }

    # Asked before the download, so you can walk away. No key in 30 seconds means no.
    $desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'flexDive.lnk'
    $onDesktop = Test-Path -LiteralPath $desktop
    if ($env:FLEXDIVE_DESKTOP) { $onDesktop = $env:FLEXDIVE_DESKTOP -eq '1' }
    elseif (-not $onDesktop) {
        try {
            if (-not [Console]::IsInputRedirected -and -not [Console]::IsOutputRedirected) {
                while ([Console]::KeyAvailable) { [Console]::ReadKey($true) | Out-Null }
                Write-Host (T '\u00bfCrear un acceso directo en el escritorio? [S/n] ' 'Create a desktop shortcut? [Y/n] ') -NoNewline
                $until = (Get-Date).AddSeconds(30); $answer = $null
                while ($null -eq $answer -and (Get-Date) -lt $until) {
                    if (-not [Console]::KeyAvailable) { Start-Sleep -Milliseconds 100; continue }
                    $k = [Console]::ReadKey($true)
                    if ($k.Key -eq 'Enter' -or $k.KeyChar -in 's', 'y') { $answer = $true } elseif ($k.Key -eq 'Escape' -or $k.KeyChar -eq 'n') { $answer = $false }
                }
                $onDesktop = $answer -eq $true
                if ($onDesktop) { Say 'S\u00ed' 'Yes' } else { Write-Host 'No' }
            }
        } catch { $onDesktop = $false } # A terminal without a keyboard, such as ISE.
    }

    # Next to the destination: moving inside one disk is quick and does not fill C.
    $tmp = "$dir.new-$PID"
    try {
        New-Item -ItemType Directory -Path $tmp -Force | Out-Null
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        Say 'Descargando flexDive (0,17 GB)...' 'Downloading flexDive (0.17 GB)...'
        Invoke-WebRequest "$from/SHA256SUMS.txt" -UseBasicParsing -OutFile "$tmp\sums"
        Invoke-WebRequest "$from/$name" -UseBasicParsing -OutFile "$tmp\$name"
        $line = Get-Content -LiteralPath "$tmp\sums" | Where-Object { $_ -match "^([0-9a-f]{64}) [ *]$([regex]::Escape($name))$" }
        if (-not $line -or (Get-FileHash -LiteralPath "$tmp\$name" -Algorithm SHA256).Hash -ne $line.Substring(0, 64)) {
            throw (T 'La descarga lleg\u00f3 da\u00f1ada. Repite el comando.' 'The download is damaged. Run the command again.')
        }

        Say 'Instalando...' 'Installing...'
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [IO.Compression.ZipFile]::ExtractToDirectory("$tmp\$name", "$tmp\app")
        $files = Get-Content -LiteralPath "$tmp\app\archivos.txt"
        # On top of what is there: settings and learned tasks are not in the package, so they stay.
        foreach ($f in $files) {
            $to = Join-Path $dir $f
            New-Item -ItemType Directory -Path (Split-Path $to) -Force | Out-Null
            Move-Item -LiteralPath (Join-Path "$tmp\app" $f) -Destination $to -Force
        }
        # An antivirus may remove a file a moment after it is written.
        Start-Sleep -Seconds 2
        foreach ($f in $files) { [IO.File]::OpenRead((Join-Path $dir $f)).Dispose() }
    } catch {
        $e = $_.Exception; while ($e.InnerException) { $e = $e.InnerException }
        # 0x800700E1 and 0x800700E2: "contains a virus or potentially unwanted software".
        if ($e.HResult -in -2147024671, -2147024670 -or $e -is [UnauthorizedAccessException] -or $e -is [IO.FileNotFoundException]) {
            Say 'No se pudo instalar. Puede que tu antivirus haya bloqueado un archivo. No lo desactives: cu\u00e9ntanoslo en https://github.com/ailoviot/flexdive/issues' 'Could not install. Your antivirus may have blocked a file. Do not turn it off: tell us at https://github.com/ailoviot/flexdive/issues'
        }
        throw
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    $version = (Get-Content -LiteralPath (Join-Path $dir 'version.txt') -TotalCount 1).Trim()
    New-Item -Path $key -Force:(-not $old) -ErrorAction SilentlyContinue | Out-Null
    $values = @{ DisplayVersion = $version }
    # Installed before with the .exe: its own uninstaller stays in charge.
    if (-not (Test-Path -LiteralPath (Join-Path $dir 'unins000.exe'))) {
        $remove = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$dir\desinstalar.ps1`""
        $values += @{
            DisplayName = 'flexDive'; Publisher = 'flexDive'; DisplayIcon = $exe; URLInfoAbout = 'https://github.com/ailoviot/flexdive'
            InstallLocation = "$dir\"; 'Inno Setup: App Path' = $dir; UninstallString = $remove; QuietUninstallString = "$remove -Quiet"
        }
        foreach ($n in 'NoModify', 'NoRepair') { New-ItemProperty -LiteralPath $key -Name $n -Value 1 -PropertyType DWord -Force | Out-Null }
    }
    foreach ($n in $values.Keys) { New-ItemProperty -LiteralPath $key -Name $n -Value $values[$n] -PropertyType String -Force | Out-Null }

    $links = @(Join-Path ([Environment]::GetFolderPath('Programs')) 'flexDive.lnk')
    if ($onDesktop) { $links += $desktop }
    foreach ($l in $links) {
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($l)
        $link.TargetPath = $exe; $link.WorkingDirectory = $dir; $link.Save()
    }

    Say "Listo: flexDive $version est\u00e1 instalado." "Done: flexDive $version is installed."
    Write-Host $dir
    Say 'Condiciones de uso: CONDICIONES.txt, en esa carpeta. Para quitarlo: Configuraci\u00f3n > Aplicaciones.' 'Terms of use: CONDICIONES.txt, in that folder. To remove it: Settings > Apps.'
    # Through the desktop, so it stays open when the terminal closes.
    if (-not $env:FLEXDIVE_NO_OPEN) { & "$env:SystemRoot\explorer.exe" $exe }
}
