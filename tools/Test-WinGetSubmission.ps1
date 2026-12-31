#Requires -Version 7.0
# Offline checks. The local gh function never contacts GitHub.
$ErrorActionPreference = 'Stop'
$target = Join-Path $PSScriptRoot 'Get-WinGetSubmission.ps1'
function gh([string]$Verb, [string]$Path) {
    if ($Verb -ne 'api') { throw 'Unexpected GitHub command' }
    $global:LASTEXITCODE = 0
    switch -Wildcard ($Path) {
        'repos/bakR012/GameDock/releases/latest' { return $latest }
        'repos/microsoft/winget-pkgs/contents/*' { return $catalog }
        'search/issues*' {
            if ($apiFailure) { $global:LASTEXITCODE = 1 }
            return $search
        }
        default { throw 'Unexpected API route' }
    }
}
function Test-GameDockDecision([string]$Expected, [string]$Version = '1.16.0') {
    try { $actual = & $target -Version $Version }
    catch {
        if ($Expected -eq 'blocked' -and $_.Exception.Message -match 'Only the latest|incomplete|lookup failed|current WinGet') { return }
        throw
    }
    if ($actual -notlike $Expected) { throw "Expected $Expected, got $actual" }
}
$latest = '{"tag_name":"v1.16.0","draft":false,"prerelease":false}'
$previous = '[{"name":"1.15.3","type":"dir"}]'
$catalog = $previous
$apiFailure = $false
$search = '{"incomplete_results":false,"total_count":0,"items":[]}'
Test-GameDockDecision 'ready'
$search = '{"incomplete_results":false,"total_count":1,"items":[{"number":1,"title":"Update bakR.GameDock to 1.16.01"}]}'
Test-GameDockDecision 'ready'
$search = '{"incomplete_results":false,"total_count":1,"items":[{"number":522714,"title":"Update: bakR.GameDock to 1.16.0"}]}'
Test-GameDockDecision 'Existing request */522714 *'
$catalog = '[{"name":"1.16.0","type":"dir"}]'
Test-GameDockDecision 'Already in WinGet*'
$catalog = '[{"name":"1.17.0","type":"dir"}]'
Test-GameDockDecision 'Already in WinGet*'
$catalog = '[]'
Test-GameDockDecision 'blocked'
$catalog = $previous
$search = '{"incomplete_results":true,"total_count":0,"items":[]}'
Test-GameDockDecision 'blocked'
$apiFailure = $true
Test-GameDockDecision 'blocked'
$global:LASTEXITCODE = 0
$latest = '{"tag_name":"v1.16.0","draft":false,"prerelease":true}'
Test-GameDockDecision 'blocked'
$latest = '{"tag_name":"v1.16.1","draft":false,"prerelease":false}'
Test-GameDockDecision 'blocked'

# Simulate a subsequent patch, including retries before and after the catalog updates.
$apiFailure = $false
$catalog = '[{"name":"1.15.3","type":"dir"},{"name":"1.16.0","type":"dir"}]'
$search = '{"incomplete_results":false,"total_count":0,"items":[]}'
Test-GameDockDecision 'ready' '1.16.1'
$search = '{"incomplete_results":false,"total_count":1,"items":[{"number":7,"title":"Update: bakR.GameDock to 1.16.10"}]}'
Test-GameDockDecision 'ready' '1.16.1'
foreach ($state in 'open','closed') {
    $search = @{ incomplete_results = $false; total_count = 1; items = @(
        @{ number = 8; title = 'Update: bakR.GameDock to 1.16.1'; state = $state }
    ) } | ConvertTo-Json -Depth 4 -Compress
    Test-GameDockDecision 'Existing request */8 *' '1.16.1'
}
$search = '{"incomplete_results":false,"total_count":1,"items":[]}'
Test-GameDockDecision 'blocked' '1.16.1'
$catalog = '[{"name":"1.16.0","type":"dir"},{"name":"1.16.1","type":"dir"}]'
Test-GameDockDecision 'Already in WinGet*' '1.16.1'
Write-Host 'WinGet submission checks passed.'
