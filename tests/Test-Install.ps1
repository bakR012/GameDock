param([Parameter(Mandatory)][string]$Build,[string]$Previous)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$fx="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
$out=[IO.Directory]::CreateDirectory("$root\.local\install").FullName
& "$fx\csc.exe" /nologo /codepage:65001 /main:InstallChecks /optimize+ "/out:$out\InstallChecks.exe" "/reference:$fx\Microsoft.CSharp.dll" "/reference:$fx\System.Drawing.dll" "/reference:$fx\System.Windows.Forms.dll" "/reference:$fx\System.ServiceProcess.dll" "$root\GameDock\FpsSetup.cs" "$root\GameDock\Distribution.cs" "$PSScriptRoot\InstallChecks.cs"
if($LASTEXITCODE){throw 'Install checks did not compile'}
$files=@((Resolve-Path "$Build\GameDock-Setup.exe").Path,(Resolve-Path "$Build\GameDock\GameDock.exe").Path)
if($Previous){$files+=(Resolve-Path -LiteralPath $Previous).Path}
& "$out\InstallChecks.exe" $files
if($LASTEXITCODE){throw 'Install checks failed'}
