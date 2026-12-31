param([Parameter(Mandatory)][string]$OutDir)
$ErrorActionPreference='Stop'
# Only the builder downloads the public development files. Never run the installer.
$package = Join-Path $OutDir 'FrameViewSetup.exe'
$hash = '49F2CC4B37AA4E940BD0C30BF6ED686C5EA8A459723E67E3234BE596483DF646'
if (!$env:GAMEDOCK_FRAMEVIEW_PACKAGE) {
    Invoke-WebRequest -Uri 'https://images.nvidia.com/content/geforce/technologies/frameview/FrameView_2.0/FrameViewSetup.exe' -OutFile $package -TimeoutSec 120
} else { $package = $env:GAMEDOCK_FRAMEVIEW_PACKAGE }
if ((Get-FileHash -LiteralPath $package).Hash -ne $hash) {throw 'FrameView SDK package changed. Review before updating the pin.'}
$sdk = Join-Path $OutDir 'sdk'
& "$env:ProgramFiles\7-Zip\7z.exe" e $package "-o$sdk" 'FrameView\SDK\Public_Release\FvSDK.h' 'FrameView\SDK\Public_Release\FvSDK_x64.lib' -y
if ($LASTEXITCODE -or (Get-FileHash "$sdk\FvSDK.h").Hash -ne '8556B14E393028AB0BA7A995F18C1F85CDEF77A99DE564E1B48147BB27051CF8' -or
    (Get-FileHash "$sdk\FvSDK_x64.lib").Hash -ne '146F0B16A28AA64840FF154A801CB10EFAFF209C7D8EC586DD990F845194A794') {throw 'Unexpected FrameView SDK inputs'}
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if(!$vs){throw 'Visual C++ x64 tools required'}
Import-Module "$vs\Common7\Tools\Microsoft.VisualStudio.DevShell.dll"
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
& cl.exe /nologo /O2 /EHsc /MT /std:c++17 "/I$Sdk" "$PSScriptRoot\FrameMonitor.cpp" "$Sdk\FvSDK_x64.lib" "/Fo$OutDir\FrameMonitor.obj" "/Fe$OutDir\GameDock-Frames.exe" /link /Brepro
if($LASTEXITCODE){throw 'Frame monitor build failed'}
& dumpbin.exe /dependents "$OutDir\GameDock-Frames.exe"
& cl.exe /nologo /O2 /EHsc /MT /std:c++17 "$PSScriptRoot\FrameTest.cpp" "/Fo$OutDir\FrameTest.obj" "/Fe$OutDir\FrameTest.exe" d3d11.lib user32.lib
if ($LASTEXITCODE) {throw 'DXGI test workload build failed'}
