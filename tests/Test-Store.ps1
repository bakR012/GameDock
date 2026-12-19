$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$fx="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
$dir=[IO.Directory]::CreateDirectory("$root\.local\receipts").FullName
$prev=$env:GD_FIXTURES
try {
  $env:GD_FIXTURES=$dir
  & node --test "$root\store\service.test.mjs"
  if($LASTEXITCODE){throw 'Issuer tests failed'}
} finally { $env:GD_FIXTURES=$prev }
foreach ($mode in 'STORE_LIVE','STORE_SANDBOX'){
  & "$fx\csc.exe" /nologo /optimize+ /codepage:65001 "/define:$mode" "/out:$dir\$mode.exe" "/reference:$fx\System.Security.dll" "/reference:$fx\System.Xaml.dll" "/reference:$fx\System.Web.Extensions.dll" "/reference:$fx\WPF\WindowsBase.dll" "/reference:$fx\WPF\PresentationCore.dll" "$root\GameDock\AppearanceStore.cs" "$root\GameDock\StoreConfig.cs" "$PSScriptRoot\ReceiptChecks.cs"
  if($LASTEXITCODE){throw 'Receipt tests did not compile'}
  & "$dir\$mode.exe" $dir
  if($LASTEXITCODE){throw 'Receipt tests failed'}
}
