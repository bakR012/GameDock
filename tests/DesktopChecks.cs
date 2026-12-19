using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using System.Threading.Tasks;

internal static class DesktopChecks {
    internal static readonly bool Sandbox=true;
    [STAThread] public static int Main(string[] args) {
        var app=new Application {ShutdownMode=ShutdownMode.OnExplicitShutdown};
        app.Startup+=async delegate{
            try { await GameDock.CheckSurface(args[0],int.Parse(args[1]),int.Parse(args[2]),args.Length>3 && args[3]=="1");app.Shutdown(0); }
            catch(Exception ex){Console.Error.WriteLine(ex);app.Shutdown(1);}
        };
        return app.Run();
    }
}

partial class GameDock {
    [DllImport("psapi.dll",SetLastError=true)]
    static extern bool GetProcessMemoryInfo(IntPtr process, [Out] byte[] counters,int size);
    static long Resident(Process proc) {
        var buffer=new byte[96];
        if(IntPtr.Size!=8 || !GetProcessMemoryInfo(proc.Handle,buffer,96))return -1;
        return BitConverter.ToInt64(buffer,80);
    }
    static void Require(bool ok,string description) {
        if(!ok)throw new InvalidOperationException(description);
    }
    static void Capture(FrameworkElement root,string file,double width,double height,double scale) {
        var size=new Size(width,height);
        root.Measure(size);root.Arrange(new Rect(size));root.UpdateLayout();
        var bitmap=new RenderTargetBitmap((int)Math.Ceiling(width*scale),(int)Math.Ceiling(height*scale),96*scale,96*scale,PixelFormats.Pbgra32);
        bitmap.Render(root);
        var encoder=new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using(var f=File.Create(file))encoder.Save(f);
    }
#if !BASELINE
    async Task CheckPages(string dir) {
        var w=settingsWindow;
        w.FontFamily=new FontFamily("Segoe UI Variable Text, Segoe UI");
        settingsAnchor=this;
        w.Left=-12080;w.Top=-12100;
        double left=w.Left,top=w.Top;
        foreach(var side in new[]{Dock.Left,Dock.Top,Dock.Right,Dock.Bottom}){
            edge=side;SetEdgeLayout();UpdateLayout();Position();w.UpdateLayout();
            Require(w.Left==left && w.Top==top,"settings moved on "+side);
        }
        Console.WriteLine("PASS fixed settings position across four dock edges");
        using(var trayMenu=TrayActions())Require(trayMenu.Items.Count==2 && DockActions().Items.Count==2,"access menus");
        Require(!WaitForPrevious(new[]{"--restart","bad","bad","bad"}),"restart token");
        string[] names={"General","Library","Games","Appearance","About"};
        foreach(bool en in new[]{true,false})foreach(double scale in new[]{1.0,1.25,1.5}) {
            english=en;
            w.Width=scale==1.25?610:840; w.Height=scale==1.25?470:580;
            SetPalette(scale==1.25);
            for(int i=0;i<5;i++) {
                settingsPage=i; galleryDetail=0;fpsEnabled=i==2;
                DrawSettings();w.UpdateLayout();
                await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
                var exit=FindControl(w,T("خروج من GameDock","Exit GameDock"));
                Require(exit!=null && exit.IsVisible && exit.ActualWidth>50 && exit.TranslatePoint(new Point(),w).Y<80,"visible exit "+i);
                var root=(FrameworkElement)w.Content;
                Capture(root,Path.Combine(dir,(en?"en-":"ar-")+names[i]+"-"+(int)(scale*100)+".png"),w.Width,w.Height,scale);
            }
        }
        english=true;settingsPage=0;DrawSettings();w.UpdateLayout();
        var target=FindControl(w,"Display") as Button;
        Require(target!=null,"display options");
        var menu=Choices(target,new[]{"Primary display","All displays","Display 1 (1920 × 1080)"},0,delegate{});
        menu.ApplyTemplate();
        foreach(MenuItem entry in menu.Items)entry.ApplyTemplate();
        Capture(menu,Path.Combine(dir,"choices.png"),245,142,1);
        Require(((MenuItem)menu.Items[0]).IsChecked,"selected display");
        double first=DesktopRate(Stopwatch.GetTimestamp());
        await Task.Delay(360);
        double second=DesktopRate(Stopwatch.GetTimestamp());
        Console.WriteLine("Desktop sampling "+first+" / "+second);
        Console.WriteLine("PASS 30 settings renders, fixed exit, bilingual pages, menu actions and restart input");
        english=true;settingsPage=3;w.Width=840;w.Height=580;SetPalette(false);
        for(int i=1;i<=2;i++){
            galleryDetail=i;DrawSettings();w.UpdateLayout();
            await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
            Capture((FrameworkElement)w.Content,Path.Combine(dir,"skin"+i+".png"),840,580,1);
        }
        Require(!pageScroll.IsAncestorOf(galleryPreview),"preview pinned");
        var y=galleryPreview.TranslatePoint(new Point(),w).Y;
        pageScroll.ScrollToEnd();w.UpdateLayout();
        Require(galleryPreview.TranslatePoint(new Point(),w).Y==y,"preview moved");
        galleryPreview.Play(true);
        Require(!galleryPreview.Running,"stationary Forge");
        galleryDetail=1;DrawSettings();w.UpdateLayout();await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        galleryPreview.Play(true);
        Require(galleryPreview.Running==(galleryPreview.BackgroundTile!=null && SystemParameters.ClientAreaAnimation),"aquarium motion");
        galleryPreview.Play(false);Require(!galleryPreview.Running,"preview suspended");
        Require(Scene==0 && selectedScene==0,"preview does not change the dock");
        for(int id=1;id<=2;id++)for(int choice=0;choice<(id==1?2:3);choice++)for(int palette=0;palette<3;palette++) {
            var preview=ScenePreview(id,palette,false,true,3,id==2?choice:0,id==1?choice:0);
            Capture(preview,Path.Combine(dir,"test-"+id+"-"+choice+"-"+palette+".png"),468,78,1);
        }
        Console.WriteLine("PASS 15 gallery variants with the standard dock still applied");
#if PRIVATE_ART
        for(int habitat=0;habitat<2;habitat++)for(int palette=0;palette<3;palette++)
        for(int density=1;density<=3;density++)foreach(bool motion in new[]{true,false})foreach(bool bubbles in new[]{true,false}) {
            var preview=ScenePreview(1,palette,motion,bubbles,density,0,habitat);
            w.Content=preview;w.UpdateLayout();await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
            var tank=preview.Children.OfType<ReefLife>().Single();
            Require(tank.Animating==(motion && SystemParameters.ClientAreaAnimation),"animation preference");
            tank.SetCovered(true);Require(!tank.Animating,"pause on coverage");
            tank.SetCovered(false);Require(tank.Animating==(motion && SystemParameters.ClientAreaAnimation),"resume");
        }
        for(int frame=0;frame<8;frame++){
            Require(AquariumArt.Hammerhead(true,frame)!=null && AquariumArt.Squid(frame)!=null,"encounter sprites");
            for(int i=0;i<16;i++)Require(AquariumArt.Fish(i/8,i%8,frame)!=null,"fish sprite");
        }
        Console.WriteLine("PASS 72 aquarium combinations, coverage timer, 16 species and encounter frames");
#endif
        english=false;galleryDetail=1;DrawSettings();w.UpdateLayout();
        Capture((FrameworkElement)w.Content,Path.Combine(dir,"ar-AquaDrift.png"),840,580,1);
        settingsPage=0;DrawSettings();
        SetGameDisplay(screen.DeviceName);
        Require(gaming && shell.Visibility==Visibility.Hidden && GameArtwork.Paused && fpsTimer==null,"game priority independent of FPS");
        SetGameDisplay("other");
        Require(shell.Visibility==Visibility.Visible && gaming,"secondary screen remains accessible");
        SetGameDisplay(null);StopWatchingGames();
        Require(!gaming && !GameArtwork.Paused,"game exit");
        foreach(int n in new[]{0,100,1000}) {
            var list=Enumerable.Range(0,n).Select(x=>"synthetic-"+x).ToArray();
            RenderEntries(list,false);UpdateLayout();
            ScrollTo(n*Slot);UpdateLayout();ShowVisibleTiles();
            Require(visibleTiles.Count<=visibleCount+2,"bounded visible tile count");
        }
        Console.WriteLine("PASS game mode with FPS off, secondary display, restore, empty/100/1000 entries");
        for(int i=0;i<30;i++) {
            settingsPage=i%5;galleryDetail=i%3;DrawSettings();w.UpdateLayout();
            await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        }
        Console.WriteLine("PASS 30 page changes");
    }
#endif
    internal static async Task CheckSurface(string dir,int seconds,int warmup,bool localLibrary) {
        var dock=new GameDock{ShowActivated=false,Topmost=false,WindowStartupLocation=WindowStartupLocation.Manual};
        dock.fpsEnabled=false;
        dock.edge=Dock.Bottom; dock.automatic=true; dock.downloadIcons=false; dock.english=true;
        dock.selectedScene=0;dock.visibleCount=12;dock.SetEdgeLayout();
        dock.Left=-12000;dock.Top=-12000;
        dock.Show();dock.Left=-12000;dock.Top=-12000;
        dock.icons.Width=12*Slot;dock.icons.Height=dock.TileHeight;
        for(int i=0;i<12;i++){
            var img=new Image{Source=DockArt.Items[i%4],Width=28,Height=28};
            var tile=dock.Tile(img,"Sample "+i,delegate{},true);
            Canvas.SetLeft(tile,i*Slot);dock.icons.Children.Add(tile);
#if !BASELINE
            dock.visibleTiles[i]=tile;
#endif
        }
        dock.UpdateLayout();dock.Left=-12000;dock.Top=-12000;
        var content=dock.Content;
        if(seconds>0) {
            using(var p=Process.GetCurrentProcess())
            using(var report=new StreamWriter(Path.Combine(dir,"metrics.csv"))) {
                report.AutoFlush=true;
                report.WriteLine("state,second,residentPrivateBytes,privateBytes,workingSetBytes,cpuMs,handles");
                Grid scene=null;
                foreach(string state in new[]{"standard","aquarium","covered","forge"}) {
                    if(state=="aquarium")dock.Content=scene=ScenePreview(1,0,true,true,2,0);
                    if(state=="covered")foreach(var tank in scene.Children.OfType<ReefLife>())tank.SetCovered(true);
                    if(state=="forge"){scene=null;dock.Content=ScenePreview(2,0,false,false,1,1);}
                    dock.UpdateLayout();dock.Left=-12000;dock.Top=-12000;
                    await Task.Delay(warmup*1000);
                    p.Refresh();var prior=p.TotalProcessorTime;
                    for(int i=1;i<=seconds;i++){
                        await Task.Delay(1000);p.Refresh();
                        var current=p.TotalProcessorTime;
                        report.WriteLine("{0},{1},{2},{3},{4},{5},{6}",state,i,Resident(p),p.PrivateMemorySize64,p.WorkingSet64,(current-prior).Ticks/10000,p.HandleCount);
                        prior=current;
                    }
                }
            }
        }
        dock.Content=content;dock.UpdateLayout();
        dock.settingsWindow=new Window{FontFamily=new FontFamily("Segoe UI")};
        using(var logo=typeof(GameDock).Assembly.GetManifestResourceStream("GameDock.WhiteGlyph.ico"))
            dock.settingsWindow.Icon=BitmapFrame.Create(logo,BitmapCreateOptions.PreservePixelFormat,BitmapCacheOption.OnLoad);
        dock.settingsWindow.WindowStartupLocation=WindowStartupLocation.Manual;
        dock.settingsWindow.Left=-12000;dock.settingsWindow.Top=-12000;dock.settingsWindow.ShowActivated=false;
        dock.settingsWindow.WindowStyle=WindowStyle.None;dock.settingsWindow.ShowInTaskbar=false;
        dock.settingsWindow.Width=555;dock.settingsWindow.Height=455;
        dock.settingsWindow.SetResourceReference(Window.BackgroundProperty,"Panel");
        dock.settingsWindow.SetResourceReference(Window.ForegroundProperty,"Text");
        dock.SyncColors();dock.settingsWindow.Show();
#if BASELINE
        foreach(int skin in new[]{1,2})for(int variant=0;variant<(skin==1?2:3);variant++)for(int palette=0;palette<3;palette++){
            var tile=ScenePreview(skin,palette,false,true,3,skin==1?0:variant,skin==1?variant:0);
            Capture(tile,Path.Combine(dir,"sample-"+skin+"-"+variant+"-"+palette+".png"),468,78,1);
        }
        Console.WriteLine("PASS baked shop previews");
        dock.DrawSettings();
        Capture(dock.settingsWindow,Path.Combine(dir,"original.png"),555,455,1);
#else
        if(localLibrary) {
            dock.detected=await Task.Factory.StartNew<GameScan>(GameScan.Read);
            dock.RenderEntries(dock.Entries(),false);dock.UpdateLayout();
            await Task.Delay(800);
            Console.WriteLine("Local preview input count "+dock.visibleTiles.Count);
        }
        await dock.CheckPages(dir);
#endif
        dock.settingsWindow.Close();
        dock.Close();
        Console.WriteLine("PASS desktop surfaces");
    }
}
