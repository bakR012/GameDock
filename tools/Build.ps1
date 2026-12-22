# Run on a Windows x64 host with Rust MSVC, Windows SDK and PowerShell 7.
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$version='1.14.5'
$target=[IO.Directory]::CreateDirectory("$root\.local\target145").FullName
$env:CARGO_TARGET_DIR=$target
$work=[IO.Directory]::CreateDirectory("$root\.local\build-$([Guid]::NewGuid().ToString('N'))").FullName
$out=[IO.Directory]::CreateDirectory("$root\dist\$version").FullName
$stage=[IO.Directory]::CreateDirectory("$work\source").FullName
$paths=@('README.md','LICENSE','.gitignore',".github/workflows/release.yml","RELEASE-$version.md",
 'GameDock/GameDock-White.ico','GameDock/Minecraft.png','GameDock/GameDock.rc','GameDock/Setup.rc','tools/Build.ps1',
 'native/Cargo.toml','native/Cargo.lock','native/setup/main.rs')
foreach($module in 'main','bar','bridge','artwork','steam','counter','library','panel','trace','themes','issuer','update','grant_public','license','license_net','license/keys','license/prompt','dialog_style'){$paths+="native/src/$module.rs"}
foreach($theme in 1,2){foreach($style in 0..$theme){foreach($tone in 0..2){$paths+="GameDock/Catalog/sample-$theme-$style-$tone.png"}}}
foreach($path in $paths){
 $p=Get-Item -LiteralPath "$root\$path"
 if($p.LinkType){throw "Unexpected link at $path"}
 [IO.Directory]::CreateDirectory((Split-Path "$stage\$path" -Parent))|Out-Null
 [IO.File]::Copy($p.FullName,"$stage\$path")
}
[IO.File]::WriteAllText("$root\.local\stage145.txt",$stage)
$rc=Get-ChildItem -Path (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin\*\x64\rc.exe')|Sort-Object FullName -Descending|Select-Object -First 1
if(!$rc){throw 'Windows SDK resource compiler required'}
Push-Location -LiteralPath "$stage\GameDock"
try{
 foreach($name in 'GameDock','Setup'){
   & $rc.FullName /nologo /fo "$target\$name.res" "$name.rc"
   if($LASTEXITCODE){throw "Resource build failed for $name"}
 }
}finally{Pop-Location}
function Invoke-GameDockTest([string]$path,[string]$option){
 $case=[IO.Directory]::CreateDirectory("$work\$($option.TrimStart('-'))").FullName
 $p=Start-Process -FilePath $path -ArgumentList $option -WorkingDirectory $case -WindowStyle Hidden -PassThru
 if(!$p.WaitForExit(55000)){$p.Kill();throw "$option timed out"}
 if($p.ExitCode){throw "$option failed ($($p.ExitCode))"}
 if($option -eq '--test-panel' -and @(Get-ChildItem -LiteralPath $case -Filter '*.png').Count -ne 36){throw 'Settings rendering failed'}
 Write-Host "PASS $option"
}
Push-Location -LiteralPath "$stage\native"
try{
 cargo test --release --locked
 if($LASTEXITCODE){throw 'Native tests failed'}
 cargo rustc --release --locked --bin gamedock-native -- -C "link-arg=$target\GameDock.res"
 if($LASTEXITCODE){throw 'Dock build failed'}
 $env:GAMEDOCK_PAYLOAD="$target\release\gamedock-native.exe"
 $hostFile="$work\GameDock.exe"
 Copy-Item -LiteralPath $env:GAMEDOCK_PAYLOAD -Destination $hostFile
 foreach($arg in '--check','--check-host','--test-panel','--test-activation'){Invoke-GameDockTest $hostFile $arg}
 cargo rustc --release --locked --features installer --bin GameDockSetup -- -C "link-arg=$target\Setup.res"
 if($LASTEXITCODE){throw 'Setup build failed'}
 $setup="$out\GameDock-Setup-$version.exe"
 Copy-Item -LiteralPath "$target\release\GameDockSetup.exe" -Destination $setup -Force
 foreach($file in $hostFile,$setup){if((Get-Item -LiteralPath $file).VersionInfo.FileVersion -ne "$version.0"){throw 'Version mismatch'}}
 Invoke-GameDockTest $setup '--test-install'
}finally{Pop-Location}
$source="$out\GameDock-$version-source.zip"
if(Test-Path -LiteralPath $source){Remove-Item -LiteralPath $source}
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$source)
$checks=foreach($file in $setup,$source){(Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()+'  '+(Split-Path $file -Leaf)}
[IO.File]::WriteAllLines("$out\SHA256SUMS.txt",[string[]]$checks,[Text.Encoding]::ASCII)
$checks
