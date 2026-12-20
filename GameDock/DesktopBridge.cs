using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using System.Diagnostics;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using UIA=System.Windows.Automation;

partial class GameDock {
    // The interactive helper is temporary. The resident Win32 process owns the HUD and the single-instance mutex.
    static bool managed, panel, catalogOnly;
    static string HostPath {
        get {return Path.Combine(Path.GetDirectoryName(typeof(GameDock).Assembly.Location),"GameDock.exe");}
    }
    static void Field(BinaryWriter writer,string value) {
        byte[] bytes=Encoding.UTF8.GetBytes(value??"");
        writer.Write(bytes.Length);writer.Write(bytes);
    }
    void Inventory() {
        if(File.Exists(settings))folder=File.ReadAllText(settings);
        if(automatic)detected=GameScan.Read();
        entries=Entries();
    }
    string ItemKey(string id) {return automatic || SelectedMinecraft(id)?id:InFolder(id);}
    void WriteLibrary(BinaryWriter w) {
        Inventory();
        var paths=detected.Watches.Select(s=>s.Split('|')[0])
            .Concat(new[]{automatic?Path.Combine(Path.GetDirectoryName(settings),"Pinned"):folder})
            .Where(d=>!String.IsNullOrEmpty(d) && Directory.Exists(d)).Distinct(Paths).Take(60).ToArray();
        w.Write(0x31444752);w.Write(paths.Length);
        foreach(var path in paths)Field(w,path);
        var labels=fpsLegacy.Take(512).ToArray();w.Write(labels.Length);
        foreach(var path in labels)Field(w,path);
        w.Write(NotifyUpdate?1:0);
        w.Write(entries.Length);
        for(int i=0;i<entries.Length;i++){
            string id=entries[i],file="",args="",proof="",steam=null;
            InstalledGame game=null;ManualGame manual=null;
            if(SelectedMinecraft(id)){
                proof=minecraft==null?"":minecraft.Target;
            }else if(automatic && !DockPins.IsPin(id)){
                if(detected.Games.TryGetValue(id,out game) && GameScan.Ready(game)) {
                    file=game.Target;args=game.LaunchArguments(lastMinecraftProfile);proof=game.Proof;
                    if(id.StartsWith("steam-"))steam=id.Substring(6);
                }
            }else{
                file=automatic?pins.FileFor(id):InFolder(id);
                if(automatic)manual=pins.Item(id);else manualGames.TryGetValue(id,out manual);
                if(manual!=null){proof=manual.Target;steam=manual.SteamId;}
            }
            string title=SelectedMinecraft(id)?"Minecraft":game!=null?game.Title:manual!=null?manual.Title:Path.GetFileNameWithoutExtension(file);
            Field(w,id);Field(w,title);Field(w,file);Field(w,args);Field(w,proof);
            // Only export display-size pixels. Never pass commands through a file or a command shell.
            if(i>=256){w.Write(0);continue;}
            byte[] pixels=null;
            try{
                var button=EntryTile(i);
                var child=button.Content as FrameworkElement;
                if(child!=null){
                    var box=child as System.Windows.Controls.Grid;
                    if(box!=null && (box.Children.OfType<System.Windows.Controls.TextBlock>().Any() ||
                       Object.Equals(ReadSetting(prefs+@"\Artwork",GameArtwork.Normalize(title),0),1))){
                        var art=GameArtwork.Get(title,steam,false,null,false).GetAwaiter().GetResult()
                            ??GameArtwork.LastLocal(title,steam).GetAwaiter().GetResult();
                        if(art!=null){box.Children.Clear();box.Children.Add(new System.Windows.Controls.Image{Source=art});}
                    }
                    button.Content=null;
                    child.Measure(new Size(32,32));child.Arrange(new Rect(0,0,32,32));
                    var image=new RenderTargetBitmap(32,32,96,96,PixelFormats.Pbgra32);
                    image.Render(child);pixels=new byte[4096];image.CopyPixels(pixels,128,0);
                }
            }catch(Exception){pixels=null;}
            w.Write(pixels==null?0:pixels.Length);
            if(pixels!=null)w.Write(pixels);
        }
    }
    internal static bool PlayerControls(System.Collections.Generic.IEnumerable<string> controls) {
        bool exit=false,playback=false;
        foreach(var text in controls) {
            string name=(text??"").Trim().ToLowerInvariant();
            if(name.Contains("f11"))continue;
            if(name.StartsWith("exit full screen") || name.StartsWith("exit fullscreen") ||
               name.StartsWith("الخروج من وضع ملء الشاشة") || name.StartsWith("إنهاء وضع ملء الشاشة") ||
               name.StartsWith("خروج من ملء الشاشة") || name.StartsWith("الخروج من ملء الشاشة") ||
               name.StartsWith("quitter le mode plein écran") || name.StartsWith("salir de pantalla completa") ||
               name.StartsWith("vollbildmodus beenden")) {
                exit=true;
                if(name.Contains("(f)"))playback=true;
            }
            if(name=="play" || name.StartsWith("play (") || name.StartsWith("pause") ||
               name.StartsWith("mute") || name.StartsWith("unmute") || name.StartsWith("volume") ||
               name.StartsWith("كتم الصوت") || name.StartsWith("إلغاء كتم") || name.StartsWith("إيقاف مؤقت") ||
               name.StartsWith("تشغيل") || name.StartsWith("silenciar") || name.StartsWith("pausa") ||
               name.StartsWith("lecture") || name.StartsWith("wiedergabe") || name.StartsWith("stumm"))playback=true;
            if(exit && playback)return true;
        }
        return false;
    }
    static bool ExactPlayerControl(IntPtr hwnd) {
        if(hwnd!=FpsWindows.GetForegroundWindow())return false;
        var root=UIA.AutomationElement.FromHandle(hwnd);
        var page=root.FindFirst(UIA.TreeScope.Descendants,new UIA.PropertyCondition(UIA.AutomationElement.ControlTypeProperty,UIA.ControlType.Document));
        if(page==null)return false;
        var controls=page.FindAll(UIA.TreeScope.Descendants,new UIA.PropertyCondition(UIA.AutomationElement.ControlTypeProperty,UIA.ControlType.Button));
        int limit=Math.Min(controls.Count,250);
        return PlayerControls(Enumerable.Range(0,limit).Select(i=>controls[i].Current.Name)) && hwnd==FpsWindows.GetForegroundWindow();
    }
    static int EngineCommand(string[] args){
        try{
            if(args[0]=="--player"){
                long hwnd;
                return args.Length==2 && long.TryParse(args[1],out hwnd) && ExactPlayerControl(new IntPtr(hwnd))?10:0;
            }
            if(args[0]=="--frames"){
                int pid;
                if(args.Length!=2 || !int.TryParse(args[1],out pid) || pid<=0)return 1;
                using(var stream=new BinaryWriter(Console.OpenStandardOutput()))
                using(var parent=Console.OpenStandardInput())
                using(var meter=new FpsSession(pid)){
                    var stop=System.Threading.Tasks.Task.Run(()=>parent.ReadByte());
                    try {
                        while(!stop.Wait(250)){
                            if(meter.RequiresSetup)return 5;
                            stream.Write(meter.Reading(Stopwatch.GetTimestamp()));stream.Flush();
                        }
                    }finally{meter.Dispose();meter.Completion.Wait(1600);}
                }
                return 0;
            }
            catalogOnly=true;
            var app=new Application{ShutdownMode=ShutdownMode.OnExplicitShutdown};
            var dock=new GameDock();
            if(args[0]=="--snapshot"){
                using(var output=new BinaryWriter(Console.OpenStandardOutput()))dock.WriteLibrary(output);
                return 0;
            }
            if(args[0]=="--update-check"){
                if(dock.checkAtStartup){
                    var ticks=ReadSetting(prefs,"LastUpdateCheckUtc",null);
                    long age=ticks is long ? DateTime.UtcNow.Ticks-(long)ticks : Int64.MaxValue;
                    if(age<0 || age>=TimeSpan.TicksPerDay){
                        var release=ProjectInfo.Check().GetAwaiter().GetResult();
                        Microsoft.Win32.Registry.SetValue(prefs,"LatestStableVersion",release.Version.ToString());
                        Microsoft.Win32.Registry.SetValue(prefs,"LastUpdateCheckUtc",DateTime.UtcNow.Ticks,Microsoft.Win32.RegistryValueKind.QWord);
                        if(release.Version>ProjectInfo.Current)return 8;
                    }
                }
                return 0;
            }
            dock.Inventory();
            using(var input=new BinaryReader(Console.OpenStandardInput())){
                if(args[0]=="--drop"){
                    int at=input.ReadInt32(),n=input.ReadInt32();
                    if(n<=0 || n>100 || at<0)return 2;
                    var files=new string[n];
                    for(int j=0;j<n;j++){files[j]=ReadKey(input);if(!Path.IsPathRooted(files[j]))return 2;}
                    return dock.ArrangeItems(files,false,at)?0:2;
                }
                string id=ReadKey(input);
                int index=Array.IndexOf(dock.entries,id);
                if(index<0)return 2;
                if(args[0]=="--move"){
                    int gap=input.ReadInt32();
                    return gap>=0 && dock.ArrangeItems(new[]{dock.ItemKey(id)},true,gap)?0:2;
                }
                if(args[0]=="--launch"){
                    var entry=dock.EntryTile(index);
                    entry.RaiseEvent(new RoutedEventArgs(System.Windows.Controls.Button.ClickEvent));
                    if(dock.resolvingProfile || dock.settingsWindow!=null){
                        var clock=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(100)};
                        clock.Tick+=delegate{if(!dock.resolvingProfile && dock.settingsWindow==null)app.Shutdown();};
                        clock.Start();app.Run();
                    }
                    return 0;
                }
            }
        }catch(Exception){return 2;}
        return 2;
    }
    static string ReadKey(BinaryReader r){
        int size=r.ReadInt32();if(size<1 || size>131072)throw new InvalidDataException();
        byte[] data=r.ReadBytes(size);if(data.Length!=size)throw new EndOfStreamException();
        return Encoding.UTF8.GetString(data);
    }
    void ShowPanel(string[] args){
        if(args[0]=="--panel"){OpenSettings();return;}
        if(args[0]=="--context"){
            string id;
            using(var reader=new BinaryReader(Console.OpenStandardInput()))id=ReadKey(reader);
            Inventory();Refresh();UpdateLayout();
            int i=Array.IndexOf(entries,id);
            if(i<0){OpenSettings();return;}
            ScrollTo(i*Step);UpdateLayout();ShowVisibleTiles();
            System.Windows.Controls.Button tile;
            if(!visibleTiles.TryGetValue(i,out tile)){OpenSettings();return;}
            OpenItemMenu(tile,ItemKey(id));
        }
    }
}
