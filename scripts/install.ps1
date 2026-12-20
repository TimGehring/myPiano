<#
.SYNOPSIS
  Baut myPiano für Windows (`rune bundle`, portabler Ordner) und installiert es für den
  angemeldeten Benutzer. Gegenstück zu scripts/install.sh (macOS), siehe docs/windows-port.md.

.DESCRIPTION
  Schritte: rune-cli in der gepinnten Rune-rev prüfen (sonst installieren, Frage) → bauen
  (`rune bundle --format win-dir`, Icon assets\icon\myPiano.ico) → laufendes myPiano beenden
  (Frage) → vorhandene Installation ersetzen (Frage) → Startmenü-Verknüpfung → .mid/.midi
  unter HKCU registrieren („Öffnen mit“). Alles ohne Administratorrechte, nur im Benutzerprofil:

    Programm      %LOCALAPPDATA%\Programs\myPiano\
    Verknüpfung   %APPDATA%\Microsoft\Windows\Start Menu\Programs\myPiano.lnk
    Zuordnung     HKCU\Software\Classes\myPiano.mid, …\.mid\OpenWithProgids, …\.midi\…
    Bibliothek    %APPDATA%\myPiano\  (legt die App selbst an; wird nie angefasst)

  Die Standard-App für den Doppelklick setzt Windows nur nach Rückfrage beim Benutzer
  (UserChoice ist geschützt): einmal „Öffnen mit“ → myPiano → „Immer“.

.PARAMETER Yes
  Nicht fragen (vorhandene Installation ersetzen, laufendes myPiano beenden, rune-cli installieren).

.PARAMETER Uninstall
  Programm, Verknüpfung und Registrierung entfernen (die Bibliothek bleibt).

.PARAMETER SkipBuild
  Nicht bauen, das vorhandene target\bundle\mypiano-windows-* installieren.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\install.ps1
#>
[CmdletBinding()]
param(
    [switch]$Yes,
    [switch]$Uninstall,
    [switch]$SkipBuild
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$AppName = 'myPiano'
$Exe = 'mypiano.exe'
$ProgId = 'myPiano.mid'
$Extensions = @('.mid', '.midi')
$Dest = Join-Path $env:LOCALAPPDATA "Programs\$AppName"
$StartMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$Shortcut = Join-Path $StartMenu "$AppName.lnk"
$Classes = 'HKCU:\Software\Classes'

# Frage mit Ja/Nein; mit -Yes immer ja, ohne interaktive Konsole nein.
function Confirm-Step([string]$Question) {
    if ($Yes) { return $true }
    if (-not [Environment]::UserInteractive -or [Console]::IsInputRedirected) { return $false }
    $answer = Read-Host "$Question [j/N]"
    return $answer -match '^(j|ja|y|yes)$'
}

# Einzige Quelle der Rune-rev: die `rune`-Abhängigkeit in Cargo.toml (wie install.sh).
function Get-RuneRev {
    $line = Select-String -Path (Join-Path $Root 'Cargo.toml') -Pattern '^rune = \{.*rev = "([0-9a-f]{40})"' |
        Select-Object -First 1
    if (-not $line) { throw "Rune-rev nicht in Cargo.toml gefunden (Zeile 'rune = { … rev = ""…"" … }')." }
    return $line.Matches[0].Groups[1].Value
}

# Laufende myPiano-Prozesse aus der Installation (nicht cargo run aus dem Repo).
function Get-Running {
    Get-Process -Name 'mypiano' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($Dest, [StringComparison]::OrdinalIgnoreCase) }
}

function Stop-Running {
    $running = @(Get-Running)
    if ($running.Count -eq 0) { return }
    if (-not (Confirm-Step "$AppName läuft. Beenden?")) { throw "$AppName läuft noch, abgebrochen." }
    $running | ForEach-Object { $_.CloseMainWindow() | Out-Null }
    Start-Sleep -Seconds 2
    Get-Running | Stop-Process -Force
}

# Explorer über geänderte Zuordnungen informieren (SHChangeNotify, SHCNE_ASSOCCHANGED).
function Update-Shell {
    if (-not ('MyPiano.Shell' -as [type])) {
        Add-Type -Namespace MyPiano -Name Shell -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int eventId, uint flags, System.IntPtr item1, System.IntPtr item2);
'@
    }
    [MyPiano.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
}

function Register-FileTypes([string]$ExePath, [string]$IconPath) {
    $prog = "$Classes\$ProgId"
    New-Item -Path "$prog\shell\open\command" -Force | Out-Null
    Set-ItemProperty -Path $prog -Name '(default)' -Value 'MIDI-Datei (myPiano)'
    New-Item -Path "$prog\DefaultIcon" -Force | Out-Null
    Set-ItemProperty -Path "$prog\DefaultIcon" -Name '(default)' -Value "$IconPath,0"
    Set-ItemProperty -Path "$prog\shell\open\command" -Name '(default)' -Value "`"$ExePath`" `"%1`""
    foreach ($ext in $Extensions) {
        New-Item -Path "$Classes\$ext\OpenWithProgids" -Force | Out-Null
        New-ItemProperty -Path "$Classes\$ext\OpenWithProgids" -Name $ProgId -PropertyType String -Value '' -Force | Out-Null
    }
    # „Öffnen mit“-Liste: die App und ihre Typen.
    $app = "$Classes\Applications\$Exe"
    New-Item -Path "$app\shell\open\command" -Force | Out-Null
    Set-ItemProperty -Path $app -Name 'FriendlyAppName' -Value $AppName
    Set-ItemProperty -Path "$app\shell\open\command" -Name '(default)' -Value "`"$ExePath`" `"%1`""
    New-Item -Path "$app\SupportedTypes" -Force | Out-Null
    foreach ($ext in $Extensions) {
        New-ItemProperty -Path "$app\SupportedTypes" -Name $ext -PropertyType String -Value '' -Force | Out-Null
    }
    Update-Shell
}

function Unregister-FileTypes {
    Remove-Item -Path "$Classes\$ProgId" -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -Path "$Classes\Applications\$Exe" -Recurse -Force -ErrorAction SilentlyContinue
    foreach ($ext in $Extensions) {
        Remove-ItemProperty -Path "$Classes\$ext\OpenWithProgids" -Name $ProgId -ErrorAction SilentlyContinue
    }
    Update-Shell
}

function New-StartMenuShortcut([string]$ExePath, [string]$IconPath) {
    New-Item -ItemType Directory -Path $StartMenu -Force | Out-Null
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut($Shortcut)
    $link.TargetPath = $ExePath
    $link.WorkingDirectory = Split-Path -Parent $ExePath
    $link.IconLocation = "$IconPath,0"
    $link.Description = 'Songs als Falling-Notes-Klavierübungen'
    $link.Save()
}

if ($Uninstall) {
    Stop-Running
    Remove-Item -Path $Shortcut -Force -ErrorAction SilentlyContinue
    Unregister-FileTypes
    if (Test-Path $Dest) { Remove-Item -Path $Dest -Recurse -Force }
    Write-Host "$AppName entfernt (Bibliothek unter $env:APPDATA\$AppName bleibt)."
    return
}

Push-Location $Root
try {
    if (-not $SkipBuild) {
        $rev = Get-RuneRev
        $short = $rev.Substring(0, 12)
        $have = (Get-Command rune -ErrorAction SilentlyContinue) -and ((& rune --version) -match $short)
        if (-not $have) {
            if (-not (Confirm-Step "rune-cli $short fehlt oder ist eine andere rev. Installieren (cargo install)?")) {
                throw 'rune-cli fehlt, abgebrochen.'
            }
            cargo install --git https://github.com/anomalyco/rune --rev $rev rune-cli --locked
            if ($LASTEXITCODE -ne 0) { throw 'cargo install rune-cli fehlgeschlagen.' }
        }
        # Format und Icon für Windows hier statt in Cargo.toml: [package.metadata.rune.bundle]
        # gilt für jedes Ziel, und dort steht formats = ["app"] für macOS.
        rune bundle --format win-dir --icon assets\icon\myPiano.ico
        if ($LASTEXITCODE -ne 0) { throw 'rune bundle fehlgeschlagen.' }
    }
    $built = Get-ChildItem -Path (Join-Path $Root 'target\bundle') -Directory -Filter 'mypiano-windows-*' |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $built) { throw 'Kein Paket unter target\bundle\mypiano-windows-* gefunden.' }
    Write-Host "Paket: $($built.FullName)"

    Stop-Running
    if (Test-Path $Dest) {
        if (-not (Confirm-Step "$Dest ersetzen?")) { throw 'Abgebrochen.' }
        Remove-Item -Path $Dest -Recurse -Force
    }
    New-Item -ItemType Directory -Path (Split-Path -Parent $Dest) -Force | Out-Null
    Copy-Item -Path $built.FullName -Destination $Dest -Recurse

    $exePath = Join-Path $Dest $Exe
    $iconPath = Join-Path $Dest 'Assets\myPiano.ico'
    if (-not (Test-Path $iconPath)) { $iconPath = $exePath }
    New-StartMenuShortcut $exePath $iconPath
    Register-FileTypes $exePath $iconPath

    Write-Host "Installiert: $exePath"
    Write-Host "SoundFonts nach $env:APPDATA\$AppName\soundfonts legen (oder im Menü der App hinzufügen)."
    Write-Host 'Doppelklick auf .mid: einmal „Öffnen mit“ → myPiano → „Immer diese App verwenden“.'
}
finally {
    Pop-Location
}
