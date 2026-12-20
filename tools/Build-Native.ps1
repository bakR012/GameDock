$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$kit=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
$kits=@($kit,(Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10'))
$rc=Get-ChildItem -Path ($kits|ForEach-Object {"$_\bin\*\x64\rc.exe"}) -ErrorAction SilentlyContinue|Sort-Object FullName -Descending|Select-Object -First 1
if(!$rc){throw 'Windows SDK x64 resource compiler not found'}
$build=[IO.Directory]::CreateDirectory("$root\.local\rust").FullName
$env:CARGO_TARGET_DIR=$build
Push-Location -LiteralPath "$root\GameDock"
try {
  & $rc.FullName /nologo /fo "$build\GameDock.res" GameDock.rc
  if($LASTEXITCODE){throw 'Windows resource build failed'}
}finally{Pop-Location}
Push-Location -LiteralPath "$root\native"
try {
  cargo test --locked --release
  if($LASTEXITCODE){throw 'Native tests failed'}
  cargo rustc --locked --release --bin gamedock-native -- -C "link-arg=$build\GameDock.res"
  if($LASTEXITCODE){throw 'Native application build failed'}
  Copy-Item -LiteralPath "$build\release\gamedock-native.exe" -Destination "$root\GameDock\GameDock.exe" -Force
}finally{Pop-Location}
$probe=[IO.Directory]::CreateDirectory("$root\.local\hud-$([guid]::NewGuid().ToString('N'))").FullName
$p=Start-Process -FilePath "$root\GameDock\GameDock.exe" -WorkingDirectory $probe -ArgumentList '--check' -WindowStyle Hidden -PassThru -Wait
if($p.ExitCode -ne 0 -or @(Import-Csv "$probe\native-metrics.csv").Count -ne 3){throw "HUD smoke test failed ($($p.ExitCode))"}
Write-Output 'PASS Rust host, layered dock, two counter corners, visibility and overlay focus'
$p=Start-Process -FilePath "$root\GameDock\GameDock.exe" -WorkingDirectory $probe -ArgumentList '--check-host' -WindowStyle Hidden -PassThru
if(!$p.WaitForExit(35000)){ $p.Kill();throw 'Host integration timed out' }
if($p.ExitCode -ne 0){throw "Host integration failed ($($p.ExitCode))"}
Write-Output 'PASS actual Rust event loop, desktop helper snapshot, dock visibility and HUD'
