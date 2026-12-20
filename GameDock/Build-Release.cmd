@echo off
setlocal
pushd "%~dp0"
set "FX=%SystemRoot%\Microsoft.NET\Framework64\v4.0.30319"
if not exist "%FX%\csc.exe" set "FX=%SystemRoot%\Microsoft.NET\Framework\v4.0.30319"
set "CSC=%FX%\csc.exe"
set "COMMON=/nologo /target:winexe /optimize+ /codepage:65001 /win32icon:GameDock-White.ico"
set "GAME_REFS=/reference:"%FX%\System.Security.dll" /reference:"%FX%\System.ServiceProcess.dll" /reference:"%FX%\System.IO.Compression.dll" /reference:"%FX%\Microsoft.CSharp.dll" /reference:"%FX%\System.Drawing.dll" /reference:"%FX%\System.Windows.Forms.dll" /reference:"%FX%\System.Xaml.dll" /reference:"%FX%\WPF\PresentationCore.dll" /reference:"%FX%\WPF\PresentationFramework.dll" /reference:"%FX%\WPF\WindowsBase.dll" /reference:"%FX%\System.Web.Extensions.dll" /reference:"%FX%\System.Xml.Linq.dll""
set "PREVIEWS="
for %%S in (1 2) do for %%V in (0 1 2) do for %%C in (0 1 2) do if exist "Catalog\sample-%%S-%%V-%%C.png" call set "PREVIEWS=%%PREVIEWS%% /resource:Catalog\sample-%%S-%%V-%%C.png,sample-%%S-%%V-%%C.png"
set "SHELL_SOURCES=DesktopBridge.cs /reference:"%FX%\WPF\UIAutomationClient.dll" /reference:"%FX%\WPF\UIAutomationTypes.dll" SettingsShell.cs DockLifecycle.cs StoreConfig.cs"
set "APP_OUT=GameDock.Desktop.exe"
set "FRAME_RESOURCE=/resource:GameDockFrameMeter.exe,GameDock.FrameService.exe"
if /i "%~1"=="live" (
    set "APP_OUT=GameDock-Live.exe"
    set "FRAME_RESOURCE=/define:GAMEDOCK_LIVE /resource:Aquarium.png,GameDock.Aquarium.png /resource:..\.local\paid\pixel-forge.json,GameDock.Forge.json"
    goto build_app
)
if /i "%~1"=="sandbox" (
    set "APP_OUT=GameDock-Sandbox.exe"
    set "FRAME_RESOURCE=/define:STORE_SANDBOX"
    goto build_app
)
"%CSC%" %COMMON% /out:GameDockFrameMeter.exe /reference:"%FX%\System.ServiceProcess.dll" /main:FrameService FrameService.cs FpsBroker.cs NativeFrames.cs
if errorlevel 1 exit /b 1
set "CHECKS=%TEMP%\GameDock-checks-%RANDOM%-%RANDOM%.exe"
"%CSC%" /nologo /optimize+ /codepage:65001 /out:"%CHECKS%" %GAME_REFS% /resource:..\LICENSE,GameDock.LICENSE /resource:Minecraft.png,GameDock.Minecraft.png /resource:GameDockFrameMeter.exe,GameDock.FrameService.exe FpsSetup.cs FpsBroker.cs FpsMeter.cs NativeFrames.cs FpsSession.cs ProjectInfo.cs MinecraftLauncher.cs SettingsPages.cs %PREVIEWS% %SHELL_SOURCES% AppearanceArt.cs ReefEncounter.cs AppearanceStore.cs AppearanceGallery.cs /main:DiscoveryChecks FrameService.cs GameDock.cs DockPins.cs GameScan.cs GameArtwork.cs DiscoveryChecks.cs FpsLiveCheck.cs
if errorlevel 1 exit /b 1
"%CHECKS%"
set "CHECK_RESULT=%ERRORLEVEL%"
set "RUN_REPLAY=%~1"
if "%GITHUB_ACTIONS%"=="true" set "RUN_REPLAY=replay"
if /i "%RUN_REPLAY%"=="replay" if "%CHECK_RESULT%"=="0" (
    "%CHECKS%" --headless-frames
    if errorlevel 1 exit /b 1
)
if /i "%~1"=="livecheck" if "%CHECK_RESULT%"=="0" (
    "%CHECKS%" --live-fps
    if errorlevel 1 exit /b 1
    "%CHECKS%" --online-icons
    if errorlevel 1 echo ::warning::Live icon lookup unavailable. See the publisher check above.
)
del /q "%CHECKS%"
if not "%CHECK_RESULT%"=="0" exit /b %CHECK_RESULT%
"%CSC%" /nologo /optimize+ /codepage:65001 /out:"%CHECKS%" %GAME_REFS% /main:UpdateChecks UpdateChecks.cs Distribution.cs FpsSetup.cs ProjectInfo.cs
if errorlevel 1 exit /b 1
"%CHECKS%"
set "UPDATE_RESULT=%ERRORLEVEL%"
del /q "%CHECKS%"
if not "%UPDATE_RESULT%"=="0" exit /b %UPDATE_RESULT%
:build_app
"%CSC%" %COMMON% /out:"%APP_OUT%" /resource:GameDock-White.ico,GameDock.WhiteGlyph.ico %GAME_REFS% /resource:..\LICENSE,GameDock.LICENSE /resource:Minecraft.png,GameDock.Minecraft.png %FRAME_RESOURCE% FpsSetup.cs FpsBroker.cs FpsMeter.cs NativeFrames.cs FpsSession.cs ProjectInfo.cs MinecraftLauncher.cs SettingsPages.cs %PREVIEWS% %SHELL_SOURCES% AppearanceArt.cs ReefEncounter.cs AppearanceStore.cs AppearanceGallery.cs GameArtwork.cs GameScan.cs DockPins.cs GameDock.cs
if errorlevel 1 exit /b 1
if /i "%~1"=="live" exit /b 0
if /i "%~1"=="sandbox" exit /b 0
pwsh.exe -NoProfile -File "..\tools\Build-Native.ps1"
if errorlevel 1 exit /b 1
"%CSC%" %COMMON% /out:"..\GameDock-Setup.exe" /resource:GameDock.exe,GameDock.exe /resource:GameDock.Desktop.exe,GameDock.Desktop.exe /reference:"%FX%\Microsoft.CSharp.dll" /reference:"%FX%\System.Drawing.dll" /reference:"%FX%\System.Windows.Forms.dll" /reference:"%FX%\System.ServiceProcess.dll" FpsSetup.cs Distribution.cs
if errorlevel 1 exit /b 1
if not exist "..\Releases\" mkdir "..\Releases" || exit /b 1
powershell.exe -NoProfile -Command "$ErrorActionPreference='Stop'; $setup=Get-Item '..\GameDock-Setup.exe'; $version=([version]$setup.VersionInfo.FileVersion).ToString(3); Copy-Item -LiteralPath $setup.FullName -Destination ('..\Releases\GameDock-Setup-'+$version+'.exe') -Force; Copy-Item -LiteralPath $setup.FullName -Destination '..\Releases\GameDock-Setup.exe' -Force"
exit /b %errorlevel%
