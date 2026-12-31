#Requires -Version 5.1
# Local diagnostics for the official 1.15.9 build or later. No uploads or changes to settings.
[CmdletBinding()]
param(
    [string]$Executable = "$env:LOCALAPPDATA\Programs\GameDock\GameDock.exe",
    [string]$Report = (Join-Path $PWD 'GameDock-device.json')
)
$ErrorActionPreference = 'Stop'
$app = Get-Item -LiteralPath $Executable
if ($app.Name -ne 'GameDock.exe' -or $app.VersionInfo.ProductName -ne 'GameDock' -or
    [version]$app.VersionInfo.FileVersion -lt [version]'1.15.9.0') {
    throw 'Select the installed GameDock.exe (version 1.15.9 or newer).'
}
function Read-GameDockFlag($Path, $Key) {
    try {
        if (!(Test-Path -LiteralPath $Path)) { return 'unset' }
        $value = (Get-Item -LiteralPath $Path).GetValue($Key, $null)
    } catch { return 'unknown' }
    if ($null -eq $value) { return 'unset' }
    if ($value -eq 0) { return 'disabled' }
    return 'enabled'
}
function Invoke-GameDockProbe($Option) {
    $proc = Start-Process -FilePath $app.FullName -WorkingDirectory $scratch -ArgumentList $Option -PassThru -WindowStyle Hidden
    try {
        if (!$proc.WaitForExit(30000)) {
            $proc.Kill()
            $proc.WaitForExit()
            return 'timeout'
        }
        if ($proc.ExitCode -eq 0) { return 'pass' }
        if ($Option -eq '--check-frame-access' -and $proc.ExitCode -eq 5) { return 'access-denied' }
        return "exit-$($proc.ExitCode)"
    } finally { $proc.Dispose() }
}
$vendors = @()
try {
    $vendors = @(Get-CimInstance -ClassName Win32_VideoController -Property Name -OperationTimeoutSec 8 |
        ForEach-Object {
            switch -Regex ($_.Name) {
                'NVIDIA' { 'NVIDIA'; break }
                'AMD|Radeon' { 'AMD'; break }
                'Intel' { 'Intel'; break }
                default { 'Other' }
            }
        } | Sort-Object -Unique)
} catch { $vendors = @('unknown') }
$sender = try { Test-Path -LiteralPath 'HKCU:\Software\Classes\AppUserModelId\bakR012.GameDock' } catch { 'unknown' }
$scratch = [IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ("gd-device-" + [guid]::NewGuid()))).FullName
try {
    $data = [ordered]@{
        version = $app.VersionInfo.FileVersion
        windowsBuild = [Environment]::OSVersion.Version.Build
        gpuVendors = $vendors
        frameEventAccess = Invoke-GameDockProbe '--check-frame-access'
        overlaySelfTest = Invoke-GameDockProbe '--check-performance'
        notificationTemplate = Invoke-GameDockProbe '--check-notifications'
        senderRegistered = $sender
        windowsToasts = Read-GameDockFlag 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications' 'ToastEnabled'
        appToasts = Read-GameDockFlag 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\bakR012.GameDock' 'Enabled'
        updateChecks = Read-GameDockFlag 'HKCU:\Software\GameDock' 'CheckUpdatesAtStartup'
        sensorsDetected = @()
        inGameFPS = 'untested'
        visibleUpdateToast = 'untested'
    }
    $metrics = Join-Path $scratch 'metrics.txt'
    if (Test-Path -LiteralPath $metrics) {
        $readings = Get-Content -LiteralPath $metrics -Raw
        $data.sensorsDetected = @('cpu','gpu','ram','vram','temp' | Where-Object { $readings -match "\b${_}: Some\(" })
    }
    $json = $data | ConvertTo-Json -Depth 3
    $json | Out-File -LiteralPath $Report -Encoding utf8 -NoClobber
    $json
} finally {
    foreach ($file in 'metrics.txt','hud-layout-test.png') {
        $item = Join-Path $scratch $file
        if (Test-Path -LiteralPath $item -PathType Leaf) { Remove-Item -LiteralPath $item }
    }
    if (!(Get-ChildItem -LiteralPath $scratch -Force)) { [IO.Directory]::Delete($scratch) }
}
