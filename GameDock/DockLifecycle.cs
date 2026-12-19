using System;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Threading;
using Forms=System.Windows.Forms;

partial class GameDock {
    bool restartPending;
    void QuitDock() {
        if(host.closing || host.installingUpdate)return;
        host.Close();
    }
    // A new process first acknowledges its identity, then waits for this instance to
    // finish cleanup. A failed launch leaves the old dock and its mutex intact.
    async void RestartDock() {
        if(host!=this){host.RestartDock();return;}
        if(restartPending || closing || installingUpdate || LivePreview)return;
        restartPending=true;
        try {
            var token=Guid.NewGuid().ToString("N");
            using(var ready=new EventWaitHandle(false,EventResetMode.ManualReset,@"Local\GameDock.Restart."+token))
            using(var self=Process.GetCurrentProcess())
            using(var child=Process.Start(new ProcessStartInfo(typeof(GameDock).Assembly.Location,
                "--restart "+self.Id+" "+self.StartTime.ToUniversalTime().Ticks+" "+token){UseShellExecute=false})) {
                bool ok=await Task.Run(()=>ready.WaitOne(8000));
                if(!ok || child.HasExited)throw new InvalidOperationException();
                if(!closing)QuitDock();
            }
        } catch(Exception) {
            if(!closing)Alert(T("لم تكتمل إعادة التشغيل. التطبيق ما زال يعمل.","Could not restart. GameDock is still running."));
        } finally {restartPending=false;}
    }
    static bool WaitForPrevious(string[] args) {
        int pid;long birth;Guid token;
        if(args.Length!=4 || !Int32.TryParse(args[1],out pid) || !Int64.TryParse(args[2],out birth) ||
            !Guid.TryParseExact(args[3],"N",out token))return false;
        try {
            using(var previous=Process.GetProcessById(pid))
            using(var ready=EventWaitHandle.OpenExisting(@"Local\GameDock.Restart."+token.ToString("N"))) {
                if(previous.StartTime.ToUniversalTime().Ticks!=birth ||
                    !Paths.Equals(previous.MainModule.FileName,typeof(GameDock).Assembly.Location))return false;
                ready.Set();return previous.WaitForExit(15000);
            }
        } catch(Exception){return false;}
    }
    Forms.ContextMenuStrip TrayActions() {
        var menu=new Forms.ContextMenuStrip {ShowImageMargin=false,RightToLeft=english?Forms.RightToLeft.No:Forms.RightToLeft.Yes};
        menu.Items.Add(T("إعادة تشغيل GameDock","Restart GameDock"),null,delegate{RestartDock();});
        menu.Items.Add(T("خروج من GameDock","Exit GameDock"),null,delegate{QuitDock();});
        menu.Opening+=delegate{foreach(Forms.ToolStripItem item in menu.Items)item.Enabled=!installingUpdate && !restartPending;};
        return menu;
    }
    ContextMenu DockActions() {
        var menu=new ContextMenu{FlowDirection=english?FlowDirection.LeftToRight:FlowDirection.RightToLeft};
        var restart=new MenuItem{Header=T("إعادة تشغيل GameDock","Restart GameDock")};
        var quit=new MenuItem{Header=T("خروج من GameDock","Exit GameDock")};
        restart.Click+=delegate{host.RestartDock();};quit.Click+=delegate{host.QuitDock();};
        menu.Items.Add(restart);menu.Items.Add(quit);
        menu.Opened+=delegate{restart.IsEnabled=quit.IsEnabled=!host.installingUpdate && !host.restartPending;};
        return menu;
    }

    bool gameMode=Preference("GameMode",1,0,1)==1, gaming,queuedFocus,refreshDeferred,scanDeferred;
    string gameDisplay;
    IntPtr gameHook;
    FpsWindows.FocusEvent gameEvent;
    DispatcherTimer returnDelay;
    DispatcherTimer focusFallback;
    void StopWatchingGames() {
        if(gameHook!=IntPtr.Zero)FpsWindows.UnhookWinEvent(gameHook);
        gameHook=IntPtr.Zero;gameEvent=null;
        if(focusFallback!=null){focusFallback.Stop();focusFallback=null;}
        if(closing && returnDelay!=null)returnDelay.Stop();
    }
    void WatchGames() {
        StopWatchingGames();
        if(host!=this || LivePreview || closing)return;
        if(!gameMode)SetGameDisplay(null);
        if(!gameMode && !fpsEnabled)return;
        gameEvent=delegate{QueueGameFocus();};
        gameHook=FpsWindows.SetWinEventHook(3,3,IntPtr.Zero,gameEvent,0,0,0);
        if(gameHook==IntPtr.Zero){
            focusFallback=new DispatcherTimer{Interval=TimeSpan.FromSeconds(2)};
            focusFallback.Tick+=delegate{QueueGameFocus();};focusFallback.Start();
        }
        QueueGameFocus();
    }
    void QueueGameFocus() {
        if(queuedFocus || closing || (!gameMode && !fpsEnabled) || host!=this || LivePreview)return;
        queuedFocus=true;
        Dispatcher.BeginInvoke(new Action(delegate {
            queuedFocus=false;
            if(closing || (!gameMode && !fpsEnabled))return;
            var window=FpsWindows.GetForegroundWindow();
            int pid=FpsWindows.RenderingPid(window);
            bool game=pid>0 && RecognizeWindow(pid,window);
            SetGameDisplay(gameMode && game?Forms.Screen.FromHandle(window).DeviceName:null);
            FollowGame(window,game?pid:0);
        }),DispatcherPriority.Background);
    }
    void SetGameDisplay(string name) {
        if(gameDisplay==name)return;
        gameDisplay=name;
        gaming=name!=null;
        GameArtwork.Paused=gaming;
        if(returnDelay!=null)returnDelay.Stop();
        ApplyGameVisibility();
        if(gaming) {
            GameArtwork.TrimRecent();
            return;
        }
        if(returnDelay==null) {
            returnDelay=new DispatcherTimer{Interval=TimeSpan.FromMilliseconds(1500)};
            returnDelay.Tick+=delegate {
                returnDelay.Stop();
                if(gaming || closing)return;
                bool refresh=refreshDeferred,scan=scanDeferred;
                scanDeferred=refreshDeferred=false;
                if(refresh)Refresh();
                if(scan && automatic)ScanGames();
                if(passClock!=null)RefreshPasses();
                StartupUpdateCheck();
            };
        }
        returnDelay.Start();
    }
    void ApplyGameVisibility() {
        foreach(var dock in new[]{this}.Concat(mirrors)) {
            bool hide=gaming && Paths.Equals(gameDisplay,dock.screen.DeviceName);
            dock.IsHitTestVisible=!hide;
            dock.shell.Visibility=hide?Visibility.Hidden:Visibility.Visible;
            if(gaming)dock.StopScroll();
            dock.CheckReefVisibility();
        }
        if(galleryPreview!=null)UpdatePreviewVisibility();
    }
    ReefLife settingsTank;
    void ResumeDockPreview() {
        settingsTank=null;
        foreach(var dock in new[]{this}.Concat(mirrors))dock.CheckReefVisibility();
    }
    void UpdatePreviewVisibility() {
        if(galleryPreview==null)return;
        bool shown=settingsWindow!=null && settingsWindow.IsVisible && settingsWindow.IsActive &&
            settingsWindow.WindowState!=WindowState.Minimized && !gaming && galleryPreview.IsVisible &&
            pageScroll!=null && pageScroll.IsAncestorOf(galleryPreview);
        if(shown){
            var p=galleryPreview.TranslatePoint(new Point(),pageScroll);
            shown=p.Y+galleryPreview.ActualHeight>0 && p.Y<pageScroll.ActualHeight;
        }
        galleryPreview.Play(shown);
        if(settingsTank!=null)settingsTank.SetCovered(!shown);
    }
}
