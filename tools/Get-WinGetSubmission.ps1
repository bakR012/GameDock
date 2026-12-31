#Requires -Version 7.0
# Read-only preflight. API failures must never be interpreted as an empty search.
[CmdletBinding()]
param(
    [ValidatePattern('^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')]
    [Parameter(Mandatory)][string]$Version
)
$ErrorActionPreference = 'Stop'
function Read-GameDockApi([string]$Path) {
    $json = gh api $Path
    if ($LASTEXITCODE -ne 0) { throw "GitHub lookup failed for $Path" }
    $json | ConvertFrom-Json
}
$latest = Read-GameDockApi 'repos/bakR012/GameDock/releases/latest'
if ($latest.tag_name -cne "v$Version" -or $latest.draft -ne $false -or $latest.prerelease -ne $false) {
    throw 'Only the latest stable release can be submitted.'
}
$catalog = @(Read-GameDockApi 'repos/microsoft/winget-pkgs/contents/manifests/b/bakR/GameDock?ref=master')
$versions = @($catalog | Where-Object { $_.type -eq 'dir' -and $_.name -match '^\d+\.\d+\.\d+$' })
if (!$versions.Count) { throw 'Could not establish the current WinGet package version.' }
foreach ($entry in $versions) {
    if ([version]$entry.name -ge [version]$Version) {
        return "Already in WinGet at version $($entry.name) or later. Skipping submission."
    }
}

# Include closed PRs so retries cannot silently resubmit a rejected update.
$query = [Uri]::EscapeDataString("repo:microsoft/winget-pkgs is:pr in:title bakR.GameDock $Version")
$result = Read-GameDockApi "search/issues?q=$query&per_page=100"
if ($result.incomplete_results -ne $false -or $null -eq $result.total_count -or
    $null -eq $result.items -or $result.total_count -ne $result.items.Count) {
    throw 'GitHub returned an incomplete pull request search.'
}
$pattern = '(?<![\d.])' + [regex]::Escape($Version) + '(?![\d.])'
foreach ($pr in $result.items) {
    if ($pr.title -match '\bbakR\.GameDock\b' -and $pr.title -match $pattern) {
        $number = [int]$pr.number
        return "Existing request https://github.com/microsoft/winget-pkgs/pull/$number found. Skipping submission."
    }
}
'ready'
