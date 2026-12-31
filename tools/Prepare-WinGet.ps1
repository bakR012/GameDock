#Requires -Version 7.0
[CmdletBinding()]
param(
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')][string]$Version,
    [string]$DownloadDirectory,
    [string]$OutputDirectory = "$PSScriptRoot/../dist/winget",
    [switch]$VerifyProvenance,
    [ValidatePattern('^[a-f0-9]{40}$')][string]$SourceDigest,
    [switch]$Validate
)
$ErrorActionPreference = 'Stop'
$repo = 'bakR012/GameDock'
$tagArgs = @(if ($Version) { "v$Version" })
$metadata = gh release view @tagArgs --repo $repo --json tagName,assets,isDraft,isPrerelease
if ($LASTEXITCODE) { throw 'Could not read the public release.' }
$release = $metadata | ConvertFrom-Json
if ($release.isDraft -or $release.isPrerelease -or $release.tagName -cnotmatch '^v([0-9]+\.[0-9]+\.[0-9]+)$') {
    throw 'Expected a stable GameDock release.'
}
if ($Version -and $Version -cne $Matches[1]) { throw 'Release version mismatch.' }
$Version = $Matches[1]
$installer = "GameDock-Setup-$Version.exe"
if (!$DownloadDirectory) {
    $DownloadDirectory = [IO.Directory]::CreateDirectory("$PSScriptRoot/../.local/winget-cache/$Version").FullName
    gh release download "v$Version" --repo $repo --dir $DownloadDirectory --pattern $installer --pattern SHA256SUMS.txt --skip-existing
    if ($LASTEXITCODE) { throw 'Could not download release assets.' }
}
foreach ($name in $installer, 'SHA256SUMS.txt') {
    $asset = @($release.assets | Where-Object name -CEQ $name)
    $file = Join-Path $DownloadDirectory $name
    $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    if ($asset.Count -ne 1 -or $asset[0].digest -ne "sha256:$hash") { throw "GitHub digest mismatch for $name" }
}
$exe = Get-Item -LiteralPath (Join-Path $DownloadDirectory $installer)
$sha = (Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash
$lines = @(Get-Content -LiteralPath "$DownloadDirectory/SHA256SUMS.txt" | Where-Object { $_.EndsWith("  $installer") })
if ($lines.Count -ne 1 -or $lines[0] -ne "$sha  $installer" -or
    $exe.VersionInfo.ProductName -cne 'GameDock' -or $exe.VersionInfo.FileVersion -cne "$Version.0") {
    throw 'Checksum or installer identity mismatch.'
}
if ($VerifyProvenance) {
    if (!$SourceDigest -and $env:GITHUB_ACTIONS -eq 'true') { $SourceDigest = $env:GITHUB_SHA }
    $commitArgs = @(if ($SourceDigest) { '--source-digest'; $SourceDigest })
    gh attestation verify $exe.FullName --repo $repo --signer-workflow "$repo/.github/workflows/release.yml" --deny-self-hosted-runners @commitArgs
    if ($LASTEXITCODE) { throw 'Release attestation failed.' }
}
$target = Join-Path $OutputDirectory "manifests/b/bakR/GameDock/$Version"
$files = @{}
foreach ($suffix in '', '.installer', '.locale.en-US') {
    $name = "bakR.GameDock$suffix.yaml"
    $source = [IO.File]::ReadAllText("$PSScriptRoot/winget/$name.in")
    $yaml = $source.Replace('@VERSION@', $Version).Replace('@SHA256@', $sha)
    if ($yaml.Contains('@') -or !$yaml.Contains("PackageVersion: $Version") -or
        ($suffix -eq '.installer' -and (!$yaml.Contains("InstallerSha256: $sha") -or
        !$yaml.Contains("InstallerUrl: https://github.com/$repo/releases/download/v$Version/$installer")))) {
        throw "Unexpected template content in $name"
    }
    $files[$name] = $yaml
}
$null = [IO.Directory]::CreateDirectory($target)
foreach ($name in $files.Keys) {
    $dest = Join-Path $target $name
    if ((Test-Path -LiteralPath $dest) -and [IO.File]::ReadAllText($dest) -cne $files[$name]) {
        throw "Refusing to replace changed manifest: $dest"
    }
}
foreach ($name in $files.Keys) {
    $dest = Join-Path $target $name
    if (!(Test-Path -LiteralPath $dest)) { [IO.File]::WriteAllText($dest, $files[$name]) }
}
if ($Validate) {
    winget validate --manifest $target
    if ($LASTEXITCODE) { throw 'WinGet validation failed.' }
}
Write-Host "Prepared $target ($sha). No submission made."
