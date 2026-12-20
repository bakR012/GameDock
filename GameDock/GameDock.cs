using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using Microsoft.Win32;
using Forms = System.Windows.Forms;

[assembly: System.Reflection.AssemblyCompany("bakR")]
[assembly: System.Reflection.AssemblyCopyright("© 2026 bakR")]
[assembly: System.Reflection.AssemblyTitle("GameDock")]
[assembly: System.Reflection.AssemblyProduct("GameDock")]
#if GAMEDOCK_LIVE
[assembly: System.Reflection.AssemblyInformationalVersion("Development preview")]
#else
[assembly: System.Reflection.AssemblyFileVersion("1.14.0.0")]
#endif
partial class GameDock : Window {
#if GAMEDOCK_LIVE
    static readonly bool LivePreview=true;
    const string InstanceMutex=@"Local\GameDock.LiveAppearance";
#else
    static readonly bool LivePreview=false;
    const string InstanceMutex=@"Local\GameDock.FolderDock.1";
#endif
    [DllImport("user32.dll", EntryPoint = "GetWindowLongW")]
    static extern int GetWindowLong(IntPtr window, int index);
    [DllImport("user32.dll", EntryPoint = "SetWindowLongW")]
    static extern int SetWindowLong(IntPtr window, int index, int value);

        [ComImport, Guid("56FDF342-FD6D-11d0-958A-006097C9A090"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ITaskbarList {
        void HrInit(); void AddTab(IntPtr hwnd); void DeleteTab(IntPtr hwnd);
    }
    bool showInSwitcher = Preference("ShowInSwitcher",0,0,1)==1;
    static void SetSwitcher(Window window,bool visible) {
        const int extendedStyle = -20, toolWindow = 0x80, appWindow = 0x40000;
        var hwnd = new WindowInteropHelper(window).Handle;
        int style = GetWindowLong(hwnd, extendedStyle);
                SetWindowLong(hwnd, extendedStyle, visible ? (style | appWindow) & ~toolWindow : (style | toolWindow) & ~appWindow);
        if (visible) window.Dispatcher.BeginInvoke(new Action(delegate {
            if (!window.IsVisible) return;
            ITaskbarList list=null;
            try {
                list=(ITaskbarList)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("56FDF344-FD6D-11d0-958A-006097C9A090")));
                list.HrInit(); list.DeleteTab(hwnd);
            } catch(COMException) {} finally {if(list!=null) Marshal.ReleaseComObject(list);}
        }),DispatcherPriority.ApplicationIdle);
    }
    readonly GameDock host;
    readonly List<GameDock> mirrors = new List<GameDock>();
    Forms.Screen screen;
    GameDock settingsAnchor;
    string selectedDisplay = ReadSetting(prefs, "Display", "primary") as string ?? "primary";

    Rect WorkArea {
        get {
            var bounds = screen.WorkingArea;
            var primary = Forms.Screen.PrimaryScreen.Bounds;
            double scale = SystemParameters.PrimaryScreenWidth / primary.Width;
            return new Rect(bounds.Left * scale, bounds.Top * scale, bounds.Width * scale, bounds.Height * scale);
        }
    }
    void AddDisplaySetting(StackPanel body) {
        var screens = Forms.Screen.AllScreens.OrderBy(s => s.DeviceName, Paths).ToArray();
        var choices = new List<string> { T("الشاشة الرئيسية", "Primary display"), T("كل الشاشات", "All displays") };
        var keys = new List<string> { "primary", "all" };
        foreach (var display in screens) {
            keys.Add(display.DeviceName);
            choices.Add(T("شاشة ", "Display ") + display.DeviceName.Substring(display.DeviceName.LastIndexOf('Y') + 1)
                + " (\u200E" + display.Bounds.Width + " × " + display.Bounds.Height + "\u200E)");
        }
        if (!keys.Contains(selectedDisplay)) {
            keys.Add(selectedDisplay);
            choices.Add(T("الشاشة المحفوظة غير متصلة", "Saved display disconnected"));
        }
        ChoiceRow(body,T("الشاشة","Display"),"\uE7F4",choices.ToArray(),keys.IndexOf(selectedDisplay),delegate(int i) {
            try { Registry.SetValue(prefs, "Display", keys[i]); }
            catch (Exception e) { Alert(e.Message); return; }
            selectedDisplay = keys[i];
            ArrangeDisplays();
        });
    }
    void DisplayChanged(object sender, EventArgs e) {
        Dispatcher.BeginInvoke(new Action(delegate {
            if (closing) return;
            ArrangeDisplays();
            if (settingsWindow != null) { KeepSettingsReachable(); DrawSettings(); }
        }));
    }
    void ArrangeDisplays() {
        ArrangeDisplays(Forms.Screen.AllScreens, Forms.Screen.PrimaryScreen);
    }
    void ArrangeDisplays(Forms.Screen[] screens, Forms.Screen primary) {
        screen = screens.FirstOrDefault(s => Paths.Equals(s.DeviceName, selectedDisplay)) ?? primary;
        var extra = screens.Where(s => selectedDisplay == "all" && !Paths.Equals(s.DeviceName, screen.DeviceName)).ToArray();
        foreach (var dock in mirrors.ToArray()) {
            var display = extra.FirstOrDefault(s => Paths.Equals(s.DeviceName, dock.screen.DeviceName));
            if (display != null) { dock.screen = display; dock.Fit(); dock.Position(); continue; }
            if (settingsAnchor == dock) settingsAnchor = this;
            mirrors.Remove(dock); dock.Close();
        }
        foreach (var display in extra) {
            if (mirrors.Any(d => Paths.Equals(d.screen.DeviceName, display.DeviceName))) continue;
            var dock = new GameDock(this, display);
            mirrors.Add(dock);
            dock.folder = folder;
            dock.Show();
            dock.RenderEntries(entries, false);
            dock.Position();
        }
        Fit(); Position();
        if(gaming)ApplyGameVisibility();
        QueueGameFocus();
    }
    void SyncMirrors(string setting) {
        if(setting=="DockScene" || setting=="ForgePalette" || setting=="ForgeMetal")return; // RefreshScenes also rebuilds slot frames.
        foreach (var dock in mirrors) {
            dock.useTray = useTray; dock.english = english; dock.edge = edge;
            dock.theme = theme; dock.gradient = gradient; dock.visibleCount = visibleCount;
            for (int i = 0; i < colors.Length; i++) {
                dock.colors[i].Hue = colors[i].Hue; dock.colors[i].Saturation = colors[i].Saturation;
                dock.colors[i].Brightness = colors[i].Brightness;
            }
            if (setting == "DockEdge" || setting == "English" || setting == "TrayAccess") {
                dock.SetEdgeLayout(); dock.RenderEntries(entries, false); dock.Position();
            } else if (setting == "VisibleCount") dock.Fit();
            else dock.ApplyTheme();
        }
    }
    readonly Canvas icons = new Canvas();
    string[] entries = new string[0];
    readonly Dictionary<int,Button> visibleTiles = new Dictionary<int,Button>();
    int firstTile = -1, lastTile = -1;
    readonly ScrollViewer strip = new ScrollViewer();
    readonly DispatcherTimer timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(240) };
    readonly string settings = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "GameDock", "folder.txt");
    string folder = "";
    FileSystemWatcher watcher;
    int folderRefreshPending;
    bool closing;
    Forms.NotifyIcon tray;
    readonly StackPanel access = new StackPanel { Orientation = Orientation.Horizontal };
    System.Drawing.Icon logo,updateLogo;
    Window settingsWindow;
    bool english, useTray;
    string T(string ar, string en) { return english ? en : ar; }
    const string runKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    const int Slot = 52;
    const string prefs = @"HKEY_CURRENT_USER\Software\GameDock";
    readonly Border shell = new Border();
    readonly Stopwatch motion = new Stopwatch();
    double targetOffset, scrollPosition;
    int visibleCount = 12;
    int theme;
    bool gradient = Preference("Gradient",1,0,1) == 1;
    int activeColor;
    sealed class DockColor {
        public readonly string Key;
        public int Hue, Saturation, Brightness;
        public DockColor(string key,int hue,int saturation,int brightness,int neutralBrightness) {
            Key = key;
            bool customized = new[] { "Hue", "Saturation", "Brightness" }.Any(
                part => ReadSetting(prefs,key+part,null) != null);
            if (!customized) { hue = 0; saturation = 0; brightness = neutralBrightness; }
            Hue = Preference(key+"Hue",hue,0,360);
            Saturation = Preference(key+"Saturation",saturation,0,100);
            Brightness = Preference(key+"Brightness",brightness,0,100);
        }
        public System.Windows.Media.Color Rgb(byte alpha) {
            double h = (Hue % 360)/60.0, v = Brightness/100.0;
            double c = v*Saturation/100.0, x = c*(1-Math.Abs(h%2-1)), m = v-c;
            double r=0,g=0,b=0;
            switch ((int)h) {
                case 0: r=c; g=x; break;
                case 1: r=x; g=c; break;
                case 2: g=c; b=x; break;
                case 3: g=x; b=c; break;
                case 4: r=x; b=c; break;
                default: r=c; b=x; break;
            }
            return System.Windows.Media.Color.FromArgb(alpha,(byte)Math.Round((r+m)*255),
                (byte)Math.Round((g+m)*255),(byte)Math.Round((b+m)*255));
        }
    }
    readonly DockColor[] colors = { new DockColor("Color1",253,47,35,92),new DockColor("Color2",192,75,38,52) };
    Brush panelPaint, outlinePaint, labelPaint;
    static object ReadSetting(string key, string name, object fallback) {
        try { return Registry.GetValue(key, name, fallback); }
        catch (System.Security.SecurityException) { return fallback; }
        catch (UnauthorizedAccessException) { return fallback; }
    }
    static int Preference(string name, int fallback, int min, int max) {
        object value = ReadSetting(prefs, name, fallback);
        return value is int ? Math.Max(min, Math.Min(max, (int)value)) : fallback;
    }
    void SavePreference(string name, int value) {
        if(LivePreview)return;
        try { Registry.SetValue(prefs, name, value, RegistryValueKind.DWord); if (host == this) SyncMirrors(name); }
        catch (Exception e) { Alert(T("تعذّر حفظ الإعداد.", "Could not save this setting.") + "\n" + e.Message); }
    }
    void ApplyTheme() {
        if (theme == 2) {
            var first = colors[0].Rgb(224);
            panelPaint = gradient ? (Brush)new LinearGradientBrush(first,colors[1].Rgb(224),Side ? 90 : 0)
                : new SolidColorBrush(first);
        } else panelPaint = Color(theme == 0 ? "#73212121" : "#F0141414");
        outlinePaint = Color(theme == 2 ? "#80EEEEEE" : theme == 1 ? "#64666666" : "#80DDDDDD");
        labelPaint = Brushes.White;
        if(theme==3){
            bool light=LightWindows;
            var accent=WindowsAccent();
            panelPaint=Tint(light?"#F7F7F8":"#242426",accent,light?.07:.095,244);
            outlinePaint=Tint(light?"#FFFFFF":"#CBCBD0",accent,.12,light?(byte)186:(byte)50);
            labelPaint=light?Color("#22242A"):Brushes.White;
            if(SystemParameters.HighContrast) {
                panelPaint=SystemColors.WindowBrush;outlinePaint=SystemColors.WindowTextBrush;labelPaint=SystemColors.WindowTextBrush;
            }
        }
        if(standardPreview!=null)standardPreview.Background=panelPaint;
        shell.Background = Scene==2?Brushes.Transparent:panelPaint;
        shell.BorderThickness=new Thickness(Scene==0?1:0);
        shell.BorderBrush = Scene==0?outlinePaint:null;
        PaintScene();
    }
    static System.Windows.Media.Color CaptionColor(System.Windows.Media.Color c) {
        return System.Windows.Media.Color.FromArgb(248,(byte)(c.R/3),(byte)(c.G/3),(byte)(c.B/3));
    }
    readonly StackPanel row = new StackPanel();
    Dock edge = (Dock)Preference("DockEdge",(int)Dock.Bottom,0,3);
    bool Side { get { return edge == Dock.Left || edge == Dock.Right; } }
    int TileHeight { get { return Scene==2?Slot:49; } }
    int Step { get { return Side ? TileHeight : Slot; } }
    double ScrollOffset { get { return Side ? strip.VerticalOffset : strip.HorizontalOffset; } }
    double ScrollLimit { get { return Side ? strip.ScrollableHeight : strip.ScrollableWidth; } }
    double Along(Point pt) { return Side ? pt.Y : pt.X; }
    void ScrollTo(double offset) {
        if (Side) strip.ScrollToVerticalOffset(offset); else strip.ScrollToHorizontalOffset(offset);
    }
    void SetEdgeLayout() {
        StopScroll(); ClearMarker();
        row.Orientation = access.Orientation = Side ? Orientation.Vertical : Orientation.Horizontal;
        strip.VerticalScrollBarVisibility = Side ? ScrollBarVisibility.Hidden : ScrollBarVisibility.Disabled;
        strip.HorizontalScrollBarVisibility = Side ? ScrollBarVisibility.Disabled : ScrollBarVisibility.Hidden;
        ApplyTheme(); ApplyAccess();
    }
    int overflowKey=-1;
    void UpdateOverflow() {
        bool near=ScrollOffset>0.5,far=ScrollLimit-ScrollOffset>0.5;
        int key=(Side?4:0)+(near?1:0)+(far?2:0);
        if(overflowKey==key)return;
        overflowKey=key;
        if(!near && !far){strip.OpacityMask=null;return;}
        var mask=new LinearGradientBrush {StartPoint=new Point(0,0),EndPoint=Side?new Point(0,1):new Point(1,0)};
        mask.GradientStops.Add(new GradientStop(near?Colors.Transparent:Colors.Black,0));
        mask.GradientStops.Add(new GradientStop(Colors.Black,.035));
        mask.GradientStops.Add(new GradientStop(Colors.Black,.965));
        mask.GradientStops.Add(new GradientStop(far?Colors.Transparent:Colors.Black,1));
        mask.Freeze();strip.OpacityMask=mask;
    }
    void StartScroll(int delta) {
        if(!SystemParameters.ClientAreaAnimation){ScrollTo(Math.Max(0,Math.Min(ScrollLimit,ScrollOffset-Step*delta/120.0)));return;}
        if (!motion.IsRunning) targetOffset = scrollPosition = ScrollOffset;
        targetOffset = Math.Max(0, Math.Min(ScrollLimit, targetOffset - Step * delta / 120.0));
        if (!motion.IsRunning && targetOffset != scrollPosition) {
            motion.Start();
            CompositionTarget.Rendering += ScrollFrame;
        }
    }
    void StopScroll() {
        CompositionTarget.Rendering -= ScrollFrame;
        motion.Reset();
    }
    void ScrollFrame(object sender, EventArgs e) {
        double elapsed = motion.Elapsed.TotalSeconds;
        motion.Restart();
        targetOffset = Math.Min(ScrollLimit, targetOffset);
        scrollPosition += (targetOffset - scrollPosition) * (1 - Math.Exp(-24 * elapsed));
        if (Math.Abs(targetOffset - scrollPosition) < 0.4) {
            scrollPosition = targetOffset;
            StopScroll();
        }
        ScrollTo(scrollPosition);
    }

    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct FileIcon {
        public IntPtr handle;
        public int index;
        public uint attributes;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=260)] public string name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=80)] public string type;
    }
    [DllImport("shell32.dll", CharSet=CharSet.Unicode)]
    static extern IntPtr SHGetFileInfo(string path, uint attributes, out FileIcon info, uint size, uint flags);
    [DllImport("user32.dll")] static extern bool DestroyIcon(IntPtr handle);

    [DllImport("comctl32.dll")]
    static extern IntPtr ImageList_GetIcon(IntPtr list, int index, uint flags);

    static Brush Color(string hex) {
        var brush = (SolidColorBrush)new BrushConverter().ConvertFromString(hex);
        brush.Freeze();
        return brush;
    }
    static void Alert(string message) { MessageBox.Show(message, "GameDock"); }
    void Launch(string path,string arguments = "",string fpsTitle=null,string proof=null) {
        try { using(var child=Process.Start(new ProcessStartInfo(path,arguments ?? "") { UseShellExecute = true, WorkingDirectory = File.Exists(path) ? Path.GetDirectoryName(path) : "" })) {if(fpsTitle!=null) host.RememberFpsLaunch(proof??path,fpsTitle,child);} }
        catch (Exception e) { Alert(T("تعذّر فتح العنصر.", "Could not open this item.") + "\n" + e.Message); }
    }
    const string OrderKey = prefs + @"\Order";
    static readonly StringComparer Paths = StringComparer.OrdinalIgnoreCase;
    static string DesktopFolder { get { return Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory); } }
    string DockStorage {
        get { return SameFolder(folder,DesktopFolder)
            ? Path.Combine(Path.GetDirectoryName(settings),"DesktopDock") : folder; }
    }
    string InFolder(string name) {
        string stored = Path.Combine(DockStorage,name);
        return File.Exists(stored) ? stored : Path.Combine(folder,name);
    }
    string OrderName { get { return host.automatic ? "DetectedGames" : Path.GetFullPath(folder).TrimEnd(Path.DirectorySeparatorChar); } }
    const string HiddenKey = prefs + @"\Hidden";
    string[] HiddenNames() { return ReadSetting(HiddenKey,OrderName,null) as string[] ?? new string[0]; }
    bool automatic = Preference("AutomaticGames",1,0,1) == 1;
    bool downloadIcons=Preference("AutoDownloadIcons",1,0,1)==1;
    bool lastMinecraftProfile=Preference("LastMinecraftProfile",0,0,1)==1;
    GameScan detected = new GameScan();
    readonly DockPins pins=new DockPins(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"GameDock","Pinned"));
    readonly Dictionary<string,FileSystemWatcher> gameWatchers = new Dictionary<string,FileSystemWatcher>(StringComparer.OrdinalIgnoreCase);
    bool scanning, rescan;
    int retryCount;
    void ScanGames() { ScanGames(false); }
    void ScanGames(bool manual) {
        if (host != this) { host.ScanGames(manual); return; }
        if (!automatic || closing) return;
        if (!manual && gaming) {scanDeferred=true;return;}
        if (scanning) { rescan = true; return; }
        scanning = true;
        System.Threading.Tasks.Task.Factory.StartNew<GameScan>(GameScan.Read).ContinueWith(task => Dispatcher.BeginInvoke(new Action(delegate {
            scanning = false;
            if (closing || !automatic) return;
            if(!manual && gaming){scanDeferred=true;return;}
            if (!task.IsFaulted) {
                var result = task.Result;
                bool addedWatcher = false;
                foreach (var key in gameWatchers.Keys.Except(result.Watches,StringComparer.OrdinalIgnoreCase).ToArray()) {
                    gameWatchers[key].Dispose(); gameWatchers.Remove(key);
                }
                foreach (var key in result.Watches.Where(k => !gameWatchers.ContainsKey(k))) {
                    var parts = key.Split('|');
                    FileSystemWatcher watch = null;
                    try {
                        watch = new FileSystemWatcher(parts[0],parts[1]);
                        watch.NotifyFilter = NotifyFilters.FileName | NotifyFilters.DirectoryName |
                            (parts[1] == "*" ? 0 : NotifyFilters.LastWrite);
                        watch.Changed += Changed; watch.Created += Changed; watch.Deleted += Changed; watch.Renamed += Changed;
                        watch.Error += Changed; watch.EnableRaisingEvents = true;
                        gameWatchers.Add(key,watch); addedWatcher = true;
                    } catch (IOException) { if (watch != null) watch.Dispose(); }
                      catch (UnauthorizedAccessException) { if (watch != null) watch.Dispose(); }
                      catch (ArgumentException) { if (watch != null) watch.Dispose(); }
                }
                // Keep the current dock during a short-lived manifest rewrite.
                if (!result.Retry || retryCount>=2 || detected.Games.Count==0) {
                    var previous=detected;
                    detected=result;rejectedUntil=0;
                    QueueGameFocus();
                    var list=Entries();
                    if(!entries.SequenceEqual(list,Paths) || list.Any(id=>{
                        if(DockPins.IsPin(id) || SelectedMinecraft(id)) return false;
                        InstalledGame before;
                        var after=result.Games[id];
                        return !previous.Games.TryGetValue(id,out before) || before.Title!=after.Title ||
                            before.Icon!=after.Icon || before.ShortcutIcon!=after.ShortcutIcon || before.Target!=after.Target || before.Arguments!=after.Arguments ||
                            before.Proof!=after.Proof || before.Manifest!=after.Manifest;
                    })) Refresh();
                }
                if (result.Retry && retryCount++ < 2) Changed(this,EventArgs.Empty);
                if (!result.Retry) retryCount = 0;
                rescan |= addedWatcher;
            }
            if (rescan) { rescan = false; ScanGames(); }
        })));
    }
    void StopGameWatchers() {
        foreach (var watcher in gameWatchers.Values) watcher.Dispose();
        gameWatchers.Clear();
    }
    readonly Dictionary<string,ManualGame> manualGames=new Dictionary<string,ManualGame>(Paths);
    string[] Entries() {
        manualGames.Clear();
        if (host.automatic) {
            var order = ReadSetting(OrderKey,OrderName,null) as string[] ?? new string[0];
            return WithMinecraft(host.pins.Entries(host.detected,order,HiddenNames()),order);
        }
        var items = new DirectoryInfo(folder).GetFileSystemInfos().AsEnumerable();
        if (!SameFolder(folder,DockStorage) && Directory.Exists(DockStorage))
            items = items.Concat(new DirectoryInfo(DockStorage).GetFileSystemInfos());
        var entries = items
            .Where(f => (f.Attributes & (FileAttributes.Hidden | FileAttributes.System)) == 0)
            .Select(f => f.Name).OrderBy(n => n,StringComparer.CurrentCultureIgnoreCase).ToArray();
        object shortcutShell=null;
        try {
            foreach(var name in entries.Distinct(Paths)) {
                string path=InFolder(name);
                if(!Link(path) && !Url(path) && !Paths.Equals(Path.GetExtension(path),".exe")) continue;
                if(Link(path) && shortcutShell==null) shortcutShell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
                manualGames[name]=ManualGame.Read(path,shortcutShell);
            }
        } finally {if(shortcutShell!=null) Marshal.FinalReleaseComObject(shortcutShell);}
        entries=entries.Where(name=>!manualGames.ContainsKey(name) || !manualGames[name].LauncherOnly).ToArray();
        var saved = ReadSetting(OrderKey,OrderName,null) as string[] ?? new string[0];
        return WithMinecraft(saved.Intersect(entries,Paths).Concat(entries.Except(saved,Paths)).Except(HiddenNames(),Paths).ToArray(),saved);
    }
    static bool Link(string path) { return Paths.Equals(Path.GetExtension(path),".lnk"); }
    static bool Url(string path) { return Paths.Equals(Path.GetExtension(path),".url"); }
    static void WithLink(string path, Action<dynamic> use) {
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell",true));
        try {
            dynamic link = shell.CreateShortcut(path);
            try { use(link); } finally { Marshal.FinalReleaseComObject(link); }
        } finally { Marshal.FinalReleaseComObject(shell); }
    }
    void Repair(string path) {
        try {
            var pick = new OpenFileDialog { Title = T("اختر الموقع الجديد","Locate the new target"), DereferenceLinks = false };
            if (Url(path)) pick.Filter = T("اختصار إنترنت","Internet shortcut") + "|*.url";
            if (pick.ShowDialog(this) != true || Paths.Equals(path,pick.FileName)) return;
            if (Url(path) || Link(pick.FileName)) {
                string temp = Path.Combine(Path.GetDirectoryName(path),Guid.NewGuid().ToString("N") + Path.GetExtension(path));
                try { File.Copy(pick.FileName,temp); File.Replace(temp,path,null); }
                finally { if (File.Exists(temp)) File.Delete(temp); }
            } else WithLink(path, delegate(dynamic link) {
                string previous = link.TargetPath;
                if (String.IsNullOrEmpty((string)link.WorkingDirectory) ||
                    Paths.Equals((string)link.WorkingDirectory,Path.GetDirectoryName(previous)))
                    link.WorkingDirectory = Path.GetDirectoryName(pick.FileName);
                link.TargetPath = pick.FileName;
                link.Save();
            });
            if(host.automatic) host.pins.Invalidate();
            Refresh();
        } catch (Exception e) { Alert(T("تعذّر إصلاح الاختصار.","Could not repair the shortcut.") + "\n" + e.Message); }
    }
    void OpenEntry(string path,ManualGame game,string title) {
        bool missing = false;
        if (Link(path)) {
            try { WithLink(path, delegate(dynamic link) {
                string target = Environment.ExpandEnvironmentVariables((string)link.TargetPath ?? "");
                missing = Path.IsPathRooted(target) && !File.Exists(target) && !Directory.Exists(target);
            }); } catch (Exception) { /* Shell can still launch special shortcuts. */ }
        }
        if (!missing) {
            try { using(var child=Process.Start(new ProcessStartInfo(path) { UseShellExecute = true })) {
                    if(game!=null && (FpsLaunchTarget(game.Target) || game.SteamId!=null)) host.RememberFpsLaunch(game.Target,title,child);
                } return; }
            catch (Exception e) {
                if (!Link(path) && !Url(path)) { Alert(e.Message); return; }
            }
        }
        if (MessageBox.Show(this,T("تعذّر فتح الاختصار. هل تريد تحديد الموقع الجديد؟","Could not open this shortcut. Locate its new target?"),
            "GameDock",MessageBoxButton.YesNo) == MessageBoxResult.Yes) Repair(path);
    }
    static bool SameFolder(string a,string b) {
        return a != null && b != null && Paths.Equals(a.TrimEnd(Path.DirectorySeparatorChar),b.TrimEnd(Path.DirectorySeparatorChar));
    }
    static bool SameShortcut(string a,string b) {
        if (!File.Exists(a) || !File.Exists(b) || !(Link(a) || Url(a))) return false;
        var first = new FileInfo(a);
        if (first.Length != new FileInfo(b).Length || first.Length > 4*1024*1024) return false;
        return File.ReadAllBytes(a).SequenceEqual(File.ReadAllBytes(b));
    }
    static bool DesktopShortcut(string source) {
        return SameFolder(Path.GetDirectoryName(source),DesktopFolder) && (Link(source) || Url(source)) && File.Exists(source);
    }
    string ImportEntry(string source) {
        if (DesktopShortcut(source)) {
            Directory.CreateDirectory(DockStorage);
            return PlaceEntry(source,DockStorage,true,true);
        }
        if (!SameFolder(Path.GetDirectoryName(source),folder)) {
            foreach (string name in HiddenNames()) {
                string original = InFolder(name);
                if (SameShortcut(original,source)) return name;
                if (Link(source) && (File.Exists(original) || Directory.Exists(original)) && !Link(original) && !Url(original)) {
                    string target = "";
                    WithLink(source,delegate(dynamic link) { target = link.TargetPath; });
                    if (Paths.Equals(target,original)) return name;
                }
            }
        }
        return PlaceEntry(source,folder,false);
    }
    internal static string PlaceEntry(string source,string destination,bool reuse,bool moveShortcut = false) {
        if (SameFolder(Path.GetDirectoryName(source),destination)) return Path.GetFileName(source);
        bool copy = File.Exists(source) && (Link(source) || Url(source));
        if (!File.Exists(source) && !Directory.Exists(source)) throw new FileNotFoundException(source);
        string leaf=Path.GetFileName(source.TrimEnd(Path.DirectorySeparatorChar));
        if(String.IsNullOrEmpty(leaf) || leaf.EndsWith(":")) leaf=String.IsNullOrEmpty(leaf) ? "Drive" : "Drive "+leaf.TrimEnd(':');
        string name = copy ? Path.GetFileName(source) : leaf + ".lnk";
        string candidate = Path.Combine(destination,name);
        for (int i = 2; File.Exists(candidate) || Directory.Exists(candidate); i++) {
            if (reuse && copy && SameShortcut(source,candidate)) {
                // The destination already contains a byte-identical shortcut.
                if (moveShortcut) File.Delete(source);
                return Path.GetFileName(candidate);
            }
            if (reuse && !copy && File.Exists(candidate)) {
                string target = "";
                bool plain=false;
                WithLink(candidate,delegate(dynamic link) { target = link.TargetPath; plain=String.IsNullOrEmpty((string)link.Arguments); });
                if (plain && Paths.Equals(target,source)) return Path.GetFileName(candidate);
            }
            candidate = Path.Combine(destination,Path.GetFileNameWithoutExtension(name) + " (" + i + ")" + Path.GetExtension(name));
        }
        if (copy && moveShortcut) File.Move(source,candidate);
        else if (copy) File.Copy(source,candidate);
        else WithLink(candidate,delegate(dynamic link) {
            link.TargetPath = source;
            link.WorkingDirectory = Path.GetDirectoryName(source) ?? source;
            link.Save();
        });
        return Path.GetFileName(candidate);
    }
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(System.Drawing.Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window,uint flags);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    static extern int GetClassName(IntPtr window,System.Text.StringBuilder name,int capacity);
    static bool OverDesktop() {
        var window = WindowFromPoint(Forms.Cursor.Position);
        var name = new System.Text.StringBuilder(64);
        GetClassName(GetAncestor(window,2),name,name.Capacity);
        return name.ToString() == "Progman" || name.ToString() == "WorkerW";
    }
    void RemoveEntry(string path,bool toDesktop) {
        try {
            string name = host.automatic || SelectedMinecraft(path) ? path : Path.GetFileName(path);
            bool hide = true;
            if (toDesktop && !host.automatic && !SelectedMinecraft(path)) {
                bool shortcut = File.Exists(path) && (Link(path) || Url(path));
                string placed = PlaceEntry(path,DesktopFolder,true,shortcut);
                hide = !shortcut || SameFolder(folder,DesktopFolder);
                if (SameFolder(folder,DesktopFolder) && shortcut) name = placed;
            }
            if (hide) {
                InstalledGame game;
                var keys=host.automatic && host.detected.Games.TryGetValue(name,out game)
                    ? new[]{name,"title:"+GameArtwork.Normalize(game.Title)} : new[]{name};
                var names = HiddenNames().Union(keys,Paths).ToArray();
                Registry.SetValue(HiddenKey,OrderName,names,RegistryValueKind.MultiString);
            }
            Refresh();
        } catch (Exception e) { Alert(T("تعذّر إكمال الإزالة.","Could not remove this item.") + "\n" + e.Message); }
    }
    GameDock draggingDock;
    bool ownDrag;
    Button dragOrigin;
    Point dragStart;
    void EnableDrag(Button tile, string path) {
        if(LivePreview)return;
        bool desktopDrop = false;
        tile.QueryContinueDrag += delegate(object sender, QueryContinueDragEventArgs e) {
            if (ownDrag && !e.EscapePressed && (e.KeyStates & DragDropKeyStates.LeftMouseButton) == 0 && OverDesktop()) {
                desktopDrop = true; e.Action = DragAction.Cancel; e.Handled = true;
            }
        };
        tile.GiveFeedback += delegate(object sender,GiveFeedbackEventArgs e) {
            if (ownDrag && OverDesktop()) { e.UseDefaultCursors = false; Mouse.SetCursor(Cursors.Arrow); e.Handled = true; }
        };
        tile.Tag = host.automatic || SelectedMinecraft(path) ? path : Path.GetFileName(path);
        tile.PreviewMouseLeftButtonDown += delegate(object sender, MouseButtonEventArgs e) {
            dragOrigin = tile; dragStart = e.GetPosition(this);
        };
        tile.PreviewMouseMove += delegate(object sender, MouseEventArgs e) {
            if (dragOrigin != tile || e.LeftButton != MouseButtonState.Pressed) return;
            Vector distance = e.GetPosition(this) - dragStart;
            if (Math.Abs(distance.X) < SystemParameters.MinimumHorizontalDragDistance &&
                Math.Abs(distance.Y) < SystemParameters.MinimumVerticalDragDistance) return;
            dragOrigin = null; tile.ReleaseMouseCapture(); ownDrag = true; host.draggingDock = this; desktopDrop = false;
            try { DragDrop.DoDragDrop(tile,new DataObject("GameDock.Item",path),DragDropEffects.Move); }
            finally { host.draggingDock = null; ownDrag = false; ClearMarker(); }
            if (desktopDrop) RemoveEntry(path,true);
        };
        tile.MouseRightButtonUp += delegate(object sender, MouseButtonEventArgs e) {
            e.Handled = true; OpenItemMenu(tile,path);
        };
        tile.KeyDown += delegate(object sender, KeyEventArgs e) {
            if (e.Key == Key.Apps || (e.Key == Key.F10 && Keyboard.Modifiers == ModifierKeys.Shift)) {
                e.Handled = true; OpenItemMenu(tile,path);
            }
        };
    }
    void OpenItemMenu(Button tile,string path) {
        var menu = new ContextMenu { FlowDirection = english ? FlowDirection.LeftToRight : FlowDirection.RightToLeft };
        if(SelectedMinecraft(path)) {
            var settingsItem=new MenuItem {Header=T("إعدادات Minecraft","Minecraft settings")};
            settingsItem.Click+=delegate {OpenMinecraftSettings();}; menu.Items.Add(settingsItem);
            var hide=new MenuItem {Header=T("إزالة من الشريط","Remove from dock")};
            hide.Click+=delegate {RemoveEntry(path,false);}; menu.Items.Add(hide);
            menu.PlacementTarget=tile; CloseEditorOnDismiss(menu);menu.IsOpen=true; return;
        }
        bool pin=host.automatic && DockPins.IsPin(path);
        string shortcut=pin ? host.pins.FileFor(path) : path;
        if ((!host.automatic || pin) && (Link(shortcut) || Url(shortcut))) {
            var item = new MenuItem { Header = T("إصلاح الاختصار…","Repair shortcut…") };
            item.Click += delegate { Repair(shortcut); };
            menu.Items.Add(item);
        }
        if(!pin && (host.automatic || Link(path) || Url(path) || Paths.Equals(Path.GetExtension(path),".exe"))) {
            InstalledGame game;
            ManualGame manual=null;
            if(!host.automatic) host.manualGames.TryGetValue(Path.GetFileName(path),out manual);
            host.detected.Games.TryGetValue(path,out game);
            string title=host.automatic && game!=null ? game.Title : manual!=null ? manual.Title : Path.GetFileNameWithoutExtension(path);
            string iconKey=GameArtwork.Normalize(title);
            string id=host.automatic && path.StartsWith("steam-") ? path.Substring(6) : manual==null ? null : manual.SteamId;
            var find=new MenuItem {Header=T("البحث عن أيقونة اللعبة","Find game icon")};
            find.Click+=async delegate {
                editorBusy++;
                try {
                var art=await GameArtwork.Get(title,id,true,host.automatic && path=="prism-minecraft" && game!=null ? game.Proof : null);
                if(closing) return;
                if(art==null) {Alert(T("ما لقينا صورة مطابقة الآن. جرّب لاحقًا.","No matching game icon was available. Try again later."));return;}
                try {
                    Registry.SetValue(prefs+@"\Artwork",iconKey,1);
                    Refresh();
                } catch(Exception e) {Alert(e.Message);}
                } finally {editorBusy--;}
            };
            menu.Items.Add(find);
            if(Object.Equals(ReadSetting(prefs+@"\Artwork",iconKey,0),1)) {
                var restore=new MenuItem {Header=T("استخدام الأيقونة المحلية","Use local icon")};
                restore.Click+=delegate {
                    try {Registry.SetValue(prefs+@"\Artwork",iconKey,0); Refresh();}
                    catch(Exception e) {Alert(e.Message);}
                };
                menu.Items.Add(restore);
            }
        }
        if(host.automatic) {
            var add=new MenuItem {Header=T("إضافة تطبيق أو ملف…","Add app or file…")};
            add.Click+=delegate {PickItems();}; menu.Items.Add(add);
        }
        var remove = new MenuItem { Header = T("إزالة من الشريط","Remove from dock") };
        remove.Click += delegate { RemoveEntry(path,false); };
        menu.Items.Add(remove); menu.PlacementTarget = tile; CloseEditorOnDismiss(menu);menu.IsOpen = true;
    }
    int editorBusy;
    void CloseEditorOnDismiss(ContextMenu menu) {
        if(!managed || Environment.GetCommandLineArgs().ElementAtOrDefault(1)!="--context")return;
        menu.Closed+=async delegate{
            await System.Threading.Tasks.Task.Delay(1200);
            while(!closing && (editorBusy>0 || !IsEnabled))await System.Threading.Tasks.Task.Delay(200);
            if(!closing && settingsWindow==null && IsEnabled)Close();else panel=true;
        };
    }
    int marked = -1;
    void Mark(int gap) {
        if (marked == gap) return;
        marked = gap;
        foreach (var pair in visibleTiles) {
            int i = pair.Key;
            var tile = pair.Value;
            var shift = tile.RenderTransform as TranslateTransform;
            if (shift == null) { shift = new TranslateTransform(); tile.RenderTransform = shift; }
            double x = gap < 0 ? 0 : i == gap ? 4 : i == gap-1 ? -4 : 0;
            shift.BeginAnimation(Side ? TranslateTransform.YProperty : TranslateTransform.XProperty,new DoubleAnimation(Side ? shift.Y : shift.X,x,TimeSpan.FromMilliseconds(90)));
        }
    }
    void ClearMarker() { Mark(-1); }
    int Gap(DragEventArgs e) {
        return Math.Max(0,Math.Min(entries.Length,(int)Math.Floor(Along(e.GetPosition(icons)) / Step + 0.5)));
    }
    DragDropEffects IncomingEffect(DragEventArgs e,bool local) {
        if (local) return e.AllowedEffects & DragDropEffects.Move;
        var files = e.Data.GetData(DataFormats.FileDrop) as string[];
        if (files == null || files.Length == 0) return DragDropEffects.None;
        if(host.automatic) return (e.AllowedEffects & DragDropEffects.Copy)!=0 ? DragDropEffects.Copy : e.AllowedEffects & DragDropEffects.Link;
        // Never report an entire mixed batch as moved: regular files remain in place.
        if (files.All(DesktopShortcut)) return e.AllowedEffects & DragDropEffects.Move;
        if (files.Any(DesktopShortcut) && (e.AllowedEffects & DragDropEffects.Move) == 0) return DragDropEffects.None;
        return e.AllowedEffects & DragDropEffects.Copy;
    }
    void Dragging(object sender, DragEventArgs e) {
        bool local = host.draggingDock != null && e.Data.GetDataPresent("GameDock.Item");
        e.Effects = IncomingEffect(e,local);
        if (e.Effects != DragDropEffects.None) {
            double x = Along(e.GetPosition(strip));
            if (x < 12 || x > (Side ? strip.ActualHeight : strip.ActualWidth) - 12)
                ScrollTo(ScrollOffset + (x < 12 ? -8 : 8));
            Mark(Gap(e));
        }
        e.Handled = true;
    }
    void Dropped(object sender, DragEventArgs e) {
        ClearMarker(); e.Handled = true;
        bool local = host.draggingDock != null && e.Data.GetDataPresent("GameDock.Item");
        var files = local ? new[] { e.Data.GetData("GameDock.Item") as string } : e.Data.GetData(DataFormats.FileDrop) as string[];
        e.Effects = DragDropEffects.None;
        var effect = IncomingEffect(e,local);
        if (files == null || effect == DragDropEffects.None) return;
        if(ArrangeItems(files,local,Gap(e))) e.Effects=effect;
    }
    bool ArrangeItems(string[] files,bool local,int requestedGap) {
        try {
            var order = host.Entries().ToList();
            int gap = Math.Min(requestedGap,order.Count);
            var added = new List<string>();
            var errors = new List<string>();
            foreach (string file in files) {
                if(String.IsNullOrEmpty(file)) continue;
                if (local && !host.automatic && !SelectedMinecraft(file) && !File.Exists(file) && !Directory.Exists(file)) continue;
                string name;
                try {name=local ? (host.automatic || SelectedMinecraft(file) ? file : Path.GetFileName(file)) :
                    host.automatic ? host.pins.Add(file) : ImportEntry(file);}
                catch(Exception ex) {errors.Add(Path.GetFileName(file)+" — "+ex.Message); continue;}
                int previous = order.FindIndex(n => Paths.Equals(n,name));
                if (previous >= 0) { order.RemoveAt(previous); if (previous < gap) gap--; }
                if (!added.Contains(name,Paths)) added.Add(name);
            }
            order.InsertRange(gap,added);
            var previousOrder=ReadSetting(OrderKey,OrderName,null) as string[] ?? new string[0];
            Registry.SetValue(OrderKey,OrderName,host.automatic ? order.Concat(previousOrder.Except(order,Paths)).ToArray() : order.ToArray(),RegistryValueKind.MultiString);
            var hidden = HiddenNames();
            if (hidden.Length > 0)
                Registry.SetValue(HiddenKey,OrderName,hidden.Except(added,Paths).ToArray(),RegistryValueKind.MultiString);
            if(errors.Count>0) Alert(String.Join("\n",errors));
            return added.Count>0;
        } catch (Exception ex) { Alert(ex.Message); return false; }
        finally { Refresh(); }
    }
    void PickItems() {
        var picker=new OpenFileDialog {Title=T("إضافة تطبيقات أو اختصارات أو ملفات","Add apps, shortcuts or files"),
            Multiselect=true,DereferenceLinks=false,CheckFileExists=true};
        if(picker.ShowDialog(host.settingsWindow ?? this)==true && ArrangeItems(picker.FileNames,false,Int32.MaxValue)) {
            var dock=host.settingsWindow!=null ? host.settingsAnchor : this;
            dock.UpdateLayout();
            dock.ScrollTo(dock.entries.Length*(double)dock.Step);
        }
    }
    static readonly Dictionary<string,int> genericIcons=new Dictionary<string,int>(StringComparer.OrdinalIgnoreCase);
    static bool GenericIcon(string extension,int index) {
        int generic;
        if(!genericIcons.TryGetValue(extension,out generic)) {
            FileIcon info;
            if(SHGetFileInfo("GameDockIconProbe"+extension,128,out info,(uint)Marshal.SizeOf(typeof(FileIcon)),0x4010)==IntPtr.Zero) return false;
            genericIcons[extension]=generic=info.index;
        }
        return generic==index;
    }
    static BitmapSource GetIcon(string path,bool checkGeneric=false) {
        FileIcon info;
        // Use the base system image, with no shortcut overlay mask.
        IntPtr list = SHGetFileInfo(path, 0, out info, (uint)Marshal.SizeOf(typeof(FileIcon)), 0x4000);
        if (list == IntPtr.Zero) return null;
        if(checkGeneric && (GenericIcon(Path.GetExtension(path),info.index) || GenericIcon(".exe",info.index) ||
            GenericIcon(".lnk",info.index) || GenericIcon(".url",info.index) || GenericIcon(".gamedockunknown",info.index))) return null;
        info.handle = ImageList_GetIcon(list, info.index, 0);
        if (info.handle == IntPtr.Zero) return null;
        try {
            var image = Imaging.CreateBitmapSourceFromHIcon(info.handle, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions());
            image.Freeze();
            return image;
        } finally { DestroyIcon(info.handle); }
    }
    readonly ControlTemplate tileTemplate = MakeTileTemplate();
    static ControlTemplate MakeTileTemplate() {
        var border = new FrameworkElementFactory(typeof(Border));
        border.SetValue(Border.CornerRadiusProperty, new CornerRadius(11));
        border.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
        var presenter = new FrameworkElementFactory(typeof(ContentPresenter));
        presenter.SetValue(HorizontalAlignmentProperty, HorizontalAlignment.Center);
        presenter.SetValue(VerticalAlignmentProperty, VerticalAlignment.Center);
        border.AppendChild(presenter);
        return new ControlTemplate(typeof(Button)) { VisualTree = border };
    }
    ToolTip sharedTip;
    TextBlock tipLabel;
    ToolTip MakeTip() {
        var tip = new ToolTip { Placement = PlacementMode.Custom, HasDropShadow = false };
        tip.CustomPopupPlacementCallback = delegate(Size bubbleSize, Size tileSize, Point offset) {
            double center = (tileSize.Width - bubbleSize.Width) / 2;
            Point anchor = Side
                ? new Point(edge == Dock.Left ? tileSize.Width + 4 : -bubbleSize.Width - 4,(tileSize.Height-bubbleSize.Height)/2)
                : new Point(center,edge == Dock.Top ? tileSize.Height + 4 : -bubbleSize.Height - 4);
            return new[] { new CustomPopupPlacement(anchor, Side ? PopupPrimaryAxis.Vertical : PopupPrimaryAxis.Horizontal) };
        };
        tipLabel = new TextBlock { FontFamily = new FontFamily("Segoe UI Variable Text, Segoe UI"), FontWeight = FontWeights.SemiBold,
            TextAlignment = TextAlignment.Center, FontSize = 12, MaxWidth = 360, TextTrimming = TextTrimming.CharacterEllipsis };
        var bubble = new Border { CornerRadius = new CornerRadius(9), BorderThickness = new Thickness(1),
            Padding = new Thickness(11,5,11,6), Child = tipLabel };
        var tipPresenter = new FrameworkElementFactory(typeof(ContentPresenter));
        tipPresenter.SetBinding(ContentPresenter.ContentProperty, new System.Windows.Data.Binding("Content") {
            RelativeSource = new System.Windows.Data.RelativeSource(System.Windows.Data.RelativeSourceMode.TemplatedParent) });
        tip.Template = new ControlTemplate(typeof(ToolTip)) { VisualTree = tipPresenter };
        tip.Content = bubble;
        tip.Opened += delegate {
            bubble.Background = theme == 2
                ? (Brush)new SolidColorBrush(CaptionColor(colors[0].Rgb(255)))
                : theme == 0 ? Color("#F0272727") : panelPaint;
            bubble.BorderBrush = outlinePaint; tipLabel.Foreground = labelPaint;
        };
        return tip;
    }
    Button Tile(object content, string name, Action action, bool lift = false) {
        if (sharedTip == null) sharedTip = MakeTip();
        var tile = new Button { Width = Slot, Height = TileHeight, Content = content, ToolTip = sharedTip,
            Background = Brushes.Transparent, Foreground = Brushes.White, BorderThickness = new Thickness(0),
            Cursor = Cursors.Hand, Padding = new Thickness(0) };
        tile.ToolTipOpening += delegate { tipLabel.Text = name; };
        tile.Template = tileTemplate;
        ToolTipService.SetPlacement(tile, PlacementMode.Custom);
        ToolTipService.SetPlacementTarget(tile, tile);
        ToolTipService.SetInitialShowDelay(tile, 220);
        var element = content as FrameworkElement;
        if (lift && element != null && Scene!=2 && SystemParameters.ClientAreaAnimation) {
            var shift = new TranslateTransform();
            element.RenderTransform = shift;
            tile.MouseEnter += delegate { if(!host.gaming)Lift(shift, -3); };
            tile.MouseLeave += delegate { if(!host.gaming)Lift(shift, 0); };
        }
        tile.MouseEnter += delegate { tile.Background = Color("#32FFFFFF"); };
        tile.MouseLeave += delegate { tile.Background = Brushes.Transparent; };
        System.Windows.Automation.AutomationProperties.SetName(tile, name);
        if(lift && Scene==2 && element!=null) {
            tile.Content=null;var slot=ForgeSlot(element,host.forgePalette,host.forgeMetal);
            slot.Width=Slot;slot.Height=TileHeight;tile.Content=slot;
            if(selectedSlot==null)SelectSlot(slot);
            tile.MouseEnter+=delegate{SelectSlot(slot);};
            tile.GotKeyboardFocus+=delegate{SelectSlot(slot);};
        }
        tile.Click += delegate { action(); };
        return tile;
    }
    void Lift(TranslateTransform transform, double amount) {
        double end = edge == Dock.Top || edge == Dock.Left ? -amount : amount;
        var animation = new DoubleAnimation(Side ? transform.X : transform.Y, end, TimeSpan.FromMilliseconds(115)) {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
        };
        transform.BeginAnimation(Side ? TranslateTransform.XProperty : TranslateTransform.YProperty, animation);
    }
    static StackPanel Dots() {
        var dots = new StackPanel { Orientation = Orientation.Horizontal, RenderTransform = new TranslateTransform(0,-2) };
        for (int i = 0; i < 3; i++)
            dots.Children.Add(new System.Windows.Shapes.Ellipse { Width = 3.5, Height = 3.5,
                Margin = new Thickness(1.2,0,1.2,0), Fill = Color("#FFFFFF") });
        return dots;
    }
    void ReleaseTray() {
        if (tray == null) return;
        tray.Visible = false; if(tray.ContextMenuStrip!=null)tray.ContextMenuStrip.Dispose(); tray.Dispose(); tray = null;
        logo.Dispose(); logo = null;
        if(updateLogo!=null) {updateLogo.Dispose();updateLogo=null;}
    }
    void CreateTray() {
        tray = new Forms.NotifyIcon();
        var assembly = System.Reflection.Assembly.GetExecutingAssembly();
        using (var source = assembly.GetManifestResourceStream("GameDock.WhiteGlyph.ico")) {
            var size = Forms.SystemInformation.SmallIconSize;
            using (var selected = new System.Drawing.Icon(source,size))
                logo = (System.Drawing.Icon)selected.Clone();
        }
        tray.Icon = logo;
        tray.MouseClick += delegate(object sender, Forms.MouseEventArgs e) {
            if (e.Button == Forms.MouseButtons.Left) OpenSettings();
        };
    }
    System.Drawing.Icon UpdateTrayIcon() {
        if(updateLogo!=null) return updateLogo;
        using(var bitmap=logo.ToBitmap())
        using(var graphics=System.Drawing.Graphics.FromImage(bitmap)) {
            int size=Math.Max(5,bitmap.Width/3);
            graphics.FillEllipse(System.Drawing.Brushes.Turquoise,bitmap.Width-size,0,size,size);
            var handle=bitmap.GetHicon();
            try {updateLogo=(System.Drawing.Icon)System.Drawing.Icon.FromHandle(handle).Clone();}
            finally {DestroyIcon(handle);}
        }
        return updateLogo;
    }
    void ApplyAccess() {
        access.Children.Clear();
        if (!catalogOnly && useTray && host == this) {
            if (tray == null) CreateTray();
            var previousMenu=tray.ContextMenuStrip;
            tray.ContextMenuStrip=TrayActions();
            if(previousMenu!=null)previousMenu.Dispose();
            tray.Text = T("GameDock — الإعدادات", "GameDock — Settings");
            if(host.NotifyUpdate) tray.Text=T("GameDock — تحديث متاح","GameDock — Update available");
            tray.Icon=host.NotifyUpdate?UpdateTrayIcon():logo;
            tray.Visible = true;
        } else ReleaseTray();
        access.Visibility = useTray ? Visibility.Collapsed : Visibility.Visible;
        if (!useTray) {
            var button = Tile(Dots(), T("الإعدادات", "Settings"), OpenSettings);
            if(!LivePreview)button.ContextMenu=DockActions();
            if (Side) button.Height = 33; else button.Width = 33;
            if(host.NotifyUpdate) {
                var content=new Grid();var dots=button.Content as UIElement;button.Content=null;
                if(dots!=null) content.Children.Add(dots);
                content.Children.Add(new Border {Width=6,Height=6,Background=Brushes.Turquoise,CornerRadius=new CornerRadius(3),
                    HorizontalAlignment=HorizontalAlignment.Right,VerticalAlignment=VerticalAlignment.Top});
                button.Content=content;
            }
            if(theme==3) {
                button.Foreground=labelPaint;
                var dots=button.Content as Panel;
                if(dots!=null)foreach(var dot in dots.Children.OfType<System.Windows.Shapes.Ellipse>())dot.Fill=labelPaint;
            }
            access.Children.Add(button);
            access.Children.Add(new Border { Width = Side ? 24 : 1, Height = Side ? 1 : 24, Background = Color("#60DDDDDD"), Margin = Side ? new Thickness(0,2,0,6) : new Thickness(2,0,6,0) });
        }
        Fit();
    }
    [DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

    void WindowsPreferenceChanged(object sender, UserPreferenceChangedEventArgs e) {
        if (!Dispatcher.HasShutdownStarted) Dispatcher.BeginInvoke(new Action(RefreshWindowsTheme),DispatcherPriority.Background);
    }

    // Keep the slider functional through WPF's standard Track, Thumb and routed commands.
    static ControlTemplate sliderTemplate;
    static ControlTemplate NeutralSlider { get { return sliderTemplate ?? (sliderTemplate = (ControlTemplate)System.Windows.Markup.XamlReader.Parse(
        @"<ControlTemplate xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'
            xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='{x:Type Slider}'>
            <Grid Height='22' Background='Transparent'>
              <Border Height='3' Margin='6,0' CornerRadius='1.5' Background='{DynamicResource Rail}'/>
              <Track x:Name='PART_Track' Orientation='Horizontal'>
                <Track.Resources>
                  <Style TargetType='{x:Type RepeatButton}'>
                    <Setter Property='Focusable' Value='False'/>
                    <Setter Property='Template'><Setter.Value><ControlTemplate TargetType='{x:Type RepeatButton}'>
                      <Border Background='Transparent'/>
                    </ControlTemplate></Setter.Value></Setter>
                  </Style>
                </Track.Resources>
                <Track.DecreaseRepeatButton><RepeatButton Command='{x:Static Slider.DecreaseLarge}'/></Track.DecreaseRepeatButton>
                <Track.Thumb><Thumb Width='16' Height='16'><Thumb.Template><ControlTemplate TargetType='{x:Type Thumb}'>
                  <Ellipse Fill='White' Stroke='{DynamicResource ThumbStroke}' StrokeThickness='1.5'/>
                </ControlTemplate></Thumb.Template></Thumb></Track.Thumb>
                <Track.IncreaseRepeatButton><RepeatButton Command='{x:Static Slider.IncreaseLarge}'/></Track.IncreaseRepeatButton>
              </Track>
            </Grid>
          </ControlTemplate>")); } }
    void ColorSlider(StackPanel body,string title,string unit,int maximum,int value,Action<int> update) {
        var label = new TextBlock { Text = title+"  "+value+unit, Margin = new Thickness(2,4,2,0) };
        var slider = new Slider { Template = NeutralSlider, Minimum=0, Maximum=maximum, Value=value, SmallChange=1,
            LargeChange=10, TickFrequency=1, IsSnapToTickEnabled=true };
        System.Windows.Automation.AutomationProperties.SetName(slider,title);
        slider.ValueChanged += delegate {
            int next = (int)Math.Round(slider.Value);
            label.Text = title+"  "+next+unit; update(next);
        };
        body.Children.Add(label); body.Children.Add(slider);
    }
    void ColorEditor(StackPanel body) {
        Section(body,T("تعبئة الشريط","Dock fill"),new[] {T("لون واحد","One color"),T("تدرّج بلونين","Two-color gradient")},
            gradient ? 1 : 0,delegate(int i) { gradient = i == 1; activeColor = 0; SavePreference("Gradient",i); ApplyTheme(); });
        if (gradient)
            Section(body,T("تعديل اللون","Edit color"),new[] {T("اللون الأول","First color"),T("اللون الثاني","Second color")},
                activeColor,delegate(int i) { activeColor = i; });
        var preview = new Border { Height=15, CornerRadius=new CornerRadius(6), Margin=new Thickness(2,7,2,2), Background=panelPaint };
        body.Children.Add(preview);
        var c = colors[gradient ? activeColor : 0];
        Action changed = delegate {
            ApplyTheme(); preview.Background=panelPaint;
            if(standardPreview!=null)standardPreview.Background=panelPaint;
            SavePreference(c.Key+"Hue",c.Hue); SavePreference(c.Key+"Saturation",c.Saturation);
            SavePreference(c.Key+"Brightness",c.Brightness);
        };
        ColorSlider(body,T("درجة اللون","Hue"),"°",360,c.Hue,delegate(int n) { c.Hue=n; changed(); });
        ColorSlider(body,T("التشبّع","Saturation"),"%",100,c.Saturation,delegate(int n) { c.Saturation=n; changed(); });
        ColorSlider(body,T("السطوع","Brightness"),"%",100,c.Brightness,delegate(int n) { c.Brightness=n; changed(); });
    }
    void ApplyTopmost(bool enabled) {
        SetDockLayer(this,enabled);
        foreach(var dock in mirrors) SetDockLayer(dock,enabled);
        if(settingsWindow!=null) settingsWindow.Topmost=enabled;
    }
    internal static void SetDockLayer(Window dock,bool above) {
        dock.Topmost=above;
        var handle=new WindowInteropHelper(dock).Handle;
        if(handle!=IntPtr.Zero) FpsWindows.SetWindowPos(handle,new IntPtr(above?-1:1),0,0,0,0,0x213);
    }
    internal static void AttachDockLayer(Window dock) {
        var handle=new WindowInteropHelper(dock).Handle;
        var source=HwndSource.FromHwnd(handle);
        HwndSourceHook layerHook=delegate(IntPtr hwnd,int msg,IntPtr wParam,IntPtr lParam,ref bool handled) {
            if(dock.Topmost) return IntPtr.Zero;
            if(msg==0x21) {handled=true;return new IntPtr(3);} // WM_MOUSEACTIVATE: click without raising the bar
            if(msg==0x46 && lParam!=IntPtr.Zero) { // WM_WINDOWPOSCHANGING
                int flagsOffset=2*IntPtr.Size+4*sizeof(int);
                int flags=Marshal.ReadInt32(lParam,flagsOffset);
                if((flags&4)==0) {
                    Marshal.WriteIntPtr(lParam,IntPtr.Size,new IntPtr(1)); // HWND_BOTTOM
                    Marshal.WriteInt32(lParam,flagsOffset,flags|0x10|0x200);
                }
            }
            return IntPtr.Zero;
        };
        source.AddHook(layerHook);
        dock.Closed+=delegate {if(!source.IsDisposed) source.RemoveHook(layerHook);};
        SetDockLayer(dock,dock.Topmost);
    }
    void AddSwitch(StackPanel body,string label,bool enabled,Action<bool> changed,string glyph=null) {
        var switchRow=new DockPanel {Margin=new Thickness(15,12,15,12)};
        var knob=new Border {Width=14,Height=14,CornerRadius=new CornerRadius(7),Margin=new Thickness(3),Background=Brushes.White};
        var track=new Border {Width=36,Height=20,CornerRadius=new CornerRadius(10),Child=knob};
        var toggle=new ToggleButton {Content=track,IsChecked=enabled,VerticalAlignment=VerticalAlignment.Center,
            Padding=new Thickness(0),BorderThickness=new Thickness(0),Cursor=Cursors.Hand,ToolTip=label};
        var presenter=new FrameworkElementFactory(typeof(ContentPresenter));
        toggle.Template=new ControlTemplate(typeof(ToggleButton)){VisualTree=presenter};
        System.Windows.Automation.AutomationProperties.SetName(toggle,label);
        Action paint=delegate {
            knob.HorizontalAlignment=enabled ? HorizontalAlignment.Right : HorizontalAlignment.Left;
            track.SetResourceReference(Border.BackgroundProperty,enabled?"Accent":"Rail");
            knob.SetResourceReference(Border.BackgroundProperty,enabled?"Panel":"Card");
        };
        paint();
        toggle.Click+=delegate {
            enabled=toggle.IsChecked==true;
            changed(enabled); paint();
        };
        DockPanel.SetDock(toggle,Dock.Right); switchRow.Children.Add(toggle);
        if(glyph!=null)SideItem(switchRow,RowGlyph(glyph),Dock.Left);
        var text=LabelText(label,14);text.Margin=new Thickness(0,0,8,0);switchRow.Children.Add(text);
        var card=Surface(switchRow);card.Margin=new Thickness(0,0,0,8);body.Children.Add(card);
    }
    int settingsPage;

    bool moreOptions;
    void DrawDockSettings(StackPanel body) {
        PositionPicker(body);
        AddSwitch(body,T("تشغيل مع ويندوز","Start with Windows"),StartsWithWindows(),delegate(bool on){SetStartup();DrawSettings();},"Windows");
        AddDisplaySetting(body);
        AddSwitch(body,T("دائمًا في المقدّمة","Always on top"),Topmost,delegate(bool enabled) {
            ApplyTopmost(enabled); SavePreference("AlwaysOnTop",enabled ? 1 : 0);
        },"\uE718");
    }
    void DrawGeneralSettings(StackPanel body) {
        ChoiceRow(body,T("اللغة","Language"),"\uE774",new[] { "العربية", "English" },english?1:0,
            delegate(int i) { english = i == 1; SavePreference("English",i); ApplyAccess(); Refresh(); });
        string label=T("خيارات إضافية","More options");
        var more=ActionButton(label,delegate{moreOptions=!moreOptions;DrawSettings();},false,"Panel","Hover");
        more.HorizontalAlignment=HorizontalAlignment.Left;
        more.Content=WithSymbol(label,moreOptions?"\uE70E":"\uE70D");
        more.SetResourceReference(ForegroundProperty,"Accent");more.BorderThickness=new Thickness(0);
        body.Children.Add(more);
        if(!moreOptions)return;
        ChoiceRow(body,T("فتح الإعدادات","Settings access"),"\uE713",
            new[]{T("⋯ على الشريط","⋯ On the dock"),T("أيقونة بجانب الساعة","System tray icon")},useTray?1:0,
            delegate(int i){useTray=i==1;ApplyAccess();SavePreference("TrayAccess",i);});
        AddSwitch(body,T("إظهار الشريط في Alt+Tab","Show dock in Alt+Tab"),showInSwitcher,delegate(bool enabled) {
            showInSwitcher=enabled; SetSwitcher(this,enabled); SavePreference("ShowInSwitcher",enabled?1:0);
        },"\uE7C4");
    }
    void DrawAppearanceSettings(StackPanel body) {
        DrawSceneShop(body);
        if(galleryDetail!=0)return;
        if(Scene!=0)body.Children.Add(SettingButton(T("تفعيل الشريط العادي","Apply standard dock"),delegate{SetScene(0);},false));
        Section(body,T("لون الشريط","Dock color"),new[]{T("حسب ويندوز","Windows"),T("شفاف","Transparent"),T("أسود","Black"),T("مخصّص","Custom")},(theme+1)%4,
            delegate(int i){theme=(i+3)%4;ApplyTheme();ApplyAccess();SavePreference("Theme",theme);});
        if (theme == 2) ColorEditor(body);
        var count = new TextBlock { Margin = new Thickness(2,10,2,4) };
        string prefix = T("عدد الأيقونات الظاهرة · ","Visible icons · ");
        count.Text = prefix + visibleCount; body.Children.Add(count);
        var slider = new Slider { Template = NeutralSlider, Minimum = 1, Maximum = 24, Value = visibleCount, TickFrequency = 1, IsSnapToTickEnabled = true };
        slider.ValueChanged += delegate { visibleCount = (int)Math.Round(slider.Value); count.Text = prefix + visibleCount;
            StopScroll(); Fit(); SavePreference("VisibleCount",visibleCount); };
        body.Children.Add(slider);
    }
    void DrawLibrarySettings(StackPanel body) {
        Section(body,T("مصدر الألعاب","Game source"),new[]{T("اكتشاف تلقائي","Automatic discovery"),T("مجلد يدوي","Manual folder")},automatic ? 0 : 1,delegate(int i) {
            if (automatic == (i==0)) return;
            if (i==1 && !Directory.Exists(folder)) { Choose(); if (!Directory.Exists(folder)) return; }
            automatic = i==0;
            SavePreference("AutomaticGames",automatic ? 1 : 0);
            if (automatic) { if (watcher!=null) { watcher.Dispose(); watcher=null; } Refresh(); ScanGames(); }
            else { StopGameWatchers(); Bind(); }
        });
        var files = new WrapPanel { Margin = new Thickness(0,12,0,3) };
        AddSwitch(body,T("تنزيل أيقونات الألعاب تلقائيًا","Download game icons automatically"),downloadIcons,delegate(bool on) {
            downloadIcons=on; SavePreference("AutoDownloadIcons",on ? 1 : 0); Refresh();
        });
        files.Children.Add(SettingButton(T("فتح المجلد","Open folder"), delegate { Launch(folder); }, false));
        files.Children.Add(SettingButton(T("تغيير المجلد","Change folder"), Choose, false));
        if (automatic) {
            var actions=new WrapPanel();
            actions.Children.Add(SettingButton(T("إضافة تطبيق أو ملف…","Add app or file…"),PickItems,false));
            actions.Children.Add(SettingButton(T("تحديث قائمة الألعاب","Refresh detected games"),delegate{ScanGames(true);},false));
            body.Children.Add(actions);
        }
        else body.Children.Add(files);
        if ((automatic || Directory.Exists(folder)) && HiddenNames().Length > 0)
            body.Children.Add(SettingButton(T("إظهار العناصر المخفية","Restore hidden items"),delegate {
                Registry.SetValue(HiddenKey,OrderName,new string[0],RegistryValueKind.MultiString);
                Refresh(); DrawSettings();
            },false));
    }
    void OpenSettings() {
        if(host.settingsWindow==null)host.settingsAnchor = this;
        host.ShowSettings();
    }
    void ShowSettings() {
        if (settingsWindow != null) { if(settingsWindow.WindowState==WindowState.Minimized)settingsWindow.WindowState=WindowState.Normal; settingsWindow.Activate(); return; }
        var w = new Window { Owner = this, Topmost = this.Topmost, Width = Math.Min(SettingsWidth,settingsAnchor.WorkArea.Width), Height=Math.Min(SettingsHeight,settingsAnchor.WorkArea.Height-12),
            MaxHeight = settingsAnchor.WorkArea.Height - 12, ResizeMode = ResizeMode.NoResize, ShowInTaskbar = false,
            WindowStartupLocation = WindowStartupLocation.Manual, FontFamily = new FontFamily("Segoe UI Variable Text, Segoe UI") };
        if(!LivePreview) {
            w.WindowStyle=WindowStyle.None;w.AllowsTransparency=true;w.Background=Brushes.Transparent;
        }
        using (var source = System.Reflection.Assembly.GetExecutingAssembly().GetManifestResourceStream("GameDock.WhiteGlyph.ico")) {
            var frame = BitmapFrame.Create(source,BitmapCreateOptions.PreservePixelFormat,BitmapCacheOption.OnLoad);
            frame.Freeze(); w.Icon = frame;
        }

        settingsWindow = w;
        galleryDetail=Scene;
        SyncColors();
        if(LivePreview)w.SetResourceReference(Window.BackgroundProperty, "Panel");
        w.SetResourceReference(Window.ForegroundProperty, "Text");
        w.SizeChanged += delegate {
            if(!LivePreview && (w.Width<720)!=drawnNarrow)DrawSettings();
        };
        w.PreviewKeyDown+=delegate(object sender,KeyEventArgs e) {
            if(e.Key==Key.Escape){e.Handled=true;w.Close();}
        };
        w.SourceInitialized += delegate { SetSwitcher(w,false); SyncColors(); };
        w.Activated += delegate { SyncColors();UpdatePreviewVisibility(); };
        w.StateChanged+=delegate{UpdatePreviewVisibility();};
        w.Deactivated+=delegate{UpdatePreviewVisibility();};
        w.Closed += delegate { StopGalleryPreview();
            w.Content=null;w.Resources.Clear();
            if(!closing)Dispatcher.BeginInvoke(new Action(delegate{
                if(settingsWindow==null && !gaming)GC.Collect(2,GCCollectionMode.Optimized,false);
            }),DispatcherPriority.ApplicationIdle);
            settingsWindow = null; pageScroll=null;
            if(panel && !closing && !installingUpdate)Dispatcher.BeginInvoke(new Action(delegate{if(settingsWindow==null && !closing)Close();}));standardPreview=null; drawnPage=-1; sliderTemplate = null; ResumeDockPreview(); };
        DrawSettings(); PlaceSettings(w,settingsAnchor.WorkArea); w.Show(); w.Activate();
    }
    GameDock(GameDock owner = null, Forms.Screen display = null) {
        host = owner ?? this;
        MouseEnter+=delegate{CheckReefVisibility();};
        if(owner==null)passes=Array.ConvertAll(AppearanceProduct.Catalog,p=>new AppearancePass(p));
        Topmost = owner==null ? Preference("AlwaysOnTop",0,0,1)==1 : owner.Topmost;
        ShowActivated=false;
        screen = display ?? Forms.Screen.PrimaryScreen;
        settingsAnchor = this;
        SourceInitialized += delegate { AttachDockLayer(this);SetSwitcher(this,host==this && showInSwitcher); };
        Title = "GameDock"; WindowStyle = WindowStyle.None; AllowsTransparency = true;
        Background = null; ResizeMode = ResizeMode.NoResize; ShowInTaskbar = false;
        SizeToContent = SizeToContent.WidthAndHeight;
        theme = Preference("Theme", 3, 0, 3);
        visibleCount = Preference("VisibleCount", 12, 1, 24);
        english = Preference("English",0,0,1) == 1;
        useTray = Preference("TrayAccess",0,0,1) == 1;
        if(LivePreview){
            selectedScene=galleryDetail=1;settingsPage=3;edge=Dock.Bottom;useTray=false;Topmost=true;
            fpsEnabled=false;reefMotion=true;reefBubbles=true;
            selectedDisplay="primary";Title="GameDock Live";
        }
        strip.ScrollChanged += delegate { UpdateOverflow();ShowVisibleTiles(); };
        strip.Content = icons;
        row.Children.Add(access);
        SetEdgeLayout();
        row.Children.Add(strip);
        shell.BorderThickness = new Thickness(1); shell.CornerRadius = new CornerRadius(18);
        row.Margin=new Thickness(6,4,6,4);ClipScene(sceneFrame,16);shell.Child=sceneFrame;
        Content = shell; ApplyTheme();
        AllowDrop = !LivePreview; PreviewDragOver += Dragging; PreviewDrop += Dropped;
        DragLeave += delegate { ClearMarker(); };
        PreviewMouseWheel += delegate(object sender, MouseWheelEventArgs e) {
            StartScroll(e.Delta); e.Handled = true;
        };
        timer.Tick += delegate {
            timer.Stop();
            System.Threading.Interlocked.Exchange(ref folderRefreshPending,0);
            if (!closing) { if(gaming){if(automatic)scanDeferred=true;else refreshDeferred=true;return;}
            if (automatic) ScanGames(); else Refresh(); }
        };
        Loaded += delegate {
            if (host != this) return;
            if(LivePreview){
                try {if(File.Exists(settings))folder=File.ReadAllText(settings);}catch(IOException){}
                if(!Directory.Exists(folder))automatic=true;
                Refresh();if(automatic)ScanGames();
                Dispatcher.BeginInvoke(new Action(OpenSettings),DispatcherPriority.ApplicationIdle);
                return;
            }
            WatchGames();
            StartPassChecks();
            StartupUpdateCheck();
            updateClock=new System.Windows.Threading.DispatcherTimer {Interval=TimeSpan.FromHours(24)};
            updateClock.Tick+=delegate {StartupUpdateCheck();};updateClock.Start();
            try { if (File.Exists(settings)) folder = File.ReadAllText(settings); } catch (IOException) {}
            if (automatic) { Refresh(); ArrangeDisplays(); ScanGames(); return; }
            if (!Directory.Exists(folder)) Choose();
            else Bind();
            if (watcher == null && !Directory.Exists(folder)) Close();
            else ArrangeDisplays();
        };
        SizeChanged += delegate { Position(); };
        if (host == this) {
            SystemParameters.StaticPropertyChanged += SystemChanged;
            SystemEvents.UserPreferenceChanged+=WindowsPreferenceChanged;
            SystemEvents.DisplaySettingsChanged += DisplayChanged;
            System.Net.NetworkInformation.NetworkChange.NetworkAvailabilityChanged+=NetworkChanged;
        }
        Closed += delegate {
            closing = true; StopWatchingGames();StopReefWatch(); ReleaseTray(); StopGameWatchers();
            if (host == this) {
                StopFps();
                if(passClock!=null)passClock.Stop();
                if(updateClock!=null) updateClock.Stop();
                if(updateDownload!=null) updateDownload.Cancel();
                SystemEvents.UserPreferenceChanged-=WindowsPreferenceChanged;
                SystemEvents.DisplaySettingsChanged -= DisplayChanged;
                System.Net.NetworkInformation.NetworkChange.NetworkAvailabilityChanged-=NetworkChanged;
                foreach (var mirror in mirrors.ToArray()) mirror.Close();
                mirrors.Clear();
            }
            StopScroll(); SystemParameters.StaticPropertyChanged -= SystemChanged; timer.Stop(); if (watcher != null) watcher.Dispose(); };
    }
    void SystemChanged(object sender, System.ComponentModel.PropertyChangedEventArgs e) {
        if (e.PropertyName == "WorkArea") DisplayChanged(sender, EventArgs.Empty);
        if(e.PropertyName=="WindowGlassColor" || e.PropertyName=="HighContrast")WindowsPreferenceChanged(sender,null);
    }
    void Position() {
        var area = WorkArea;
        Left = edge == Dock.Left ? area.Left + 8 : edge == Dock.Right ? area.Right - ActualWidth - 8 : area.Left + (area.Width - ActualWidth)/2;
        Top = edge == Dock.Top ? area.Top + 8 : edge == Dock.Bottom ? area.Bottom - ActualHeight - 8 : area.Top + (area.Height - ActualHeight)/2;
    }
    void NetworkChanged(object sender,System.Net.NetworkInformation.NetworkAvailabilityEventArgs e) {
        if(!e.IsAvailable || Dispatcher.HasShutdownStarted) return;
        GameArtwork.NetworkRestored();
        Dispatcher.BeginInvoke(new Action(delegate {if(!closing && downloadIcons && IsLoaded){if(gaming)refreshDeferred=true;else Refresh();}}));
    }
    // Position once. Changing the dock edge, icon count or page never repositions an open window.
    static void PlaceSettings(Window w,Rect area) {
        w.Width=Math.Min(LivePreview?550:SettingsWidth,Math.Max(1,area.Width-16));
        w.MaxHeight=Math.Max(1,area.Height-16);
        w.Height=Math.Min(w.Height,w.MaxHeight);
        w.Left=Math.Round(area.Left+(area.Width-w.Width)/2);
        w.Top=Math.Round(area.Top+(area.Height-w.Height)/2);
    }
    void KeepSettingsReachable() {
        var w=settingsWindow;
        if(w==null || w.WindowState!=WindowState.Normal)return;
        var grip=new Rect(w.Left+24,w.Top+12,Math.Max(1,w.ActualWidth-220),36);
        double scale=SystemParameters.PrimaryScreenWidth/Forms.Screen.PrimaryScreen.Bounds.Width;
        foreach(var s in Forms.Screen.AllScreens){
            var a=s.WorkingArea;
            var visible=Rect.Intersect(grip,new Rect(a.X*scale,a.Y*scale,a.Width*scale,a.Height*scale));
            if(visible.Width>=64 && visible.Height>=16)return;
        }
        PlaceSettings(w,settingsAnchor.WorkArea);
    }
    void Fit() {
        var area = WorkArea;
        double available = (Side ? area.Height : area.Width) - (useTray ? 30 : 76);
        int count = Math.Max(1,Math.Min(Scene==2?9:visibleCount,(int)(available / Step)));
        strip.MaxWidth = Side ? Double.PositiveInfinity : count * Step;
        strip.MaxHeight = Side ? count * Step : Double.PositiveInfinity;
    }
    void Choose() {
        if (host != this) { host.Choose(); return; }
        using (var dialog = new Forms.FolderBrowserDialog()) {
            dialog.Description = T("اختر المجلد الذي يحتوي على اختصارات الألعاب والملفات", "Choose the folder containing your games and shortcuts");
            dialog.SelectedPath = Directory.Exists(folder) ? folder : Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
            if (dialog.ShowDialog() != Forms.DialogResult.OK) return;
            folder = dialog.SelectedPath;
        }
        try { Directory.CreateDirectory(Path.GetDirectoryName(settings)); File.WriteAllText(settings, folder); }
        catch (Exception e) { Alert(T("تعذّر حفظ اختيار المجلد.", "Could not save your folder.") + "\n" + e.Message); }
        Bind(); ScrollTo(0);
    }
    void Changed(object sender, EventArgs e) {
        // Reserve one UI wakeup for the entire batch, including watcher overflow.
        if (System.Threading.Interlocked.Exchange(ref folderRefreshPending,1) != 0) return;
        Dispatcher.BeginInvoke(new Action(delegate { if (!closing) timer.Start(); }));
    }
    void Bind() {
        if (watcher != null) { watcher.Dispose(); watcher = null; }
        try {
            watcher = new FileSystemWatcher(folder);
            watcher.NotifyFilter = NotifyFilters.FileName | NotifyFilters.DirectoryName | NotifyFilters.LastWrite | NotifyFilters.Attributes;
            watcher.Created += Changed; watcher.Deleted += Changed; watcher.Renamed += Changed; watcher.Changed += Changed;
            watcher.Error += Changed;
            watcher.EnableRaisingEvents = true;
        } catch (Exception e) { Alert(T("تعذّرت مراقبة المجلد. اختره مجدداً من القائمة.", "Could not monitor this folder. Choose it again in settings.") + "\n" + e.Message); }
        Refresh();
    }
    Grid GameVisual(string title,string icon,string steamId,string minecraftJar=null,string shortcutIcon=null,string gameExe=null) {
        var box=new Grid {Width=32,Height=32,ClipToBounds=true};
        BitmapSource art=null;
        string source=null;
        foreach(string file in new[]{shortcutIcon,icon,gameExe}.Where(p=>!String.IsNullOrEmpty(p)).Distinct(Paths)) {
            if(!GameArtwork.IsGameIconFile(file,title,Paths.Equals(file,gameExe))) continue;
            try {art=Paths.Equals(Path.GetExtension(file),".ico") ? GameArtwork.ReadIconFile(file) : GetIcon(file,true);}
            catch(ArgumentException) {} catch(COMException) {}
            if(art!=null) {source=file; break;}
        }
        if(art==null && GameArtwork.Normalize(title)=="minecraft") art=MinecraftLogo;
        if(art!=null) {
            box.Children.Add(new Image {Source=art});
        } else {
            box.Children.Add(new TextBlock {Text=String.IsNullOrWhiteSpace(title)?"?":System.Globalization.StringInfo.GetNextTextElement(title),
                HorizontalAlignment=HorizontalAlignment.Center,VerticalAlignment=VerticalAlignment.Center,FontSize=19});
        }
        RoutedEventHandler loaded=null;
        loaded=async delegate {
                box.Loaded-=loaded;
                if(String.IsNullOrWhiteSpace(title)) return;
                if(host.gaming){host.refreshDeferred=true;return;}
                bool repaired=Object.Equals(ReadSetting(prefs+@"\Artwork",GameArtwork.Normalize(title),0),1);
                if(art!=null && source!=null) await GameArtwork.RememberLocal(title,steamId,source,art);
                if(!box.IsLoaded || (art!=null && !repaired)) return;
                BitmapSource fallback=null;
                if(repaired) fallback=await GameArtwork.Get(title,steamId,false,null,false);
                if(fallback==null && art==null) {
                    fallback=await GameArtwork.LastLocal(title,steamId);
                    if(fallback==null && box.IsLoaded)fallback=await GameArtwork.Get(title,steamId,false,minecraftJar,host.downloadIcons && !host.gaming);
                }
                if(fallback!=null && box.IsLoaded) {
                    box.Children.Clear();
                    box.Children.Add(new Image {Source=fallback,Stretch=Stretch.Uniform});
                }
            };
        box.Loaded+=loaded;
        return box;
    }
    Button EntryTile(int index) {
        string entry = entries[index];
        if(SelectedMinecraft(entry)) {
            var mc=Tile(GameVisual("Minecraft",null,null),"Minecraft",host.OpenSelectedMinecraft,true);
            EnableDrag(mc,entry);
            Canvas.SetLeft(mc,Side ? 0 : index*(double)Slot);
            Canvas.SetTop(mc,Side ? index*(double)TileHeight : 0);
            return mc;
        }
        bool pin=host.automatic && DockPins.IsPin(entry);
        if (host.automatic && !pin) {
            InstalledGame game;
            if (!host.detected.Games.TryGetValue(entry,out game)) return new Button();
            string verifiedExe=(entry.StartsWith("riot-") || entry.StartsWith("gog-") || entry.StartsWith("xbox-") ||
                entry.StartsWith("epic-") || entry.StartsWith("steam-") || entry.StartsWith("uplay-")) ? game.Proof : null;
            var content=GameVisual(game.Title,game.Icon,entry.StartsWith("steam-",StringComparison.Ordinal) ? entry.Substring(6) : null,entry=="prism-minecraft" ? game.Proof : null,game.ShortcutIcon,verifiedExe);
            var button=Tile(content,game.Title,delegate {
                if(!GameScan.Ready(game)) {host.ScanGames();return;}
                Launch(game.Target,game.LaunchArguments(host.lastMinecraftProfile),game.Title,game.Proof);
            },true);
            EnableDrag(button,entry);
            Canvas.SetLeft(button,Side ? 0 : index*(double)Slot);
            Canvas.SetTop(button,Side ? index*(double)TileHeight : 0);
            return button;
        }
        string path = pin ? host.pins.FileFor(entry) : InFolder(entry);
        ManualGame manual=null;
        bool isGame=!pin && host.manualGames.TryGetValue(entry,out manual);
        string title=pin ? Path.GetFileNameWithoutExtension(path) : isGame ? manual.Title : entry;
        object visual;
        if(isGame) visual=GameVisual(title,manual.Icon,manual.SteamId,null,null,manual.TargetIcon);
        else {
            var image=GetIcon(path);
            visual=image==null ? (object)new TextBlock {Text="?"} : new Image {Source=image,Width=32,Height=32};
        }
        var tile=Tile(visual,title,delegate {OpenEntry(path,pin?host.pins.Item(entry):manual,title);},true);
        EnableDrag(tile,pin ? entry : path);
        Canvas.SetLeft(tile,Side ? 0 : index*(double)Slot);
        Canvas.SetTop(tile,Side ? index*(double)TileHeight : 0);
        return tile;
    }
    void ShowVisibleTiles() {
        if (entries.Length == 0) return;
        double viewport = Side ? strip.ViewportHeight : strip.ViewportWidth;
        double limit = Side ? strip.MaxHeight : strip.MaxWidth;
        viewport = viewport <= 0 ? limit : Math.Min(viewport,limit);
        double offset = Math.Min(ScrollOffset,Math.Max(0,entries.Length*(double)Step-viewport));
        int first = Math.Max(0,(int)Math.Floor(offset/Step)-1);
        int last = Math.Min(entries.Length-1,(int)Math.Ceiling((offset+viewport)/Step));
        if (first == firstTile && last == lastTile) return;
        firstTile = first; lastTile = last;
        foreach (int i in visibleTiles.Keys.Where(i => i < first || i > last).ToArray()) {
            icons.Children.Remove(visibleTiles[i]); visibleTiles.Remove(i);
        }
        for (int i=first;i<=last;i++) {
            if (visibleTiles.ContainsKey(i)) continue;
            var tile = EntryTile(i); visibleTiles.Add(i,tile); icons.Children.Add(tile);
        }
    }
    void Refresh() {
        if (host != this) { host.Refresh(); return; }
        bool failed = false;
        string[] list;
        try { list = Entries(); } catch (Exception) { list = new string[0]; failed = true; }
        QueueGameFocus();
        RenderEntries(list, failed);
        foreach (var dock in mirrors) { dock.folder = folder; dock.RenderEntries(list, failed); }
    }
    void RenderEntries(string[] list, bool failed) {
        entries = list;
        StopScroll();
        double offset = ScrollOffset;
        dragOrigin = null; firstTile = lastTile = -1; visibleTiles.Clear(); icons.Children.Clear(); Fit();
        int count = LivePreview && entries.Length==0?DockArt.Items.Length:Math.Max(1,entries.Length);
        SelectSlot(null);
        if(Scene==2){
            for(int i=count;i<9;i++){
                var blank=ForgeSlot(null,host.forgePalette,host.forgeMetal);
                blank.Width=Slot;blank.Height=TileHeight;
                Canvas.SetLeft(blank,Side?0:i*Slot);Canvas.SetTop(blank,Side?i*TileHeight:0);icons.Children.Add(blank);
            }
            count=Math.Max(count,9);
        }
        icons.Width = Side ? Slot : Slot*(double)count;
        icons.Height = Side ? TileHeight*(double)count : TileHeight;
        if (entries.Length != 0) ShowVisibleTiles();
        else if(LivePreview)ShowSampleTiles();
        else if (host.automatic) icons.Children.Add(Tile("+",T("أضف تطبيقًا أو اسحبه إلى الشريط","Add an app or drag it onto the dock"),PickItems));
        else if (failed) icons.Children.Add(Tile("…", T("تعذّرت قراءة المجلد. اختر مجلداً آخر", "Folder unavailable. Choose another folder"), Choose));
        else {
            var add = Tile("+", T("افتح المجلد وأضف اختصاراتك", "Open folder to add shortcuts"), delegate { Launch(folder); });
            add.FontSize = 24; icons.Children.Add(add);
        }
        ScrollTo(offset);
    }
    string Command { get { return "\"" + (managed?HostPath:typeof(GameDock).Assembly.Location) + "\""; } }
    bool StartsWithWindows() {
        return String.Equals(ReadSetting(@"HKEY_CURRENT_USER\" + runKey, "GameDock", "") as string, Command, StringComparison.OrdinalIgnoreCase);
    }
    void SetStartup() {
        try {
            bool remove = StartsWithWindows();
            using (var key = Registry.CurrentUser.CreateSubKey(runKey)) {
                if (remove) key.DeleteValue("GameDock", false);
                else key.SetValue("GameDock", Command);
            }
        } catch (Exception e) { Alert(T("تعذّر تغيير إعداد بدء التشغيل.", "Could not change the startup setting.") + "\n" + e.Message); }
    }
    [DllImport("shell32.dll",CharSet=CharSet.Unicode)]
    static extern void SHChangeNotify(int eventId,uint flags,string path,IntPtr unused);
    [STAThread] static void Main(string[] args) {
        if(args.Length>0 && args[0]=="--restart" && !WaitForPrevious(args))return;
        if(args.Length==1 && args[0]=="--setup-fps") {Environment.ExitCode=FpsSetup.Configure(false);return;}
        if (args.Contains("--refresh-icon"))
            SHChangeNotify(0x2000,0x0005,System.Reflection.Assembly.GetExecutingAssembly().Location,IntPtr.Zero);
        if(!LivePreview && args.Length>0 && new[]{"--snapshot","--update-check","--launch","--drop","--move","--frames","--player"}.Contains(args[0])){
            Environment.ExitCode=EngineCommand(args);return;
        }
        managed=!LivePreview && args.Length>0 && new[]{"--panel","--full","--context","--update-failed"}.Contains(args[0]);
        panel=managed && args[0]=="--panel";
        bool first;
        using (var mutex = new System.Threading.Mutex(true, managed?@"Local\GameDock.Panel.14":InstanceMutex, out first)) {
            if (!first) return;
            var app=new Application();var dock=new GameDock();
            Guid updateId;
            if(args.Length==2 && args[0]=="--update-failed" && Guid.TryParseExact(args[1],"N",out updateId)) {
                dock.updateStatus=dock.T("تعذّر تشغيل التحديث. استعدنا النسخة السابقة.","The update could not start. Your previous version was restored.");
                ProjectInfo.ClearDownload(updateId);
            }
            if(args.Length==2 && args[0]=="--update-ready" && Guid.TryParseExact(args[1],"N",out updateId)) {
                dock.ContentRendered+=delegate {
                    try {using(var ready=System.Threading.EventWaitHandle.OpenExisting(@"Local\GameDock.Update."+updateId.ToString("N")+".loaded")) ready.Set();}
                    catch(System.Threading.WaitHandleCannotBeOpenedException) {}
                    ProjectInfo.ClearDownload(updateId);
                };
            }
            if(managed)dock.ContentRendered+=delegate{
                try{dock.ShowPanel(args);}catch(Exception){dock.OpenSettings();}
            };
            app.Run(dock);
        }
    }
}
