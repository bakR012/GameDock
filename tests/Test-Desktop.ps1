param([string]$Source = (Join-Path $PSScriptRoot '..\GameDock'),
      [string]$OutDir = (Join-Path $PSScriptRoot '..\.local\desktop'),
      [int]$Seconds = 0, [int]$Warmup = 3, [switch]$Baseline,[switch]$PrivateArt,[switch]$LocalLibrary)
$ErrorActionPreference='Stop'
$src=(Resolve-Path -LiteralPath $Source).Path
$root=Split-Path $src -Parent
$out=[IO.Directory]::CreateDirectory($OutDir).FullName
$fx="$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
$refs=@("System.Security","System.ServiceProcess","System.IO.Compression","Microsoft.CSharp","System.Drawing","System.Windows.Forms","System.Xaml","WPF\PresentationCore","WPF\PresentationFramework","WPF\WindowsBase","WPF\UIAutomationClient","WPF\UIAutomationTypes","System.Web.Extensions","System.Xml.Linq") | ForEach-Object {"/reference:$fx\$_.dll"}
$files=(Get-ChildItem -LiteralPath $src -Filter *.cs | Where-Object Name -notin @('Distribution.cs','UpdateChecks.cs','GameDock.cs')).FullName
# Build a private test entry point with no tray, launch, startup update, preferences or automatic library scan.
$code=[IO.File]::ReadAllText("$src\GameDock.cs")
$mark='if (host != this) return;'
$loaded=$code.IndexOf('Loaded += delegate {', $code.IndexOf('GameDock(GameDock owner'))
if ($loaded -lt 0 -or $code.IndexOf($mark,$loaded) -lt 0) { throw 'Unexpected dock constructor' }
$code=$code.Insert($code.IndexOf($mark,$loaded),'if (DesktopChecks.Sandbox) return; ')
$code=$code.Replace('var area = WorkArea;', 'var area = DesktopChecks.Sandbox ? new Rect(-15000,-15000,1920,1080) : WorkArea;')
$code=$code.Replace('if(art!=null && source!=null) await GameArtwork.RememberLocal','if(!DesktopChecks.Sandbox && art!=null && source!=null) await GameArtwork.RememberLocal')
$code=$code.Replace('useTray = Preference("TrayAccess",0,0,1) == 1;', 'useTray = false;')
$code=$code.Replace('if(LivePreview)return;', 'if(DesktopChecks.Sandbox || LivePreview)return;')
[IO.File]::WriteAllText("$out\DockUnderTest.cs",$code)
$defines=if($Baseline){'/define:BASELINE'}else{'/define:DESKTOP_CHECKS'}
$assets=@(Get-ChildItem -Path "$src\Catalog\sample-*.png" -ErrorAction SilentlyContinue | ForEach-Object {"/resource:$($_.FullName),$($_.Name)"})
if($PrivateArt -or $Baseline){$assets+="/resource:$src\Aquarium.png,GameDock.Aquarium.png"}
if($PrivateArt){$assets+="/resource:$root\.local\paid\pixel-forge.json,GameDock.Forge.json";$defines+=",PRIVATE_ART"}
& "$fx\csc.exe" /nologo /codepage:65001 /target:exe /optimize+ /main:DesktopChecks $defines "/out:$out\DesktopChecks.exe" $refs "/resource:$root\LICENSE,GameDock.LICENSE" "/resource:$src\GameDock-White.ico,GameDock.WhiteGlyph.ico" "/resource:$src\Minecraft.png,GameDock.Minecraft.png" $assets $files "$out\DockUnderTest.cs" "$PSScriptRoot\DesktopChecks.cs"
if($LASTEXITCODE) {throw 'UI checks did not compile'}
& "$out\DesktopChecks.exe" $out $Seconds $Warmup ([int]$LocalLibrary.IsPresent)
if($LASTEXITCODE){throw 'UI checks failed'}
