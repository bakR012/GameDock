using System;
using System.Linq;
using System.Windows.Media.Imaging;
using System.Collections.Generic;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using System.Windows.Interop;

partial class GameDock {
    readonly Grid sceneFrame=new Grid();
    AppearancePass[] passes;
    DispatcherTimer passClock;
    int galleryDetail;
    int selectedScene=Preference("DockScene",0,0,2);
    int reefPalette=Preference("ReefPalette",0,0,2),forgePalette=Preference("ForgePalette",0,0,2);
    int reefDensity=Preference("ReefDensity",2,1,3);
    int reefHabitat=Preference("ReefHabitat",0,0,1);
    bool reefMotion=Preference("ReefMotion",1,0,1)==1,reefBubbles=Preference("ReefBubbles",1,0,1)==1;
    int forgeMetal=Preference("ForgeMetal",0,0,2);
    int shownScene=-1,shownPalette=-1,shownDensity,shownMetal,shownHabitat;
    bool shownMotion,shownBubbles;
    IntPtr reefFocusHook,reefMoveHook;
    FpsWindows.FocusEvent reefFocusEvent;
    void StopReefWatch() {
        if(reefFocusHook!=IntPtr.Zero)FpsWindows.UnhookWinEvent(reefFocusHook);
        if(reefMoveHook!=IntPtr.Zero)FpsWindows.UnhookWinEvent(reefMoveHook);
        reefFocusHook=reefMoveHook=IntPtr.Zero;reefFocusEvent=null;
    }
    void CheckReefVisibility() {
        if(!IsLoaded || closing || ActualWidth<6 || ActualHeight<6)return;
        if(host.gaming || host.settingsTank!=null) {
            foreach(var tank in sceneFrame.Children.OfType<ReefLife>())tank.SetCovered(true);
            return;
        }
        if(reefFocusHook==IntPtr.Zero)return;
        var handle=new WindowInteropHelper(this).Handle;
        bool covered=true;
        foreach(var sample in new[]{new Point(.12,.5),new Point(.5,.5),new Point(.88,.5),new Point(.5,.12),new Point(.5,.88)}) {
            var p=PointToScreen(new Point(ActualWidth*sample.X,ActualHeight*sample.Y));
            if(WindowFromPoint(new System.Drawing.Point((int)p.X,(int)p.Y))==handle){covered=false;break;}
        }
        foreach(var layer in sceneFrame.Children.OfType<ReefLife>())layer.SetCovered(covered);
    }
    bool reefQueued;
    void WatchReef(bool enabled) {
        if(!enabled){StopReefWatch();return;}
        if(reefFocusEvent==null) {
            reefFocusEvent=delegate {
                if(closing || host.gaming || reefQueued)return;
                reefQueued=true;
                Dispatcher.BeginInvoke(new Action(delegate{reefQueued=false;CheckReefVisibility();}),DispatcherPriority.Background);
            };
            reefFocusHook=FpsWindows.SetWinEventHook(3,3,IntPtr.Zero,reefFocusEvent,0,0,0);
            reefMoveHook=FpsWindows.SetWinEventHook(0x000b,0x000b,IntPtr.Zero,reefFocusEvent,0,0,0);
        }
        Dispatcher.BeginInvoke(new Action(CheckReefVisibility),DispatcherPriority.Background);
    }
    internal Point SquidPosition() {
        var centre=new Point(sceneFrame.ActualWidth/2,sceneFrame.ActualHeight/2);
        if(!sceneFrame.IsAncestorOf(icons))return centre;
        // Use the real tile origin, including scrolling and the optional settings button.
        Point origin=icons.TranslatePoint(new Point(),sceneFrame);
        if(Side)centre.Y=origin.Y+Math.Round((centre.Y-origin.Y)/Step)*Step;
        else centre.X=origin.X+Math.Round((centre.X-origin.X)/Step)*Step;
        return centre;
    }
    int Scene {get {int id=host.selectedScene;return id>0 && (LivePreview || host.passes!=null && host.passes[id-1].Owned)?id:0;}}
    string SceneName(int id) {return id==1?"AquaDrift":"Pixel Forge";}
    void StartPassChecks() {
        if(!passes.Any(p=>p.Owned || p.Due))return;
        if(passClock==null){
            passClock=new DispatcherTimer{Interval=TimeSpan.FromHours(1)};
            passClock.Tick+=delegate{RefreshPasses();};passClock.Start();
        }
        RefreshPasses();
    }
    async void RefreshPasses() {
        foreach(var pass in passes) {
            if(closing || gaming)return;
            if(pass.Due && !pass.Busy)await pass.Verify(null);
        }
        if(!closing)RefreshScenes();
    }
    void RefreshScenes() {
        foreach(var dock in new[]{this}.Concat(mirrors)) {
            int old=dock.shownScene,accent=dock.shownPalette,metal=dock.shownMetal;dock.ApplyTheme();
            if(old!=dock.Scene || dock.Scene==2 && (accent!=dock.shownPalette || metal!=dock.shownMetal))
                dock.RenderEntries(dock.entries,false);
        }
        if(settingsWindow!=null && settingsPage==3)DrawSettings();
    }
    void SetScene(int id) {
        if(id!=0 && !LivePreview && !passes[id-1].Owned)return;
        selectedScene=id;SavePreference("DockScene",id);RefreshScenes();
    }
    static void ClipScene(Grid grid,double radius) {
        grid.Tag=radius;
        grid.SizeChanged+=delegate {
            double r=(double)grid.Tag;
            grid.Clip=new RectangleGeometry(new Rect(0,0,grid.ActualWidth,grid.ActualHeight),r,r);
        };
    }
    static ReefLife FillScene(Grid panel,UIElement content,int id,int palette,bool motion,bool bubbles,int density,int habitat,int scale=1) {
        panel.Children.Clear();
        ReefLife tank=null;
        if(id==1){
            panel.Children.Add(new SceneBed(habitat,palette,scale));
            tank=new ReefLife(habitat,motion,bubbles,density,scale);
            panel.Children.Add(tank);
        }
        if(content!=null)panel.Children.Add(content);
        if(tank!=null)panel.Children.Add(tank.Front);
        return tank;
    }
    void PaintScene() {
        if(shell.Child!=sceneFrame)return;
        int id=Scene,palette=id==1?host.reefPalette:host.forgePalette;
        if(shownScene==id && shownHabitat==host.reefHabitat && shownMetal==host.forgeMetal && shownPalette==palette && shownMotion==host.reefMotion &&
            shownBubbles==host.reefBubbles && shownDensity==host.reefDensity)return;
        shownScene=id;shownPalette=palette;shownMotion=host.reefMotion;shownBubbles=host.reefBubbles;shownDensity=host.reefDensity;
        shownMetal=host.forgeMetal;
        double radius=id==2?0:16;
        sceneFrame.Tag=radius;
        sceneFrame.Clip=new RectangleGeometry(new Rect(0,0,sceneFrame.ActualWidth,sceneFrame.ActualHeight),radius,radius);
        row.Margin=id==2?new Thickness(0):new Thickness(6,4,6,4);
        shell.CornerRadius=new CornerRadius(id==2?0:18);
        shownHabitat=host.reefHabitat;
        FillScene(sceneFrame,row,id,palette,shownMotion,shownBubbles,shownDensity,shownHabitat);
        WatchReef(id==1 && shownMotion && SystemParameters.ClientAreaAnimation);
    }

    static Border ForgeSlot(UIElement icon,int palette,int metal) {
        var rim=new Border {BorderThickness=new Thickness(2),BorderBrush=DockArt.Ink("#11151d"),SnapsToDevicePixels=true};
        var light=new Border {BorderThickness=new Thickness(0,0,2,2),BorderBrush=DockArt.Forge.Edges[metal]};
        light.Child=new Border {BorderThickness=new Thickness(2,2,0,0),BorderBrush=DockArt.Ink("#171723"),
            Background=DockArt.Forge.Faces[metal],Child=icon};
        rim.Child=light;
        rim.IsHitTestVisible=false;
        rim.Tag=DockArt.Ink(DockArt.Accent(palette));return rim;
    }
    Border selectedSlot;
    void SelectSlot(Border slot) {
        if(selectedSlot!=null)selectedSlot.BorderBrush=DockArt.Ink("#11151d");
        selectedSlot=slot;if(slot!=null)slot.BorderBrush=(Brush)slot.Tag;
    }
    // Sample sheets contain just a small backdrop and fish frames, or two empty slot states.
    // Draw the icons from the existing virtualised dock. No new game scan or artwork request.
    sealed class GalleryStrip : FrameworkElement {
        readonly int kind;
        readonly ImageSource[] fish=new ImageSource[12];
        readonly Brush[] frames=new Brush[2];
        readonly DispatcherTimer timer=new DispatcherTimer(DispatcherPriority.Background);
        readonly Stopwatch clock=new Stopwatch();
        readonly List<VisualBrush> art=new List<VisualBrush>();
        readonly Brush hover=DockArt.Ink("#33FFFFFF"),glass=DockArt.Ink("#7D101E2E");
        internal bool Running {get{return timer.IsEnabled;}}
        internal int IconCount {get{return art.Count;}}
        internal GalleryStrip(int id,int variant,int palette) {
            kind=id;IsHitTestVisible=false;
            timer.Interval=TimeSpan.FromMilliseconds(50);
            timer.Tick+=delegate{InvalidateVisual();};
            Unloaded+=delegate{Play(false);};
            if(id==0)return;
            if(id==2 && AppearancePass.HasArt(2)){
                for(int i=0;i<2;i++) {
                    var slot=ForgeSlot(null,palette,variant);slot.Width=slot.Height=44;
                    if(i==1)slot.BorderBrush=(Brush)slot.Tag;
                    slot.Measure(new Size(44,44));slot.Arrange(new Rect(0,0,44,44));
                    frames[i]=new VisualBrush(slot);
                }
                return;
            }
            if(id==1 && AppearancePass.HasArt(1))return;
            string name="sample-"+id+"-"+variant+"-"+palette+".png";
            using(var stream=typeof(GameDock).Assembly.GetManifestResourceStream(name)) {
                var sheet=BitmapFrame.Create(stream,BitmapCreateOptions.None,BitmapCacheOption.OnLoad);
                sheet.Freeze();
                if(id==1) {
                    BackgroundTile=Slice(sheet,0,0,468,78);
                    for(int i=0;i<12;i++)fish[i]=Slice(sheet,38*i,78,38,24);
                } else {
                    for(int i=0;i<2;i++)frames[i]=new ImageBrush(Slice(sheet,i*44,0,44,44));
                }
            }
        }
        static ImageSource Slice(BitmapSource sheet,int x,int y,int w,int h) {
            var crop=new CroppedBitmap(sheet,new Int32Rect(x,y,w,h));crop.Freeze();return crop;
        }
        internal ImageSource BackgroundTile {get;private set;}
        internal void UseIcons(IEnumerable<Visual> icons) {
            var list=icons.Take(9).ToArray();
            if(art.Count==list.Length && art.Select(b=>b.Visual).SequenceEqual(list))return;
            art.Clear();
            foreach(var icon in list)art.Add(new VisualBrush(icon){Stretch=Stretch.Uniform,AutoLayoutContent=false});
            InvalidateVisual();
        }
        internal void Play(bool visible) {
            bool animate=visible && IsLoaded && IsVisible && SystemParameters.ClientAreaAnimation &&
                (BackgroundTile!=null || art.Count!=0);
            if(animate==timer.IsEnabled)return;
            if(animate){clock.Start();timer.Start();}
            else{timer.Stop();clock.Stop();InvalidateVisual();}
        }
        protected override void OnRender(DrawingContext dc) {
            double w=ActualWidth,h=ActualHeight;
            if(w<2 || h<2)return;
            double time=clock.Elapsed.TotalSeconds;
            if(BackgroundTile!=null){
                for(int i=0;i<3;i++) {
                    double t=(time/(13+i*4)+.16+.34*i)%1;
                    bool flip=i==1;
                    double x=Math.Round((flip?1-t:t)*(w+40)-20);
                    double y=Math.Round(h*(i==0?.23:i==1?.68:.28)+3*Math.Sin(i+time*1.8));
                    if(flip)dc.PushTransform(new ScaleTransform(-1,1,x,y));
                    dc.DrawImage(fish[i*4+(int)(time*6)%4],new Rect(x-19,y-12,38,24));
                    if(flip)dc.Pop();
                }
            }
            int count=Math.Min(art.Count,Math.Max(1,(int)((w-20)/46)));
            int slots=kind==2?Math.Min(9,Math.Max(1,(int)((w-16)/44))):count;
            double step=kind==2?44:50;
            int focus=slots==0?0:(int)(time/1.25)%Math.Max(1,Math.Min(slots,count));
            for(int i=0;i<slots;i++) {
                double x=Math.Round((w-slots*step)/2+step*i+step/2);
                double y=Math.Round(h/2);
                if(kind==2)dc.DrawRectangle(frames[i==focus?1:0],null,new Rect(x-22,y-22,44,44));
                if(i>=count)continue;
                if(kind==1)dc.DrawRoundedRectangle(glass,null,new Rect(x-21,y-21,42,42),11,11);
                if(kind!=2 && i==focus && Running) {
                    double phase=Math.Sin(Math.PI*(time/1.25%1));
                    dc.PushOpacity(phase);dc.DrawRoundedRectangle(hover,null,new Rect(x-22,y-22,44,44),12,12);dc.Pop();
                    y-=Math.Round(phase*3);
                }
                dc.DrawRectangle(art[i],null,new Rect(x-15,y-15,30,30));
            }
        }
    }
    GalleryStrip galleryPreview;
    Border galleryEmpty;
    bool previewQueued;
    void StopGalleryPreview() {
        if(galleryPreview!=null)galleryPreview.Play(false);
        galleryPreview=null;galleryEmpty=null;
    }
    void RefreshGalleryIcons() {
        if(galleryPreview==null || previewQueued)return;
        previewQueued=true;
        Dispatcher.BeginInvoke(new Action(delegate{
            previewQueued=false;
            if(galleryPreview!=null){BindGalleryIcons();UpdatePreviewVisibility();}
        }),DispatcherPriority.Loaded);
    }
    void BindGalleryIcons() {
        var source=settingsAnchor??this;
        int start=(int)Math.Floor(source.ScrollOffset/source.Step);
        galleryPreview.UseIcons(source.visibleTiles.Where(p=>p.Key>=start)
            .OrderBy(p=>p.Key).Select(p=>p.Value.Content as Visual).Where(v=>v!=null).Select(v=>{
                var rim=v as Border;
                if(rim!=null && rim.Tag is Brush) {
                    var layer=rim.Child as Border;
                    var face=layer==null?null:layer.Child as Border;
                    if(face!=null && face.Child!=null)return (Visual)face.Child;
                }
                return v;
            }));
        if(galleryEmpty!=null)galleryEmpty.Visibility=galleryPreview.IconCount==0?Visibility.Visible:Visibility.Collapsed;
    }
    internal static Grid ScenePreview(int id,int palette,bool motion,bool bubbles,int density,int metal,int habitat=0) {
        var frame=new Grid{Height=88,FlowDirection=FlowDirection.LeftToRight};
        ClipScene(frame,14);
        var icons=new GalleryStrip(id,id==1?habitat:metal,palette);
        if(icons.BackgroundTile!=null) {
            var bed=new Image{Source=icons.BackgroundTile,Stretch=Stretch.Fill};
            RenderOptions.SetBitmapScalingMode(bed,BitmapScalingMode.NearestNeighbor);
            frame.Children.Add(bed);frame.Children.Add(icons);
        }else if(id==1) FillScene(frame,icons,id,palette,motion,bubbles,density,habitat);
        else frame.Children.Add(icons);
        return frame;
    }
    Grid standardPreview;
    int demoHabitat,demoReef,demoMetal,demoForge;
    void DrawSceneShop(StackPanel body) {
        int id=galleryDetail;
        var pass=id==0?null:passes[id-1];
        var product=id==0?null:AppearanceProduct.Catalog[id-1];
        bool locked=id!=0 && !pass.Owned;
        var scene=ScenePreview(id,id==1?(locked?demoReef:reefPalette):(locked?demoForge:forgePalette),
            id==1 && !locked && reefMotion,reefBubbles,reefDensity,locked?demoMetal:forgeMetal,locked?demoHabitat:reefHabitat);
        if(id==0){standardPreview=scene;scene.Background=panelPaint;}
        settingsTank=scene.Children.OfType<ReefLife>().FirstOrDefault();
        galleryPreview=scene.Children.OfType<GalleryStrip>().Single();
        var empty=LabelText(T("أضف ألعابك من المكتبة لرؤيتها هنا","Add games in Library to preview them here"),13);
        empty.Foreground=Brushes.White;empty.TextAlignment=TextAlignment.Center;
        empty.FlowDirection=english?FlowDirection.LeftToRight:FlowDirection.RightToLeft;
        galleryEmpty=new Border{Child=empty,CornerRadius=new CornerRadius(12),Padding=new Thickness(12,6,12,6),
            Background=DockArt.Ink("#C51C1E24"),VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center};
        scene.Children.Add(galleryEmpty);
        BindGalleryIcons();
        var hero=new StackPanel();
        hero.Children.Add(scene);
        var caption=new DockPanel{Margin=new Thickness(3,10,3,2)};
        var state=LabelText(Scene==id?T("مفعّل","Active"):locked?T("معاينة","Preview"):T("متاح","Available"),13,true,"Accent");
        SideItem(caption,state,Dock.Right);
        string name=id==0?T("الشريط العادي","Standard dock"):SceneName(id);
        var title=LabelText(name+(locked?"   ·   "+product.Price:""),17,true);
        if(id!=0){title.FlowDirection=FlowDirection.LeftToRight;title.HorizontalAlignment=HorizontalAlignment.Left;}
        caption.Children.Add(title);hero.Children.Add(caption);
        var panel=Surface(hero);panel.Padding=new Thickness(12);body.Children.Add(panel);
        var tabs=new System.Windows.Controls.Primitives.UniformGrid {Rows=1,Margin=new Thickness(0,9,0,12)};
        for(int i=0;i<=2;i++) {
            int pick=i;
            var tab=SettingButton(i==0?T("العادي","Standard"):SceneName(i),delegate{galleryDetail=pick;DrawSettings();},i==id);
            tab.Padding=new Thickness(3,7,3,7);tabs.Children.Add(tab);
        }
        body.Children.Add(tabs);
        if(id==0)return;
        if(pass.Owned)
            body.Children.Add(SettingButton(selectedScene==id?T("إرجاع الشكل العادي","Use standard dock"):T("طبّق على الشريط","Apply to dock"),
                delegate{SetScene(selectedScene==id?0:id);},selectedScene==id));
        else if(product.Available) {
            body.Children.Add(SettingButton(T("شراء لمرة واحدة","One-time purchase")+"   "+product.Price,delegate{Launch(product.Checkout);},false));
            Detail(body,T("بعد الشراء، أدخل مفتاح الترخيص من رسالة الطلب.","After purchase, enter the license key from your receipt."));
            var field=new PasswordBox {MaxLength=200,Margin=new Thickness(2,3,2,0)};
            System.Windows.Automation.AutomationProperties.SetName(field,T("مفتاح الترخيص","License key"));body.Children.Add(field);
            var message=new TextBlock {TextWrapping=TextWrapping.Wrap};
            Button unlock=null;unlock=SettingButton(T("فتح المظهر","Unlock skin"),async delegate {
                if(pass.Busy)return;unlock.IsEnabled=false;
                var result=await pass.Verify(field.Password);field.Clear();if(closing)return;
                if(result==AppearancePass.Result.Valid){StartPassChecks();RefreshScenes();return;}
                unlock.IsEnabled=true;message.Text=result==AppearancePass.Result.Limit?
                    T("تم بلوغ حد الجهازين.","Both device slots are in use."):result==AppearancePass.Result.Rejected?
                    T("المفتاح غير صالح لهذا المظهر.","This key is not valid for this skin."):
                    T("تعذّر التحقق من الشراء. حاول مرة أخرى.","Could not verify the purchase. Try again.");
            },false);body.Children.Add(unlock);body.Children.Add(message);
        } else Detail(body,T("المعاينة متاحة. يفتح الشراء عند إطلاق المتجر.","Preview available. Purchases open when the shop launches."));
        if(!locked){DrawSkinOptions(body,id);return;}
        if(id==1) {
            Section(body,T("البيئة","Habitat"),new[]{T("البحر","Ocean"),T("النهر","River")},demoHabitat,i=>demoHabitat=i);
            Section(body,T("لون الماء","Water palette"),new[]{demoHabitat==0?T("بحيرة ساحلية","Lagoon"):T("ينبوع","Spring"),T("غسق","Dusk"),T("يشم","Jade")},demoReef,i=>demoReef=i);
        } else {
            Section(body,T("معدن الخانات","Slot finish"),new[]{T("حديد","Iron"),T("برونز","Bronze"),T("سبج","Obsidian")},demoMetal,i=>demoMetal=i);
            Section(body,T("لون التحديد","Slot accent"),new[]{T("فضي","Silver"),T("فيروز","Verdigris"),T("جمشت","Amethyst")},demoForge,i=>demoForge=i);
        }
    }
    void DrawSkinOptions(StackPanel body,int id) {
        if(id==1) {
            Section(body,T("البيئة","Habitat"),new[]{T("البحر · مياه مالحة","Ocean · Saltwater"),T("النهر · مياه عذبة","River · Freshwater")},reefHabitat,
                delegate(int i){reefHabitat=i;SavePreference("ReefHabitat",i);RefreshScenes();});
        }
        Section(body,id==1?T("لون الماء","Water palette"):T("لون التحديد","Slot accent"),id==1?
            new[]{reefHabitat==0?T("بحيرة ساحلية","Lagoon"):T("ينبوع","Spring"),T("غسق","Dusk"),T("يشم","Jade")}:
            new[]{T("فضي","Silver"),T("فيروز","Verdigris"),T("جمشت","Amethyst")},id==1?reefPalette:forgePalette,
            delegate(int i){if(id==1)reefPalette=i;else forgePalette=i;SavePreference(id==1?"ReefPalette":"ForgePalette",i);RefreshScenes();});
        if(id==2) Section(body,T("معدن الخانات","Slot finish"),new[]{T("حديد","Iron"),T("برونز","Bronze"),T("سبج","Obsidian")},forgeMetal,
            delegate(int i){forgeMetal=i;SavePreference("ForgeMetal",i);RefreshScenes();});
        if(id==1){
            Section(body,T("عدد الأسماك","School size"),new[]{T("قليل","Sparse"),T("متوسط","Medium"),T("كثيف","Full")},reefDensity-1,
                delegate(int i){reefDensity=i+1;SavePreference("ReefDensity",reefDensity);RefreshScenes();});
            AddSwitch(body,T("حركة الحوض","Aquarium motion"),reefMotion,delegate(bool on){reefMotion=on;SavePreference("ReefMotion",on?1:0);RefreshScenes();});
            AddSwitch(body,T("فقاعات الهواء","Air bubbles"),reefBubbles,delegate(bool on){reefBubbles=on;SavePreference("ReefBubbles",on?1:0);RefreshScenes();});
        }
    }
    void DrawCollection(StackPanel body,ReefLife closeup) {
        string[] names=reefHabitat==0?
            new[]{T("المهرج","Clownfish"),T("التانغ الأزرق","Blue tang"),T("الينفوخ","Pufferfish"),
                T("التونة صفراء الزعانف","Yellowfin tuna"),T("أبو الشص","Anglerfish"),T("سمكة الراية","Bannerfish"),
                T("الغراما الملكية","Royal gramma"),T("سمكة الشراع","Sailfish")}:
            new[]{T("الكوي","Koi"),T("البيتا","Betta"),T("تروتة قوس قزح","Rainbow trout"),
                T("الفرخ النهري","River perch"),T("السلور أحمر الذيل","Redtail catfish"),T("تترا النيون","Neon tetra"),
                T("سمكة الملاك","Angelfish"),T("السلمون الأحمر","Sockeye salmon")};
        var row=new System.Windows.Controls.Primitives.UniformGrid {Rows=1,Margin=new Thickness(0,4,0,3)};
        for(int i=0;i<names.Length;i++) {
            int index=i;
            var button=SettingButton(names[i],delegate {
                closeup.PreviewSpecies(index);
                var life=sceneFrame.Children.OfType<ReefLife>().FirstOrDefault();
                if(life!=null)life.PreviewSpecies(index);
            },false);
            var icon=new Image {Source=AquariumArt.Fish(reefHabitat,i,0),Height=32,StretchDirection=StretchDirection.DownOnly};
            RenderOptions.SetBitmapScalingMode(icon,BitmapScalingMode.NearestNeighbor);
            button.Content=icon;
            button.ToolTip=names[i];
            System.Windows.Automation.AutomationProperties.SetName(button,names[i]);
            row.Children.Add(button);
        }
        body.Children.Add(row);
    }

    void DrawLiveControls() {
        var w=settingsWindow;
        w.Title="GameDock Live";
        w.FlowDirection=english?FlowDirection.LeftToRight:FlowDirection.RightToLeft;
        var body=new StackPanel {Margin=new Thickness(15)};
        Heading(body,T("تجربة المظاهر","Try dock skins"));
        Section(body,T("المظهر على الدوك","Skin on your dock"),new[]{T("عادي","Standard"),SceneName(1),SceneName(2)},selectedScene,
            delegate(int id){galleryDetail=id;SetScene(id);});
        ReefLife closeup=null;
        if(selectedScene==1) {
            var tank=new Grid {Height=128,Margin=new Thickness(2,10,2,0),FlowDirection=FlowDirection.LeftToRight};
            ClipScene(tank,8);
            closeup=FillScene(tank,null,1,reefPalette,reefMotion,reefBubbles,reefDensity,reefHabitat,2);
            body.Children.Add(tank);
            DrawCollection(body,closeup);
        }
        if(selectedScene==1 && reefHabitat==0 && reefMotion && SystemParameters.ClientAreaAnimation){
            var animals=new WrapPanel();
            foreach(bool shark in new[]{true,false}){
                bool which=shark;
                animals.Children.Add(SettingButton(shark?T("قرش المطرقة","Hammerhead"):T("الحبار العملاق","Giant squid"),delegate{
                    closeup.Visit(which);
                    var life=sceneFrame.Children.OfType<ReefLife>().FirstOrDefault();
                    if(life!=null)life.Visit(which);
                },false));
            }
            body.Children.Add(animals);
        }
        if(selectedScene!=0)DrawSkinOptions(body,selectedScene);
        w.Height=Math.Min(selectedScene==1?716:455,Math.Max(1,settingsAnchor.WorkArea.Height-ActualHeight-18));
        body.Children.Add(SettingButton(T("إنهاء التجربة","End preview"),Close,false));
        w.Content=new ScrollViewer {Content=body,VerticalScrollBarVisibility=ScrollBarVisibility.Auto};
    }
    void ShowSampleTiles() {
        for(int i=0;i<DockArt.Items.Length;i++){
            var img=new Image {Source=DockArt.Items[i],Width=29,Height=29,Stretch=Stretch.Uniform};
            RenderOptions.SetBitmapScalingMode(img,BitmapScalingMode.NearestNeighbor);
            var tile=Tile(img,T("أيقونة للتجربة","Sample icon"),OpenSettings,true);
            Canvas.SetLeft(tile,i*Slot);icons.Children.Add(tile);
        }
    }
}
