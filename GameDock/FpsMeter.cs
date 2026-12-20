using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Microsoft.Win32;

internal static class FpsWindows {
    internal delegate void FocusEvent(IntPtr hook,uint ev,IntPtr window,int obj,int child,uint thread,uint time);
    [DllImport("user32")] internal static extern IntPtr SetWinEventHook(uint first,uint last,IntPtr module,FocusEvent callback,uint pid,uint thread,uint flags);
    [DllImport("user32")] internal static extern bool UnhookWinEvent(IntPtr hook);
    [DllImport("user32")] internal static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] internal static extern uint GetWindowThreadProcessId(IntPtr hwnd,out int pid);
    [DllImport("user32",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr window,StringBuilder name,int length);
    delegate bool ChildCallback(IntPtr window,IntPtr unused);
    [DllImport("user32")] static extern bool EnumChildWindows(IntPtr window,ChildCallback callback,IntPtr unused);
    internal static int RenderingPid(IntPtr window) {
        int owner;GetWindowThreadProcessId(window,out owner);
        if(owner==0) return 0;
        var name=new StringBuilder(96);GetClassName(window,name,name.Capacity);
        if(name.ToString()!="ApplicationFrameWindow") return owner;
        int result=owner;
        EnumChildWindows(window,delegate(IntPtr child,IntPtr unused) {
            name.Clear();GetClassName(child,name,name.Capacity);
            if(name.ToString()!="Windows.UI.Core.CoreWindow") return true;
            int pid;GetWindowThreadProcessId(child,out pid);
            if(pid==0 || pid==owner) return true;
            result=pid;return false;
        },IntPtr.Zero);
        return result;
    }
    [DllImport("user32",CharSet=CharSet.Unicode)] internal static extern int GetWindowText(IntPtr hwnd,StringBuilder buffer,int size);
    [DllImport("kernel32")] static extern IntPtr OpenProcess(uint access,bool inherit,int pid);
    [DllImport("kernel32",CharSet=CharSet.Unicode)] static extern bool QueryFullProcessImageName(IntPtr process,uint flags,StringBuilder path,ref int size);
    [DllImport("kernel32")] static extern bool CloseHandle(IntPtr handle);
    internal static string ImagePath(int pid) {
        var h=OpenProcess(0x1000,false,pid);
        if(h==IntPtr.Zero) return null;
        try {
            int length=512; var path=new StringBuilder(length);
            if(QueryFullProcessImageName(h,0,path,ref length)) return path.ToString();
            length=32768;path.EnsureCapacity(length);
            return QueryFullProcessImageName(h,0,path,ref length)?path.ToString():null;
        } finally {CloseHandle(h);}
    }
    [StructLayout(LayoutKind.Sequential)] internal struct Point {internal int X,Y;}
    [StructLayout(LayoutKind.Sequential)] internal struct Rect {internal int Left,Top,Right,Bottom;}
    [StructLayout(LayoutKind.Sequential)] struct MonitorInfo {internal int Size;internal Rect Bounds,Work;internal uint Flags;}
    [DllImport("user32")] static extern IntPtr MonitorFromWindow(IntPtr window,uint flags);
    [DllImport("user32",EntryPoint="GetMonitorInfoW")] static extern bool GetMonitorInfo(IntPtr monitor,ref MonitorInfo info);
    [DllImport("user32")] static extern bool IsIconic(IntPtr window);
    internal static bool MonitorArea(IntPtr window,out Rect area){
        var info=new MonitorInfo{Size=Marshal.SizeOf(typeof(MonitorInfo))};
        bool ok=GetMonitorInfo(MonitorFromWindow(window,2),ref info);
        area=info.Bounds;return ok;
    }
    internal static bool GameArea(IntPtr window,out Rect viewport) {
        viewport=new Rect();
        if(window==IntPtr.Zero || IsIconic(window) || !GetClientRect(window,out viewport))return false;
        var a=new Point();var b=new Point{X=viewport.Right,Y=viewport.Bottom};
        if(!ClientToScreen(window,ref a) || !ClientToScreen(window,ref b))return false;
        var monitor=new MonitorInfo{Size=Marshal.SizeOf(typeof(MonitorInfo))};
        if(!GetMonitorInfo(MonitorFromWindow(window,0),ref monitor))return false;
        viewport=new Rect{Left=Math.Max(monitor.Bounds.Left,a.X),Top=Math.Max(monitor.Bounds.Top,a.Y),
            Right=Math.Min(monitor.Bounds.Right,b.X),Bottom=Math.Min(monitor.Bounds.Bottom,b.Y)};
        return viewport.Right-viewport.Left>=120 && viewport.Bottom-viewport.Top>=64;
    }
    internal static bool FullscreenClient(IntPtr window,out Rect viewport) {
        viewport=new Rect();
        if(window==IntPtr.Zero || IsIconic(window) || !GetClientRect(window,out viewport)) return false;
        var origin=new Point();var end=new Point {X=viewport.Right,Y=viewport.Bottom};
        if(!ClientToScreen(window,ref origin) || !ClientToScreen(window,ref end)) return false;
        viewport=new Rect {Left=origin.X,Top=origin.Y,Right=end.X,Bottom=end.Y};
        var info=new MonitorInfo {Size=Marshal.SizeOf(typeof(MonitorInfo))};
        if(!GetMonitorInfo(MonitorFromWindow(window,0),ref info)) return false;
        return CoversMonitor(viewport,info.Bounds,Style(window,-16));
    }
    internal static bool CoversMonitor(Rect client,Rect monitor,int style) {
        const int Caption=0x00c00000;
        return (style&Caption)!=Caption && client.Right>client.Left && client.Bottom>client.Top &&
            client.Left==monitor.Left && client.Top==monitor.Top && client.Right==monitor.Right && client.Bottom==monitor.Bottom;
    }
    internal static string WindowClass(IntPtr window) {
        var name=new StringBuilder(96);GetClassName(window,name,name.Capacity);return name.ToString();
    }
    [DllImport("user32")] internal static extern bool ClientToScreen(IntPtr h,ref Point p);
    [DllImport("user32")] internal static extern bool GetClientRect(IntPtr h,out Rect r);
    [DllImport("user32")] internal static extern bool GetWindowRect(IntPtr h,out Rect r);
    [DllImport("user32",EntryPoint="GetWindowLongW")] internal static extern int Style(IntPtr h,int index);
    [DllImport("user32",EntryPoint="SetWindowLongW")] internal static extern int Style(IntPtr h,int index,int value);
    [DllImport("user32")] internal static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
    [DllImport("user32")] static extern IntPtr GetWindow(IntPtr window,uint command);
    internal static bool IsAbove(IntPtr overlay,IntPtr game) {
        // Walk toward the front of the Z order. Bound the walk because windows
        // can disappear or be reordered while the display mode changes.
        for(int i=0;i<8192 && game!=IntPtr.Zero;i++) {
            game=GetWindow(game,3); // GW_HWNDPREV
            if(game==overlay) return true;
        }
        return false;
    }
}

internal sealed class FpsLaunch {
    internal readonly string PathHint,Title;
    internal readonly int RootPid;
    internal readonly long Birth;
    readonly string directory,gameRoot;
    internal FpsLaunch(string path,string title,Process root) {
        PathHint=path;Title=GameArtwork.Normalize(title);
        if(!String.IsNullOrEmpty(path) && Path.IsPathRooted(path) && path.EndsWith(".exe",StringComparison.OrdinalIgnoreCase) &&
            !GameScan.IsLauncher(path)) {
            directory=Path.GetDirectoryName(path);
            gameRoot=InstallRoot(directory,Title);
        }
        if(root!=null) try {RootPid=root.Id;Birth=root.StartTime.ToUniversalTime().Ticks;} catch(Exception) {}
    }
    static string InstallRoot(string directory,string title) {
        if(String.IsNullOrEmpty(directory)) return null;
        // Steam's per-game directory is authoritative even when the store title
        // and executable names differ. Stop at the common library boundary.
        for(var d=new DirectoryInfo(directory);d.Parent!=null;d=d.Parent) {
            if(d.Parent.Name.Equals("common",StringComparison.OrdinalIgnoreCase) && d.Parent.Parent!=null &&
                d.Parent.Parent.Name.Equals("steamapps",StringComparison.OrdinalIgnoreCase)) return d.FullName;
            if(title.Length>=3 && GameArtwork.Normalize(d.Name)==title) return d.FullName;
        }
        return null;
    }
    internal bool Matches(string path,string title,int pid,Lazy<Dictionary<uint,uint>> ancestry=null) {
        if(String.Equals(path,PathHint,StringComparison.OrdinalIgnoreCase)) return true;
        if(Title.Length>=3 && (GameArtwork.Normalize(title)==Title || GameArtwork.Normalize(Path.GetFileNameWithoutExtension(path))==Title)) return true;
        if(gameRoot!=null && path.StartsWith(gameRoot+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase)) return true;
        if(!String.IsNullOrEmpty(directory) && path.StartsWith(directory+Path.DirectorySeparatorChar,StringComparison.OrdinalIgnoreCase) &&
            path.IndexOf(@"\Binaries\",directory.Length,StringComparison.OrdinalIgnoreCase)>=0 &&
            path.EndsWith("-Shipping.exe",StringComparison.OrdinalIgnoreCase)) return true;
        return RootPid!=0 && Birth!=0 && Descendant(pid,ancestry);
    }
    [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)] struct Entry {
        internal uint Size,Usage,Pid; internal UIntPtr Heap;internal uint Module,Threads,Parent;internal int Priority;internal uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=260)] internal string Exe;
    }
    [DllImport("kernel32")] static extern IntPtr CreateToolhelp32Snapshot(uint flags,uint pid);
    [DllImport("kernel32",CharSet=CharSet.Unicode)] static extern bool Process32First(IntPtr snapshot,ref Entry item);
    [DllImport("kernel32",CharSet=CharSet.Unicode)] static extern bool Process32Next(IntPtr snapshot,ref Entry item);
    [DllImport("kernel32")] static extern bool CloseHandle(IntPtr h);
    internal static Dictionary<uint,uint> Parents() {
        var parents=new Dictionary<uint,uint>();var snapshot=CreateToolhelp32Snapshot(2,0);
        if(snapshot==new IntPtr(-1)) return parents;
        try {
            var item=new Entry {Size=(uint)Marshal.SizeOf(typeof(Entry))};
            if(Process32First(snapshot,ref item)) do {parents[item.Pid]=item.Parent;} while(Process32Next(snapshot,ref item));
        } finally {CloseHandle(snapshot);}
        return parents;
    }
    bool Descendant(int pid,Lazy<Dictionary<uint,uint>> ancestry) {
        try {
            using(var game=Process.GetProcessById(pid)) if(game.StartTime.ToUniversalTime().Ticks<Birth) return false;
            try {using(var root=Process.GetProcessById(RootPid)) if(root.StartTime.ToUniversalTime().Ticks!=Birth) return false;}
            catch(ArgumentException) {} // Some bootstrappers exit as soon as their child opens.
            if(pid==RootPid) return true;
            var parents=ancestry==null?Parents():ancestry.Value;
            uint id=(uint)pid;
            for(int i=0;i<24 && parents.TryGetValue(id,out id);i++) if(id==(uint)RootPid) return true;
        } catch(ArgumentException) {} catch(InvalidOperationException) {} catch(System.ComponentModel.Win32Exception) {}
        return false;
    }
}

partial class GameDock {
    bool fpsEnabled=Preference("FpsEnabled",0,0,1)==1;
    int fpsCorner=Preference("FpsCorner",0,0,1);
    readonly string[] fpsLegacy=ReadSetting(prefs,"FpsGames",null) as string[] ?? new string[0];
    readonly List<FpsLaunch> fpsLaunches=new List<FpsLaunch>();
    IntPtr fpsWindow;
    int fpsPid;
    int rejectedPid;
    IntPtr rejectedWindow;
    string rejectedTitle;
    long rejectedUntil;
    FpsHud fpsHud;
    DispatcherTimer fpsTimer;
    FpsSession fpsSession;
    Task lastCapture;
    bool fpsForceConsent,fpsConfiguring;
    string fpsFailure;
    void RefreshFpsSettings() {if(settingsWindow!=null && settingsPage==2 && !minecraftDetails) DrawSettings();}
    void RememberFpsLaunch(string path,string title,Process root) {
        if((!fpsEnabled && !gameMode) || closing) return;
        rejectedUntil=0;
        fpsLaunches.RemoveAll(l=>Paths.Equals(l.PathHint,path) && l.Title==GameArtwork.Normalize(title));
        fpsLaunches.Insert(0,new FpsLaunch(path,title,root));
        if(fpsLaunches.Count>12) fpsLaunches.RemoveAt(12);
        QueueGameFocus();
    }
    static bool FpsLaunchTarget(string target) {return !String.IsNullOrEmpty(target) && (target.EndsWith(".exe",StringComparison.OrdinalIgnoreCase) || target.StartsWith("steam://",StringComparison.OrdinalIgnoreCase) || target.StartsWith("com.epicgames.launcher:",StringComparison.OrdinalIgnoreCase) || target.StartsWith("uplay:",StringComparison.OrdinalIgnoreCase));}
    internal static bool LeagueMatch(string path,string title,string windowClass) {
        if(!String.IsNullOrEmpty(path)) {
            if(path.EndsWith(@"\Game\League of Legends.exe",StringComparison.OrdinalIgnoreCase)) return true;
            if(!String.Equals(Path.GetFileName(path),"League of Legends.exe",StringComparison.OrdinalIgnoreCase)) return false;
        }
        return String.Equals(windowClass,"RiotWindowClass",StringComparison.Ordinal) &&
            (String.Equals(title,"League of Legends (TM) Client",StringComparison.OrdinalIgnoreCase) ||
             String.Equals(title,"League of Legends",StringComparison.OrdinalIgnoreCase));
    }
    bool FpsGame(int pid,string title,IntPtr window) {
        var path=FpsWindows.ImagePath(pid);
        if(LeagueMatch(path,title,FpsWindows.WindowClass(window))) return true;
        if(String.IsNullOrEmpty(path)) {
            string key=GameArtwork.Normalize(title);
            if(key=="leagueoflegends" || key=="leagueoflegendstmclient") return false;
            return key.Length>=3 && (fpsLaunches.Any(l=>l.Title==key) || detected.Games.Values.Any(g=>GameArtwork.Normalize(g.Title)==key));
        }
        if(GameScan.IsLauncher(path) || Paths.Equals(path,typeof(GameDock).Assembly.Location)) return false;
        string file=Path.GetFileNameWithoutExtension(path);
        if(NonGameProcesses.Contains(file)) return false;
        if(fpsLegacy.Contains(path,Paths) || detected.Games.Values.Any(g=>Paths.Equals(path,g.Proof) || Paths.Equals(path,g.Target))) return true;
        if(!automatic && manualGames.Values.Any(g=>!g.LauncherOnly && Paths.Equals(path,g.Target))) return true;
        if((Paths.Equals(file,"javaw") || Paths.Equals(file,"java")) &&
            System.Text.RegularExpressions.Regex.IsMatch(title,@"^Minecraft(?:$|[\s*:-])",System.Text.RegularExpressions.RegexOptions.IgnoreCase)) return true;
        var ancestry=new Lazy<Dictionary<uint,uint>>(FpsLaunch.Parents);
        return fpsLaunches.Any(l=>l.Matches(path,title,pid,ancestry));
    }
    bool RecognizeWindow(int pid,IntPtr window) {
        var name=new StringBuilder(256);FpsWindows.GetWindowText(window,name,name.Capacity);
        string title=name.ToString();long now=Stopwatch.GetTimestamp();
        if(now<rejectedUntil && pid==rejectedPid && window==rejectedWindow && title==rejectedTitle) return false;
        if(FpsGame(pid,title,window)) {rejectedUntil=0;return true;}
        rejectedPid=pid;rejectedWindow=window;rejectedTitle=title;rejectedUntil=now+10*Stopwatch.Frequency;
        return false;
    }
    static readonly HashSet<string> NonGameProcesses=new HashSet<string>(new[]{"explorer","chrome","vlc","mpc-hc64","opera","msedge","brave","firefox","discord","steamwebhelper","msedgewebview2","riotclientux","riotclientuxrender","leagueclient","leagueclientux","leagueclientuxrender","gamebar"},StringComparer.OrdinalIgnoreCase);
    [StructLayout(LayoutKind.Explicit,Size=292)]
    struct Timing {
        // Windows SDK dwmapi.h, DWM_TIMING_INFO (pack 1), cFrame.
        [FieldOffset(0)] public uint size;
        [FieldOffset(56)] public ulong frame;
    }
    [DllImport("dwmapi.dll")] static extern int DwmGetCompositionTimingInfo(IntPtr hwnd,ref Timing timing);
    ulong lastFrame;
    long sampledAt;
    double desktopRate;
    string foregroundApp="";
    readonly StringBuilder mediaTitle=new StringBuilder(512);
    internal static bool VideoFullscreen(bool full,string app,string title) {
        if(!full)return false;
        switch(app){
            case "vlc":case "mpv":case "mpc-hc":case "mpc-hc64":case "mpc-be":case "mpc-be64":
            case "potplayermini64":case "wmplayer":case "microsoft.media.player":case "video.ui":return true;
            case "msedge":case "chrome":case "firefox":case "opera":case "brave":case "vivaldi":case "arc":
                return new[]{" - YouTube"," – YouTube"," - Vimeo"," - Twitch","Netflix","Disney+","Prime Video"}
                    .Any(site=>title.IndexOf(site,StringComparison.OrdinalIgnoreCase)>=0);
            default:return false;
        }
    }
    double DesktopRate(long now) {
        if(sampledAt!=0 && now-sampledAt<Stopwatch.Frequency/4)return desktopRate;
        var t=new Timing{size=292};
        if(DwmGetCompositionTimingInfo(IntPtr.Zero,ref t)!=0){sampledAt=0;return desktopRate=-1;}
        desktopRate=sampledAt!=0 && t.frame>=lastFrame?
            (t.frame-lastFrame)*(double)Stopwatch.Frequency/(now-sampledAt):-1;
        lastFrame=t.frame;sampledAt=now;
        return desktopRate;
    }
    void ReleaseCapture(){
        if(fpsSession!=null){
            lastCapture=fpsSession.Completion;
            fpsSession.Dispose();fpsSession=null;
        }
    }
    void FollowGame(IntPtr window,int pid) {
        if(!fpsEnabled || closing || window==IntPtr.Zero){
            if(fpsTimer!=null){fpsTimer.Stop();fpsTimer=null;}
            if(fpsHud!=null){fpsHud.Close();fpsHud=null;}
            ReleaseCapture();fpsPid=0;fpsWindow=IntPtr.Zero;sampledAt=0;return;
        }
        if(window!=fpsWindow){
            string path=FpsWindows.ImagePath(FpsWindows.RenderingPid(window));
            foregroundApp=String.IsNullOrEmpty(path)?"":Path.GetFileNameWithoutExtension(path).ToLowerInvariant();
        }
        fpsWindow=window;
        if(pid!=fpsPid){
            ReleaseCapture();fpsPid=pid;
            if(pid>0 && !fpsForceConsent)fpsSession=new FpsSession(pid,lastCapture);
        }
        if(fpsTimer==null){
            fpsTimer=new DispatcherTimer(DispatcherPriority.Background){Interval=TimeSpan.FromMilliseconds(500)};
            fpsTimer.Tick+=delegate{ReadCounter();};fpsTimer.Start();
        }
        ReadCounter();
    }
    void ReadCounter() {
        if(!fpsEnabled || closing || fpsTimer==null)return;
        var foreground=FpsWindows.GetForegroundWindow();
        if(foreground==IntPtr.Zero)return;
        if(foreground!=fpsWindow){QueueGameFocus();return;}
        FpsWindows.Rect bounds;
        if(fpsPid==0 && FpsWindows.FullscreenClient(foreground,out bounds)){
            mediaTitle.Clear();FpsWindows.GetWindowText(foreground,mediaTitle,mediaTitle.Capacity);
            if(VideoFullscreen(true,foregroundApp,mediaTitle.ToString())){
                if(fpsHud!=null && fpsHud.IsVisible)fpsHud.Hide();
                sampledAt=0;return;
            }
        }
        if(fpsSession!=null && fpsSession.RequiresSetup){
            fpsForceConsent=true;ReleaseCapture();RefreshFpsSettings();
        }
        long now=Stopwatch.GetTimestamp();
        double rate=fpsSession==null?0:fpsSession.Reading(now);
        if(rate<=0)rate=DesktopRate(now);
        else {sampledAt=0;fpsFailure=null;}
        if(fpsHud==null)fpsHud=new FpsHud();
        fpsHud.OnMonitor(foreground,rate,fpsCorner==1);
    }
    void StopFps() {
        FollowGame(IntPtr.Zero,0);
        if(!gameMode || closing)fpsLaunches.Clear();
        if(closing && lastCapture!=null && !lastCapture.IsCompleted)lastCapture.Wait(1800);
    }
    async void ConfigureFps() {
        if(fpsConfiguring) return;
        fpsConfiguring=true;RefreshFpsSettings();
        try {
            bool ok=await Task.Run(delegate {
                var info=new ProcessStartInfo(typeof(GameDock).Assembly.Location,"--setup-fps") {Verb="runas",UseShellExecute=true};
                using(var p=Process.Start(info)) {p.WaitForExit();return p.ExitCode==0;}
            });
            if(!ok) throw new IOException();
            fpsForceConsent=false;fpsFailure=null;
            FollowGame(IntPtr.Zero,0);QueueGameFocus();
        } catch(Exception) {fpsFailure=T("لم يكتمل إعداد العداد. يمكنك إعادة المحاولة هنا.","Setup was not completed. You can retry here.");}
        finally {fpsConfiguring=false;if(!closing) RefreshFpsSettings();}
    }
    void DrawFpsSettings(StackPanel body) {
        AddSwitch(body,T("عدّاد الإطارات","FPS counter"),fpsEnabled,delegate(bool on) {
            fpsEnabled=on;SavePreference("FpsEnabled",on?1:0);fpsFailure=null;fpsForceConsent=false;
            if(!on)StopFps();
            WatchGames();DrawSettings();
        },"\uE9D9");
        if(!fpsEnabled)return;
        Detail(body,T("داخل اللعبة يظهر معدل الإطارات، وخارجها تردد الشاشة بوحدة Hz. تشير الشرطة إلى عدم توفر قراءة.","Games show measured FPS. Elsewhere Hz means display refresh rate. A dash means no reading yet."));
        var panel=new StackPanel();
        var label=LabelText(T("مكان الرقم داخل اللعبة","Position in game"),14,true);label.Margin=new Thickness(3,0,3,9);
        panel.Children.Add(label);
        var row=new System.Windows.Controls.Primitives.UniformGrid{Rows=1,FlowDirection=FlowDirection.LeftToRight};
        for(int i=0;i<2;i++) {
            int side=i;
            string title=i==0?T("أعلى اليسار","Top left"):T("أعلى اليمين","Top right");
            var button=SettingButton(title,delegate{
                fpsCorner=side;SavePreference("FpsCorner",side);ReadCounter();DrawSettings();
            },fpsCorner==side);
            var content=new StackPanel();
            var number=FpsHud.Digits();number.Text="120";number.FontSize=12;
            number.TextAlignment=i==0?TextAlignment.Left:TextAlignment.Right;
            var sample=new Border{Background=Color("#24262A"),Width=92,Height=43,CornerRadius=new CornerRadius(7),
                Padding=new Thickness(7,3,7,0),Child=number};
            content.Children.Add(sample);
            content.Children.Add(new TextBlock{Text=title,Margin=new Thickness(0,4,0,0),TextAlignment=TextAlignment.Center});
            button.Content=content;row.Children.Add(button);
        }
        panel.Children.Add(row);
        var card=Surface(panel);card.Padding=new Thickness(12);card.Margin=new Thickness(0,0,0,8);body.Children.Add(card);
        if(fpsForceConsent || (FpsSession.NeedsConsent() && !FpsBroker.Installed())) {
            Detail(body,T("يلزم إذن مسؤول مرة واحدة لقياس الإطارات على هذا الجهاز.","Windows needs one-time administrator approval to measure frames."));
            var setup=SettingButton(T("إعداد العدّاد","Set up counter"),ConfigureFps,false);
            setup.IsEnabled=!fpsConfiguring;body.Children.Add(setup);
        }
        if(fpsFailure!=null)Detail(body,fpsFailure);
    }
}

internal sealed class FpsHud : Window {
    readonly TextBlock number=Digits();
    int lastValue=-2;
    internal static TextBlock Digits() {
        var digits=new TextBlock {FontFamily=new FontFamily("Segoe UI Variable Display, Segoe UI"),FontSize=14,
            FontWeight=FontWeights.SemiBold,Foreground=Brushes.White,VerticalAlignment=VerticalAlignment.Top,
            FlowDirection=FlowDirection.LeftToRight,TextWrapping=TextWrapping.NoWrap};
        System.Windows.Documents.Typography.SetNumeralAlignment(digits,FontNumeralAlignment.Tabular);
        TextOptions.SetTextFormattingMode(digits,TextFormattingMode.Display);
        return digits;
    }
    internal FpsHud() {
        Title="GameDock FPS";WindowStyle=WindowStyle.None;AllowsTransparency=true;ResizeMode=ResizeMode.NoResize;
        Background=Brushes.Transparent;ShowInTaskbar=false;ShowActivated=false;Topmost=true;
        Focusable=false;IsHitTestVisible=false;UseLayoutRounding=true;WindowStartupLocation=WindowStartupLocation.Manual;
        Width=58;Height=24;Left=-12000;Top=-12000;
        number.Margin=new Thickness(2);
        number.Effect=new System.Windows.Media.Effects.DropShadowEffect{BlurRadius=2,ShadowDepth=1,Opacity=.85,Color=Colors.Black};
        Content=number;
        SourceInitialized+=delegate{
            var h=new WindowInteropHelper(this).Handle;
            FpsWindows.Style(h,-20,(FpsWindows.Style(h,-20)&~0x40000)|0x08000000|0x80|0x20);
        };
    }
    internal static int AnchorX(FpsWindows.Rect area,int width,bool right) {
        return right?Math.Max(area.Left,area.Right-width-10):area.Left+10;
    }
    internal void SetNumber(double rate,bool right) {
        int value=rate<0?-1:(int)Math.Min(99999,Math.Round(rate,MidpointRounding.AwayFromZero));
        if(value!=lastValue){number.Text=value<0?"–":value.ToString(CultureInfo.InvariantCulture);lastValue=value;}
        number.TextAlignment=right?TextAlignment.Right:TextAlignment.Left;
    }
    internal void Display(IntPtr game,IntPtr foreground,double rate,bool right) {
        FpsWindows.Rect area;
        if(game!=foreground || rate<=0 || Double.IsNaN(rate) || Double.IsInfinity(rate) || !FpsWindows.GameArea(game,out area)){
            if(IsVisible)Hide();return;
        }
        Place(game,area,rate,right);
    }
    internal void OnMonitor(IntPtr window,double rate,bool right){
        FpsWindows.Rect area;
        if(FpsWindows.MonitorArea(window,out area))Place(window,area,rate,right);
    }
    void Place(IntPtr game,FpsWindows.Rect area,double rate,bool right) {
        FpsWindows.Rect outer;
        SetNumber(rate,right);
        if(!IsVisible){Opacity=0;Show();}
        var h=new WindowInteropHelper(this).Handle;
        if(!FpsWindows.GetWindowRect(h,out outer)){Hide();return;}
        int x=AnchorX(area,outer.Right-outer.Left,right),y=area.Top+10;
        if(outer.Left!=x || outer.Top!=y || Opacity==0 || !FpsWindows.IsAbove(h,game)){
            if(!FpsWindows.SetWindowPos(h,new IntPtr(-1),x,y,0,0,0x11)){Hide();return;}
        }
        if(Opacity==0)Opacity=1;
    }
}

