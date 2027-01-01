# Run on a Windows x64 host with Rust MSVC, Windows SDK and PowerShell 7.
param([switch]$RequireSignature,[switch]$Preview,[switch]$TestSignature,[switch]$FrameView,[switch]$FrameMonitor,[switch]$TestFrameEvents)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$version='1.16.3'
$features=@()
if($FrameView){
 if(!$Preview){throw 'FrameView builds are for local testing only'}
 $features=@('--features','frameview')
}
if($RequireSignature -and !$env:GAMEDOCK_SIGNER){throw 'A publisher certificate thumbprint is required'}
if($TestSignature -and (!$Preview -or $RequireSignature -or $env:GAMEDOCK_SIGNER)){throw 'Test signing is isolated to previews without production credentials'}
if($TestSignature){
$rsa=[Security.Cryptography.RSA]::Create(3072)
$req=[Security.Cryptography.X509Certificates.CertificateRequest]::new("CN=GameDock Local Test Only",$rsa,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
$oids=[Security.Cryptography.OidCollection]::new()
[void]$oids.Add([Security.Cryptography.Oid]::new('1.3.6.1.5.5.7.3.3'))
$req.CertificateExtensions.Add([Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension]::new($oids,$true))
$cert=$req.CreateSelfSigned([DateTimeOffset]::UtcNow.AddMinutes(-5),[DateTimeOffset]::UtcNow.AddHours(2))
$testCert=$cert
}
function Protect-GameDockFile([string]$File) {
 if($TestSignature){
  $sig=Set-AuthenticodeSignature -FilePath $File -Certificate $testCert -HashAlgorithm SHA256
  if($sig.SignerCertificate.Thumbprint -ne $testCert.Thumbprint -or $sig.Status -notin 'UnknownError','NotTrusted'){throw 'Test certificate mismatch'}
  $modified=Join-Path $work ([guid]::NewGuid().ToString('N')+'.exe')
  try {
   $bytes=[IO.File]::ReadAllBytes($File)
   $bytes[2048]=$bytes[2048] -bxor 1
   [IO.File]::WriteAllBytes($modified,$bytes)
   if((Get-AuthenticodeSignature -LiteralPath $modified).Status -ne 'HashMismatch'){throw 'Tamper check failed'}
  } finally {if(Test-Path -LiteralPath $modified){Remove-Item -LiteralPath $modified}}
  Write-Host "PASS test-only signature and tamper rejection on $(Split-Path $File -Leaf)"
  return
 }
 if(!$env:GAMEDOCK_SIGNER){return}
 if($env:GAMEDOCK_SIGNER -notmatch '^[0-9A-Fa-f]{40}$'){throw 'Invalid signer thumbprint'}
 $cert=Get-Item -LiteralPath "Cert:\CurrentUser\My\$env:GAMEDOCK_SIGNER"
 if(!$cert.HasPrivateKey){throw 'Signer key not available'}
 $tool=Join-Path $rc.DirectoryName 'signtool.exe'
 & $tool sign /sha1 $env:GAMEDOCK_SIGNER /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $File
 if($LASTEXITCODE){throw 'Signing failed'}
 $sig=Get-AuthenticodeSignature -LiteralPath $File
 if($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Thumbprint -ne $env:GAMEDOCK_SIGNER -or !$sig.TimeStamperCertificate){throw 'Publisher verification failed'}
}
$suffix=if($Preview){"dev"}else{"163"}
$target=[IO.Directory]::CreateDirectory("$root\.local\target$suffix").FullName
$env:CARGO_TARGET_DIR=$target
$work=[IO.Directory]::CreateDirectory("$root\.local\build-$([Guid]::NewGuid().ToString('N'))").FullName
$out=if($Preview){[IO.Directory]::CreateDirectory("$work/dist").FullName}else{[IO.Directory]::CreateDirectory("$root/dist/$version").FullName}
$stage=[IO.Directory]::CreateDirectory("$work\source").FullName
$paths=@('README.md','LICENSE','.gitignore',".github/workflows/release.yml",
 'GameDock/GameDock-White.ico','GameDock/Minecraft.png','GameDock/GameDock.rc','GameDock/Setup.rc','tools/Build.ps1','tools/Measure.ps1','.github/workflows/dependencies.yml',
 'native/build.rs','tools/Build-FrameMonitor.ps1','tools/FrameMonitor.cpp','tools/FrameTest.cpp','native/src/frame_monitor.rs','native/src/frameview.cpp','native/src/frameview.rs','native/Cargo.toml','native/Cargo.lock','native/setup/main.rs')
$paths+=@('.github/workflows/winget.yml','tools/Get-WinGetSubmission.ps1','tools/Test-WinGetSubmission.ps1')
$paths+=@('tools/Prepare-WinGet.ps1','tools/Test-GameDockDevice.ps1','tools/winget/bakR.GameDock.yaml.in',
 'tools/winget/bakR.GameDock.installer.yaml.in','tools/winget/bakR.GameDock.locale.en-US.yaml.in')
$paths+=@('GameDock/GitHub.png','GameDock/Law.png','GameDock/GPLv3.png','GameDock/About-assets.txt')
$paths+=@('docs/faq.md','docs/measurements.md','docs/images/dock.png','docs/images/black-hole.gif','docs/images/black-hole-en.png','docs/images/store-en.png','docs/images/black-hole-ar.png','docs/images/store-ar.png','docs/images/aquadrift.gif','docs/images/pixel-forge.gif','docs/build.md','docs/guide.md','docs/performance.md')
$paths+=@('docs/privacy.md','docs/README.ar.md','docs/images/aquadrift-ar.png')
$paths+=@('docs/images/aquadrift-en.png','docs/images/about-en.png','docs/images/about-ar.png','docs/images/brightness-ar.png','docs/images/brightness-en.png','docs/images/brightness-motion.png')
$paths+='native/src/language.rs'
$paths+='native/src/rustyfiles.rs'
$paths+=@('docs/images/gamedock.png','docs/images/snowcap-en.png','docs/images/snowcap-ar.png','docs/images/appearance-en.png','docs/images/appearance-ar.png','docs/images/review-en.png','docs/images/review-ar.png','docs/images/performance-ar.png','docs/images/performance-en.png')
$paths+=@('docs/images/pixel-forge-ar.png','docs/images/pixel-forge-en.png','docs/releases/README.md')
$paths+=@('docs/releases/RELEASE-1.14.2.md','docs/releases/RELEASE-1.14.3.md','docs/releases/RELEASE-1.14.4.md')
$paths+=@('docs/releases/RELEASE-1.14.5.md','docs/releases/RELEASE-1.14.6.md','docs/releases/RELEASE-1.14.7.md')
$paths+=@('docs/releases/RELEASE-1.14.8.md','docs/releases/RELEASE-1.14.9.md','docs/releases/RELEASE-1.15.0.md','docs/releases/RELEASE-1.15.1.md','docs/releases/RELEASE-1.15.2.md','docs/releases/RELEASE-1.15.3.md','docs/releases/RELEASE-1.15.4.md','docs/releases/RELEASE-1.15.5.md','docs/releases/RELEASE-1.15.6.md','docs/releases/RELEASE-1.15.7.md','docs/releases/RELEASE-1.15.8.md','docs/releases/RELEASE-1.15.9.md','docs/releases/RELEASE-1.16.0.md','docs/releases/RELEASE-1.16.1.md','docs/releases/RELEASE-1.16.2.md',"docs/releases/RELEASE-$version.md",'.github/CODE_OF_CONDUCT.md')
$paths+=@('.github/CONTRIBUTING.md','.github/SECURITY.md','.github/ISSUE_TEMPLATE/bug.yml')
$paths+=@('.github/ISSUE_TEMPLATE/feature.yml')
foreach($module in 'main','discovery','collection','brightness','display_ui','catalog','storefront','panel_motion','counter','frame_feed','trace','metrics','performance_access','position','bar','orbit','orbit_ui','bridge','artwork','steam','library','panel','themes','issuer','update','grant_public','license','license_net','license/keys','license/prompt','dialog_style'){$paths+="native/src/$module.rs"}
foreach($theme in 1,2){foreach($style in 0..$theme){foreach($tone in 0..2){$paths+="GameDock/Catalog/sample-$theme-$style-$tone.png"}}}
foreach($path in $paths){
 $p=Get-Item -LiteralPath "$root\$path"
 if($p.LinkType){throw "Unexpected link at $path"}
 [IO.Directory]::CreateDirectory((Split-Path "$stage\$path" -Parent))|Out-Null
 [IO.File]::Copy($p.FullName,"$stage\$path")
 # Each staging directory has its own source tree but the dependency cache is shared.
 # Recompile the staged crate even if a prior test run used newer source timestamps.
 if($p.Extension -eq '.rs'){[IO.File]::SetLastWriteTimeUtc("$stage\$path",[DateTime]::UtcNow)}
}
[IO.File]::WriteAllText("$root\.local\stage$suffix.txt",$stage)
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
 if($option -eq '--test-panel' -and @(Get-ChildItem -LiteralPath $case -Filter '*.png').Count -ne 90){throw 'Settings rendering failed'}
 Write-Host "PASS $option"
}
$setupFeatures='installer'
$env:GAMEDOCK_FRAMES_HASH=$null
$env:GAMEDOCK_FRAMES_EXE=$null
if ($FrameMonitor) {
 if ($FrameView) {throw 'Select only one frame backend'}
 & "$stage\tools\Build-FrameMonitor.ps1" -OutDir $work
 $env:GAMEDOCK_FRAMES_EXE="$work\GameDock-Frames.exe"
 Protect-GameDockFile $env:GAMEDOCK_FRAMES_EXE
 $env:GAMEDOCK_FRAMES_HASH=(Get-FileHash $env:GAMEDOCK_FRAMES_EXE).Hash.ToLowerInvariant()
 $setupFeatures='installer,monitor'
}
Push-Location -LiteralPath "$stage\native"
try{
 cargo clippy --release --locked @features --tests -- -D warnings
 if($LASTEXITCODE){throw 'Dock or test lint failed'}
 cargo test --release --locked @features
 if($LASTEXITCODE){throw 'Native tests failed'}
 if ($TestFrameEvents) {
   if (!$FrameMonitor) {throw 'Frame event test requires the release tools'}
   $env:GAMEDOCK_FRAME_TEST="$work\FrameTest.exe"
   cargo test --release --locked trace::tests::live_flip -- --ignored --nocapture
   if($LASTEXITCODE){throw 'Windows frame events test failed'}
 }
 cargo rustc --release --locked @features --bin gamedock-native -- -C target-feature=+crt-static -C "link-arg=$target\GameDock.res" -C "link-arg=delayimp.lib" -C "link-arg=/DELAYLOAD:dxva2.dll" -C "link-arg=/DELAYLOAD:gdiplus.dll" -C "link-arg=/DELAYLOAD:comdlg32.dll" -C "link-arg=/DELAYLOAD:winhttp.dll" -C "link-arg=/DELAYLOAD:ncrypt.dll" -C "link-arg=/DELAYLOAD:crypt32.dll" -C "link-arg=/DELAYLOAD:netapi32.dll"
 if($LASTEXITCODE){throw 'Dock build failed'}
 $hostFile="$work\GameDock.exe"
 Copy-Item -LiteralPath "$target\release\gamedock-native.exe" -Destination $hostFile
 Protect-GameDockFile $hostFile
 $env:GAMEDOCK_PAYLOAD=$hostFile
 foreach($arg in '--check','--check-host','--check-performance','--check-notifications','--test-panel','--test-activation'){Invoke-GameDockTest $hostFile $arg}
 cargo clippy --release --locked --features $setupFeatures --bin GameDockSetup -- -D warnings
 if($LASTEXITCODE){throw 'Installer lint failed'}
 cargo rustc --release --locked --features $setupFeatures --bin GameDockSetup -- -C target-feature=+crt-static -C "link-arg=$target\Setup.res"
 if($LASTEXITCODE){throw 'Setup build failed'}
 $setup="$out\GameDock-Setup-$version.exe"
 Copy-Item -LiteralPath "$target\release\GameDockSetup.exe" -Destination $setup -Force
 Protect-GameDockFile $setup
 foreach($file in $hostFile,$setup){if((Get-Item -LiteralPath $file).VersionInfo.FileVersion -ne "$version.0"){throw 'Version mismatch'}}
 Invoke-GameDockTest $setup '--test-install'
}finally{Pop-Location;if($TestSignature){$testCert.Dispose();$rsa.Dispose()}}
$source="$out\GameDock-$version-source.zip"
if(Test-Path -LiteralPath $source){Remove-Item -LiteralPath $source}
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$source)
$checks=foreach($file in $setup,$source){(Get-FileHash -Algorithm SHA256 -LiteralPath $file).Hash.ToLowerInvariant()+'  '+(Split-Path $file -Leaf)}
[IO.File]::WriteAllLines("$out\SHA256SUMS.txt",[string[]]$checks,[Text.Encoding]::ASCII)
$checks
