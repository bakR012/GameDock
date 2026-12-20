param([switch]$Replay,[string]$Previous)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$version='1.14.0'
$work=[IO.Directory]::CreateDirectory((Join-Path $root ('.local\stage-'+[Guid]::NewGuid().ToString('N')))).FullName
$src=[IO.Directory]::CreateDirectory("$work\source").FullName
$out=[IO.Directory]::CreateDirectory("$root\dist\$version").FullName
$allowed=@(
  'README.md','LICENSE','.gitignore','RELEASE-1.14.0.md','.github\workflows\release.yml',
  'GameDock\Build-Release.cmd','GameDock\Start-GameDock.cmd','GameDock\GameDock-White.ico','GameDock\Minecraft.png',
  'tools\Build-Native.ps1','GameDock\GameDock.rc','native\src\counter.rs','native\src\bar.rs','native\src\bridge.rs',
  'tools\Stage-Release.ps1','tests\InstallChecks.cs','tests\ReceiptChecks.cs','tests\DesktopChecks.cs',
  'tests\Test-Install.ps1','tests\Test-Store.ps1','tests\Test-Desktop.ps1',
  'store\README.md','store\catalog.json','store\service.mjs','store\service.test.mjs',
  'native\Cargo.toml','native\Cargo.lock','native\README.md','native\src\main.rs','native\src\library.rs'
)
$code='DesktopBridge GameDock SettingsPages SettingsShell DockLifecycle GameScan GameArtwork AppearanceArt AppearanceGallery Distribution FpsMeter FpsBroker FpsSession FpsSetup DiscoveryChecks UpdateChecks DockPins MinecraftLauncher ReefEncounter ProjectInfo AppearanceStore StoreConfig NativeFrames FrameService FpsLiveCheck'
foreach ($file in $code.Split(' ')) {$allowed+="GameDock\$file.cs"}
foreach ($id in 1,2) {
  foreach ($variant in 0..$id) {
    foreach ($palette in 0..2) { $allowed+="GameDock\Catalog\sample-$id-$variant-$palette.png" }
  }
}
foreach($rel in $allowed) {
  $file=Get-Item -LiteralPath "$root\$rel" -Force
  if($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Unexpected file type $rel"}
  [void][IO.Directory]::CreateDirectory((Split-Path -Parent "$src\$rel"))
  [IO.File]::Copy($file.FullName,"$src\$rel")
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive="GameDock-$version-source.zip"
$setup="GameDock-Setup-$version.exe"
[IO.Compression.ZipFile]::CreateFromDirectory($src,"$work\$archive")
$zip=[IO.Compression.ZipFile]::OpenRead("$work\$archive")
try{
  $names=@($zip.Entries|ForEach-Object {$_.FullName.Replace('/','\')})
  if($names.Count -ne $allowed.Count -or (Compare-Object $allowed $names)){throw 'Source list mismatch'}
}finally{$zip.Dispose()}
# Build exactly the extracted public archive, with no access to private input files via relative paths.
[IO.Compression.ZipFile]::ExtractToDirectory("$work\$archive","$work\build")
$build="$work\build"
foreach($rel in $allowed) {
  if ((Get-FileHash -LiteralPath "$build\$rel").Hash -ne (Get-FileHash -LiteralPath "$src\$rel").Hash){throw "ZIP mismatch $rel"}
}
Write-Output "PASS archive contains $($allowed.Count) approved files, all round-trip hashes match"
& "$build\tests\Test-Store.ps1"
Push-Location -LiteralPath $build
try{
  if($Replay){& '.\GameDock\Build-Release.cmd' replay}else{& '.\GameDock\Build-Release.cmd'}
  if($LASTEXITCODE){throw "Build failed $LASTEXITCODE"}
}finally{Pop-Location}
& "$build\tests\Test-Install.ps1" -Build $build -Previous $Previous
& "$build\tests\Test-Desktop.ps1" -OutDir "$work\ui"
if((Get-Item "$build\GameDock-Setup.exe").VersionInfo.FileVersion -ne "$version.0"){throw 'Version mismatch'}
if((Get-FileHash "$build\GameDock-Setup.exe").Hash -ne (Get-FileHash "$build\Releases\$setup").Hash){throw 'Installer mismatch'}
Copy-Item -LiteralPath "$build\Releases\$setup","$work\$archive" -Destination $out -Force
$lines=foreach($file in $setup,$archive) { (Get-FileHash -LiteralPath "$out\$file" -Algorithm SHA256).Hash.ToLowerInvariant()+'  '+$file }
[IO.File]::WriteAllLines("$out\SHA256SUMS.txt",[string[]]$lines,[Text.Encoding]::ASCII)
[IO.File]::WriteAllText("$root\.local\last-stage.txt",$work)
Write-Output "PASS Windows candidate $out"
$lines
