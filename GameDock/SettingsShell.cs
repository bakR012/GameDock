using System;
using System.Linq;
using MediaColor=System.Windows.Media.Color;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;

partial class GameDock {
    const int SettingsWidth=840, SettingsHeight=580;
    ScrollViewer pageScroll;
    int drawnPage=-1,drawnDetail;
    bool drawnNarrow;
    static readonly FontFamily symbols=new FontFamily("Segoe MDL2 Assets");
    static TextBlock Symbol(string code,double size) {
        return new TextBlock {Text=code,FontFamily=symbols,FontSize=size,
            VerticalAlignment=VerticalAlignment.Center,HorizontalAlignment=HorizontalAlignment.Center,
            FlowDirection=FlowDirection.LeftToRight};
    }
    static TextBlock LabelText(string title,double size,bool bold=false,string ink="Text") {
        var label=new TextBlock{Text=title,TextWrapping=TextWrapping.Wrap,FontSize=size,
            FontWeight=bold?FontWeights.SemiBold:FontWeights.Normal,VerticalAlignment=VerticalAlignment.Center};
        label.SetResourceReference(TextBlock.ForegroundProperty,ink); return label;
    }
    static Border Surface(UIElement child,string paint="Card",int radius=15) {
        var rim=new Border {Child=child,CornerRadius=new CornerRadius(radius),BorderThickness=new Thickness(1)};
        rim.SetResourceReference(Border.BackgroundProperty,paint);
        rim.SetResourceReference(Border.BorderBrushProperty,"Divider");
        return rim;
    }
    static void AddAbove(DockPanel parent,UIElement child) {
        DockPanel.SetDock(child,Dock.Top);parent.Children.Add(child);
    }
    static void SideItem(DockPanel parent,UIElement child,Dock side) {
        DockPanel.SetDock(child,side);parent.Children.Add(child);
    }
    static FrameworkElement WithSymbol(string label,string code) {
        var stack=new StackPanel {Orientation=Orientation.Horizontal,HorizontalAlignment=HorizontalAlignment.Center};
        var icon=Symbol(code,15);icon.Margin=new Thickness(0,0,8,0);
        stack.Children.Add(icon);stack.Children.Add(new TextBlock{Text=label,VerticalAlignment=VerticalAlignment.Center});
        return stack;
    }
    static void Named(Control c,string label) {
        AutomationProperties.SetName(c,label);
    }
    static bool LightWindows {get{return !Object.Equals(ReadSetting(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize","AppsUseLightTheme",1),0);}}
    static MediaColor WindowsAccent() {
        var value=ReadSetting(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent","AccentColorMenu",null)
            ?? ReadSetting(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\DWM","AccentColor",null);
        if(value is int){
            int rgb=(int)value;
            return MediaColor.FromRgb((byte)rgb,(byte)(rgb>>8),(byte)(rgb>>16));
        }
        return SystemParameters.WindowGlassColor;
    }
    static SolidColorBrush Tint(string baseColor,MediaColor accent,double amount,byte alpha=255) {
        var c=(MediaColor)ColorConverter.ConvertFromString(baseColor);
        Func<byte,byte,byte> mix=(a,b)=>(byte)Math.Round(a+(b-a)*amount);
        var brush=new SolidColorBrush(MediaColor.FromArgb(alpha,mix(c.R,accent.R),mix(c.G,accent.G),mix(c.B,accent.B)));
        brush.Freeze();return brush;
    }
    void RefreshWindowsTheme() {
        if(closing || host!=this)return;
        foreach(var dock in new[]{this}.Concat(mirrors))if(dock.theme==3) {
            dock.ApplyTheme();dock.ApplyAccess();
        }
        SyncColors();
    }
    void SyncColors() {
        if(settingsWindow==null)return;
        bool light=LightWindows;
        IntPtr hwnd=new WindowInteropHelper(settingsWindow).Handle;
        if(hwnd!=IntPtr.Zero && LivePreview) {
            int dark=light?0:1;
            if(DwmSetWindowAttribute(hwnd,20,ref dark,4)!=0)DwmSetWindowAttribute(hwnd,19,ref dark,4);
        }
        SetPalette(light);
    }
    void SetPalette(bool light) { SetPalette(light,WindowsAccent()); }
    void SetPalette(bool light,MediaColor accent) {
        var r=settingsWindow.Resources;
        double lum=accent.R*.2126+accent.G*.7152+accent.B*.0722;
        double strength=light?Math.Min(.88,109/Math.Max(1,lum)):Math.Min(.80,78/Math.Max(1,255-lum));
        var tint=Tint(light?"#08090B":"#FAFAFB",accent,strength);
        r["Accent"]=r["ThumbStroke"]=tint;
        r["ActiveStroke"]=Tint(light?"#BBC0C7":"#777880",tint.Color,.58,178);
        r["Panel"]=Tint(light?"#F7F7F9":"#1C1D20",accent,.028);
        r["Nav"]=Tint(light?"#EDEEF1":"#222327",accent,.045);
        r["Text"]=Color(light?"#212327":"#F4F4F5");
        r["Muted"]=Color(light?"#585B64":"#B9BBC3");
        r["Card"]=Tint(light?"#FFFFFF":"#292A2E",accent,.015);
        r["Button"]=Tint(light?"#F1F2F4":"#35363B",accent,.026);
        r["Divider"]=Color(light?"#0F22232C":"#0FFFFFFF");
        r["Selected"]=Tint(light?"#EFF1F4":"#33353A",tint.Color,light?.12:.17);
        r["ActiveText"]=r["Text"];
        r["ActiveHover"]=Tint(light?"#EBEFF2":"#34353A",tint.Color,.24);
        r["Hover"]=Tint(light?"#E9EAEC":"#414247",tint.Color,.06);
        r["Rail"]=Color(light?"#888C94":"#82848B");
        r["Mark"]=Tint("#30323A",accent,.52);
        r["Danger"]=Color(light?"#943745":"#F6B7BE");
        r["DangerHover"]=Color(light?"#FAE3E6":"#533338");
        r["Frame"]=Tint(light?"#DDDEE1":"#35353A",accent,.06);
        if(SystemParameters.HighContrast) {
            foreach(string key in new[]{"Panel","Nav","Card","Button"})r[key]=SystemColors.WindowBrush;
            foreach(string key in new[]{"Text","Muted","Rail","Divider","ThumbStroke","Danger","Accent","ActiveStroke"})r[key]=SystemColors.WindowTextBrush;
            r["Selected"]=r["ActiveHover"]=SystemColors.HighlightBrush;
            r["ActiveText"]=SystemColors.HighlightTextBrush;
            r["Hover"]=r["DangerHover"]=SystemColors.WindowBrush;
        }
    }
    static ControlTemplate actionTemplate;
    static ControlTemplate ActionTemplate {
        get {
            if(actionTemplate!=null)return actionTemplate;
            var frame=new FrameworkElementFactory(typeof(Border));
            frame.SetValue(Border.CornerRadiusProperty,new CornerRadius(11));
            foreach(var pair in new[] {
                Tuple.Create(Border.BackgroundProperty,"Background"), Tuple.Create(Border.BorderBrushProperty,"BorderBrush"),
                Tuple.Create(Border.BorderThicknessProperty,"BorderThickness"), Tuple.Create(Border.PaddingProperty,"Padding")
            })frame.SetBinding(pair.Item1,new System.Windows.Data.Binding(pair.Item2) {
                RelativeSource=System.Windows.Data.RelativeSource.TemplatedParent});
            var presenter=new FrameworkElementFactory(typeof(ContentPresenter));
            presenter.SetValue(VerticalAlignmentProperty,VerticalAlignment.Center);
            presenter.SetBinding(HorizontalAlignmentProperty,new System.Windows.Data.Binding("HorizontalContentAlignment"){
                RelativeSource=System.Windows.Data.RelativeSource.TemplatedParent});
            frame.AppendChild(presenter);
            return actionTemplate=new ControlTemplate(typeof(Button)){VisualTree=frame};
        }
    }
    Button ActionButton(string label,Action click,bool selected,string normal,string over) {
        var btn=new Button{Content=label,Margin=new Thickness(2),Padding=new Thickness(12,6,12,6),
            MinHeight=34,Cursor=Cursors.Hand,BorderThickness=new Thickness(1),Template=ActionTemplate,
            HorizontalContentAlignment=HorizontalAlignment.Center};
        Named(btn,label);
        btn.SetResourceReference(ForegroundProperty,selected?"ActiveText":"Text");
        Action paint=delegate {
            btn.SetResourceReference(BackgroundProperty,btn.IsMouseOver?over:normal);
            btn.SetResourceReference(BorderBrushProperty,btn.IsKeyboardFocused?"Accent":selected?"ActiveStroke":"Divider");
        };
        paint();
        btn.IsKeyboardFocusedChanged+=delegate{paint();};
        btn.IsMouseDirectlyOverChanged+=delegate{paint();};
        btn.MouseEnter+=delegate{paint();};btn.MouseLeave+=delegate{paint();};
        btn.Click+=delegate{click();};
        return btn;
    }
    Button SettingButton(string caption,Action click,bool selected) {
        return ActionButton(caption,click,selected,selected?"Selected":"Button",selected?"ActiveHover":"Hover");
    }
    Button TabButton(string caption,string glyph,int index,bool narrow) {
        bool active=index==settingsPage;
        var tab=ActionButton(caption,delegate{settingsPage=index;minecraftDetails=false;DrawSettings();},active,active?"Selected":"Nav","Hover");
        tab.BorderThickness=new Thickness(0);tab.HorizontalContentAlignment=HorizontalAlignment.Stretch;
        tab.MinHeight=44;tab.Margin=new Thickness(0,3,0,3);tab.Padding=new Thickness(0);
        var row=new DockPanel{LastChildFill=true};
        var bar=new Border{Width=3,Height=19,CornerRadius=new CornerRadius(2)};
        if(active)bar.SetResourceReference(Border.BackgroundProperty,"Accent");
        SideItem(row,bar,Dock.Left);
        var icon=Symbol(glyph,17);icon.TextAlignment=TextAlignment.Center;icon.Width=narrow?38:42;
        if(!narrow){
            SideItem(row,icon,Dock.Left);
            row.Children.Add(new TextBlock{Text=caption,FontWeight=active?FontWeights.SemiBold:FontWeights.Normal,VerticalAlignment=VerticalAlignment.Center});
        }else{row.Children.Add(icon);tab.ToolTip=caption;}
        tab.Content=row;
        return tab;
    }
    FrameworkElement Navigation(string[] pages,bool narrow) {
        var rail=new DockPanel {Width=narrow?64:184};
        rail.SetResourceReference(BackgroundProperty,"Nav");
        var brand=new StackPanel{Orientation=Orientation.Horizontal,Height=78,Margin=new Thickness(narrow?14:18,0,0,0)};
        var mark=new Border{Width=34,Height=34,CornerRadius=new CornerRadius(10),
            Child=new Image{Source=settingsWindow.Icon,Width=24,Height=24,Stretch=Stretch.Uniform},
            Background=Color("#30323A")};
        mark.SetResourceReference(Border.BackgroundProperty,"Mark");
        brand.Children.Add(mark);
        if(!narrow) {
            var title=LabelText("GameDock",18,true);title.Margin=new Thickness(10,0,0,0);brand.Children.Add(title);
        }
        MakeDraggable(brand);AddAbove(rail,brand);
        if(!narrow) {
            var footer=LabelText("v"+ProjectInfo.Current.ToString(3)+"  ·  bakR",12,false,"Muted");
            footer.FlowDirection=FlowDirection.LeftToRight;footer.Margin=new Thickness(22,10,0,18);
            SideItem(rail,footer,Dock.Bottom);
        }
        var tabs=new StackPanel{Margin=new Thickness(11,0,11,0)};
        string[] glyphs={"\uE713","\uE8F1","\uE7FC","\uE790","\uE946"};
        for(int i=0;i<pages.Length;i++)tabs.Children.Add(TabButton(pages[i]+(i==4 && NotifyUpdate?"  •":""),glyphs[i],i,narrow));
        rail.Children.Add(new ScrollViewer {Content=tabs,VerticalScrollBarVisibility=ScrollBarVisibility.Auto,Focusable=false});
        return rail;
    }
    static Style pageBar;
    static Style PageBar() {
        if(pageBar==null)pageBar=(Style)System.Windows.Markup.XamlReader.Parse(@"
        <Style TargetType='ScrollBar' xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'
               xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>
         <Setter Property='Width' Value='9'/><Setter Property='MinWidth' Value='9'/>
         <Setter Property='Template'><Setter.Value><ControlTemplate TargetType='ScrollBar'>
           <Grid Background='Transparent'>
            <Grid.Resources>
             <Style TargetType='RepeatButton'><Setter Property='Template'><Setter.Value>
              <ControlTemplate TargetType='RepeatButton'><Border Background='Transparent'/></ControlTemplate>
             </Setter.Value></Setter></Style>
            </Grid.Resources>
            <Track x:Name='PART_Track' IsDirectionReversed='True' Orientation='Vertical'>
             <Track.DecreaseRepeatButton><RepeatButton Command='ScrollBar.PageUpCommand'/></Track.DecreaseRepeatButton>
             <Track.Thumb><Thumb><Thumb.Template><ControlTemplate TargetType='Thumb'>
              <Border CornerRadius='3' Margin='5,0' Background='{DynamicResource Rail}'/>
             </ControlTemplate></Thumb.Template></Thumb></Track.Thumb>
             <Track.IncreaseRepeatButton><RepeatButton Command='ScrollBar.PageDownCommand'/></Track.IncreaseRepeatButton>
            </Track>
           </Grid>
         </ControlTemplate></Setter.Value></Setter>
        </Style>");
        return pageBar;
    }
    void MakeDraggable(Panel region) {
        region.Background=Brushes.Transparent;
        region.MouseLeftButtonDown+=delegate(object sender,MouseButtonEventArgs e) {
            if(e.ChangedButton==MouseButton.Left && e.LeftButton==MouseButtonState.Pressed && settingsWindow!=null) {
                settingsWindow.DragMove();e.Handled=true;
            }
        };
    }
    static FrameworkElement RowGlyph(string glyph) {
        if(glyph=="Windows"){
            var logo=new System.Windows.Shapes.Path{Width=16,Height=16,Margin=new Thickness(2,0,14,0),
                VerticalAlignment=VerticalAlignment.Center,SnapsToDevicePixels=true,
                Data=Geometry.Parse("M0,0H7V7H0Z M9,0H16V7H9Z M0,9H7V16H0Z M9,9H16V16H9Z")};
            logo.SetResourceReference(System.Windows.Shapes.Shape.FillProperty,"Muted");
            return logo;
        }
        var icon=Symbol(glyph,16);icon.SetResourceReference(TextBlock.ForegroundProperty,"Muted");
        icon.Margin=new Thickness(2,0,14,0);return icon;
    }
    ContextMenu Choices(Button btn,string[] options,int index,Action<int> apply){
        var menu=new ContextMenu {PlacementTarget=btn,Placement=PlacementMode.Bottom,
            FlowDirection=english?FlowDirection.LeftToRight:FlowDirection.RightToLeft,
            MinWidth=btn.ActualWidth,FontSize=14};
        var palette=settingsWindow.Resources;
        menu.Foreground=(Brush)palette["Text"];
        menu.FontFamily=settingsWindow.FontFamily;
        menu.VerticalOffset=5;
        var outer=new FrameworkElementFactory(typeof(Border));
        outer.SetValue(Border.CornerRadiusProperty,new CornerRadius(14));
        outer.SetValue(Border.BackgroundProperty,palette["Card"]);
        outer.SetValue(Border.BorderBrushProperty,palette["Rail"]);
        outer.SetValue(Border.BorderThicknessProperty,new Thickness(1));
        outer.SetValue(Border.PaddingProperty,new Thickness(5));
        var scroll=new FrameworkElementFactory(typeof(ScrollViewer));
        scroll.SetValue(ScrollViewer.VerticalScrollBarVisibilityProperty,ScrollBarVisibility.Auto);
        scroll.SetValue(MaxHeightProperty,320.0);
        scroll.AppendChild(new FrameworkElementFactory(typeof(ItemsPresenter)));
        outer.AppendChild(scroll);
        menu.Template=new ControlTemplate(typeof(ContextMenu)){VisualTree=outer};
        for(int i=0;i<options.Length;i++) {
            int pick=i;
            bool selected=index==i;
            var item=new MenuItem{Header=options[i],IsChecked=selected,Cursor=Cursors.Hand,Margin=new Thickness(0,1,0,1)};
            var rim=new FrameworkElementFactory(typeof(Border));
            rim.SetValue(Border.CornerRadiusProperty,new CornerRadius(9));
            rim.SetValue(Border.PaddingProperty,new Thickness(12,8,18,8));
            rim.SetValue(Border.BackgroundProperty,palette[selected?"Selected":"Card"]);
            var col=new FrameworkElementFactory(typeof(StackPanel));
            col.SetValue(StackPanel.OrientationProperty,Orientation.Horizontal);
            var mark=new FrameworkElementFactory(typeof(TextBlock));
            mark.SetValue(TextBlock.TextProperty,selected?"\uE73E":"");
            mark.SetValue(TextBlock.FontFamilyProperty,symbols);
            mark.SetValue(TextBlock.ForegroundProperty,palette["Accent"]);
            mark.SetValue(WidthProperty,24.0);
            mark.SetValue(VerticalAlignmentProperty,VerticalAlignment.Center);
            col.AppendChild(mark);
            var value=new FrameworkElementFactory(typeof(TextBlock));
            value.SetValue(TextBlock.TextProperty,options[i]);
            col.AppendChild(value);rim.AppendChild(col);
            var style=new ControlTemplate(typeof(MenuItem)){VisualTree=rim};
            var hot=new Trigger{Property=MenuItem.IsHighlightedProperty,Value=true};
            rim.Name="Choice";
            hot.Setters.Add(new Setter(Border.BackgroundProperty,palette[selected?"ActiveHover":"Hover"],"Choice"));
            style.Triggers.Add(hot);item.Template=style;
            item.Click+=delegate{if(pick!=index){apply(pick);DrawSettings();}};
            menu.Items.Add(item);
        }
        return menu;
    }
    void ChoiceRow(StackPanel body,string label,string glyph,string[] options,int index,Action<int> apply) {
        var row=new DockPanel{Margin=new Thickness(15,6,10,6)};
        Button btn=null;
        btn=SettingButton(options[index],delegate{Choices(btn,options,index,apply).IsOpen=true;},false);
        Named(btn,label);btn.Padding=new Thickness(12,5,12,5);
        var line=new StackPanel{Orientation=Orientation.Horizontal};
        var caption=new TextBlock{Text=options[index],TextTrimming=TextTrimming.CharacterEllipsis,
            MaxWidth=settingsWindow.Width<560?125:255,VerticalAlignment=VerticalAlignment.Center};
        line.Children.Add(caption);
        var arrow=Symbol("\uE70D",11);arrow.Margin=new Thickness(12,0,0,0);line.Children.Add(arrow);
        btn.Content=line;
        SideItem(row,btn,Dock.Right);SideItem(row,RowGlyph(glyph),Dock.Left);
        row.Children.Add(LabelText(label,14));
        var card=Surface(row);card.Margin=new Thickness(0,0,0,8);body.Children.Add(card);
    }
    void DrawSettings() {
        if(settingsWindow==null)return;
        if(LivePreview){DrawLiveControls();return;}
        StopGalleryPreview();
        if(settingsTank!=null)ResumeDockPreview();
        standardPreview=null;
        var w=settingsWindow;
        w.Title=T("إعدادات GameDock","GameDock settings");
        w.FlowDirection=FlowDirection.LeftToRight;
        w.FontSize=14;
        string[] pages={T("عام","General"),T("المكتبة","Library"),T("الألعاب","Games"),T("المظهر","Appearance"),T("عن التطبيق","About")};
        bool narrow=w.Width<720;
        int detail=settingsPage==3?galleryDetail:settingsPage==2 && minecraftDetails?1:0;
        bool same=drawnPage==settingsPage && drawnDetail==detail;
        var oldFocus=Keyboard.FocusedElement as Control;
        string focused=oldFocus!=null && Window.GetWindow(oldFocus)==w ? AutomationProperties.GetName(oldFocus):"";
        double offset=same && pageScroll!=null?pageScroll.VerticalOffset:0;
        drawnPage=settingsPage;drawnDetail=detail;drawnNarrow=narrow;
        var root=new DockPanel {UseLayoutRounding=true,SnapsToDevicePixels=true};
        root.SetResourceReference(BackgroundProperty,"Panel");
        SideItem(root,Navigation(pages,narrow),Dock.Left);
        var main=new DockPanel {Margin=new Thickness(narrow?12:24,0,6,10)};
        var header=new DockPanel{Height=76,Margin=new Thickness(0,0,12,0)};
        MakeDraggable(header);
        string closeText=T("إغلاق الإعدادات","Close settings");
        var close=ActionButton(closeText,w.Close,false,"Panel","Hover");
        close.Content=Symbol("\uE8BB",14);close.Width=36;close.Padding=new Thickness(0);
        close.VerticalAlignment=VerticalAlignment.Center;close.Margin=new Thickness(8,0,0,0);
        close.ToolTip=closeText;close.BorderThickness=new Thickness(0);
        SideItem(header,close,Dock.Right);
        string exitLabel=T("خروج من GameDock","Exit GameDock");
        var exit=ActionButton(exitLabel,QuitDock,false,"Card","DangerHover");
        exit.SetResourceReference(ForegroundProperty,"Danger");
        exit.Content=WithSymbol(exitLabel,"\uE7E8");exit.VerticalAlignment=VerticalAlignment.Center;
        exit.Name="ExitDock";SideItem(header,exit,Dock.Right);
        var heading=LabelText(settingsPage==2 && minecraftDetails?"Minecraft":pages[settingsPage],24,true);
        heading.Margin=new Thickness(1,0,5,0);header.Children.Add(heading);
        AddAbove(main,header);
        var body=new StackPanel{Margin=new Thickness(0,0,12,12)};
        if(settingsPage!=4 && NotifyUpdate)body.Children.Add(SettingButton(
            T("تحديث متاح · ","Update available · ")+published,delegate{settingsPage=4;DrawSettings();},false));
        switch(settingsPage) {
            case 0: DrawDockSettings(body);DrawGeneralSettings(body);break;
            case 1: DrawLibrarySettings(body);break;
            case 2: DrawGameSettings(body);break;
            case 3: DrawAppearanceSettings(body);break;
            default: DrawAbout(body);break;
        }
        if(!SystemParameters.HighContrast)main.Resources[typeof(ScrollBar)]=PageBar();
        pageScroll=new ScrollViewer{VerticalScrollBarVisibility=ScrollBarVisibility.Auto,Content=body,Focusable=false};
        if(galleryPreview!=null){
            if(galleryCard!=null && w.Height>=405) {
                body.Children.Remove(galleryCard);
                galleryCard.Margin=new Thickness(0,0,12,4);
                AddAbove(main,galleryCard);
            } else pageScroll.ScrollChanged+=delegate{
                if(galleryPreview!=null)UpdatePreviewVisibility();
            };
            galleryPreview.Loaded+=delegate{UpdatePreviewVisibility();};
            foreach(var dock in new[]{this}.Concat(mirrors))dock.CheckReefVisibility();
        }
        main.Children.Add(pageScroll);root.Children.Add(main);
        var wrapper=new Border{FlowDirection=FlowDirection.LeftToRight,Child=root,CornerRadius=new CornerRadius(20),
            BorderThickness=new Thickness(1)};
        wrapper.SetResourceReference(Border.BackgroundProperty,"Panel");
        wrapper.SetResourceReference(Border.BorderBrushProperty,"Frame");
        root.SizeChanged+=delegate{
            root.Clip=new RectangleGeometry(new Rect(0,0,root.ActualWidth,root.ActualHeight),19,19);
        };
        root.FlowDirection=english?FlowDirection.LeftToRight:FlowDirection.RightToLeft;w.Content=wrapper;
        pageScroll.ScrollToVerticalOffset(offset);
        if(!String.IsNullOrEmpty(focused)) {
            w.Dispatcher.BeginInvoke(new Action(delegate {
                if(w.Content!=wrapper || !w.IsActive)return;
                var control=FindControl(root,focused);
                if(control!=null)control.Focus();
            }),DispatcherPriority.Loaded);
        }
    }
    static Control FindControl(DependencyObject root,string name) {
        var c=root as Control;
        if(c!=null && c.Focusable && AutomationProperties.GetName(c)==name)return c;
        for(int i=0;i<VisualTreeHelper.GetChildrenCount(root);i++) {
            var found=FindControl(VisualTreeHelper.GetChild(root,i),name);
            if(found!=null)return found;
        }
        return null;
    }
    void Section(StackPanel body,string title,string[] choices,int current,Action<int> select) {
        var panel=new StackPanel();
        var heading=LabelText(title,14,true);heading.Margin=new Thickness(3,0,0,7);
        panel.Children.Add(heading);
        var row=new WrapPanel();
        for(int i=0;i<choices.Length;i++) {
            int choice=i;
            var btn=SettingButton(choices[i],delegate{select(choice);DrawSettings();},i==current);
            btn.MaxWidth=Math.Max(135,settingsWindow.Width-(settingsWindow.Width<720?155:295));
            if(choices[i].Length>27)btn.Content=new TextBlock{Text=choices[i],TextWrapping=TextWrapping.Wrap};
            row.Children.Add(btn);
        }
        panel.Children.Add(row);
        var card=Surface(panel);card.Margin=new Thickness(0,0,0,8);card.Padding=new Thickness(12,10,12,10);
        body.Children.Add(card);
    }
    void PositionPicker(StackPanel body) {
        var panel=new StackPanel();
        var heading=LabelText(T("مكان الشريط","Dock position"),14,true);heading.Margin=new Thickness(3,0,0,8);
        panel.Children.Add(heading);
        var buttons=new UniformGrid{Rows=1,FlowDirection=FlowDirection.LeftToRight};
        string[] names={T("يسار","Left"),T("أعلى","Top"),T("يمين","Right"),T("أسفل","Bottom")};
        for(int i=0;i<4;i++){
            var side=(Dock)i;
            var button=SettingButton(names[i],delegate{
                if(side==edge)return;
                double index=ScrollOffset/Step;
                edge=side;SavePreference("DockEdge",(int)edge);
                SetEdgeLayout();Refresh();UpdateLayout();ScrollTo(index*Step);Position();DrawSettings();
            },edge==side);
            button.Padding=new Thickness(1,8,1,5);
            var stack=new StackPanel();
            var monitor=Surface(null,"Panel",6);monitor.Width=52;monitor.Height=31;monitor.BorderThickness=new Thickness(1);
            monitor.SetResourceReference(Border.BorderBrushProperty,"Rail");
            bool vertical=side==Dock.Left || side==Dock.Right;
            var bar=new Border{Width=vertical?4:27,Height=vertical?16:4,CornerRadius=new CornerRadius(2),Margin=new Thickness(3),
                HorizontalAlignment=side==Dock.Left?HorizontalAlignment.Left:side==Dock.Right?HorizontalAlignment.Right:HorizontalAlignment.Center,
                VerticalAlignment=side==Dock.Top?VerticalAlignment.Top:side==Dock.Bottom?VerticalAlignment.Bottom:VerticalAlignment.Center};
            bar.SetResourceReference(Border.BackgroundProperty,side==edge?"Accent":"Muted");monitor.Child=bar;
            stack.Children.Add(monitor);
            stack.Children.Add(new TextBlock{Text=names[i],TextAlignment=TextAlignment.Center,Margin=new Thickness(0,4,0,0)});
            button.Content=stack;buttons.Children.Add(button);
        }
        panel.Children.Add(buttons);
        var frame=Surface(panel);frame.Padding=new Thickness(12);frame.Margin=new Thickness(0,0,0,8);
        body.Children.Add(frame);
    }
}
