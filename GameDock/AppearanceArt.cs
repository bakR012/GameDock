using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Diagnostics;
using System.Windows.Threading;

// The sample inventory icons are shared by all previews.
internal static class DockArt {
    static readonly Dictionary<string,Brush> inks=new Dictionary<string,Brush>();
    internal static Brush Ink(string color) {
        Brush brush;
        if(!inks.TryGetValue(color,out brush)) {
            brush=(Brush)new BrushConverter().ConvertFromString(color); brush.Freeze(); inks[color]=brush;
        }
        return brush;
    }
    internal static void Block(DrawingContext dc,string color,double x,double y,double w,double h) {
        if(w>0 && h>0) dc.DrawRectangle(Ink(color),null,new Rect(x,y,w,h));
    }
    static DrawingImage Sprite(string[] rows,params string[] palette) {
        var drawing=new DrawingGroup();
        using(var dc=drawing.Open()) {
            for(int y=0;y<rows.Length;y++) for(int x=0;x<rows[y].Length;) {
                char pixel=rows[y][x]; int end=x+1;
                while(end<rows[y].Length && rows[y][end]==pixel) end++;
                if(pixel!='.') Block(dc,palette[pixel-'0'],x,y,end-x,1); x=end;
            }
        }
        drawing.Freeze();var image=new DrawingImage(drawing);image.Freeze();return image;
    }
    internal static readonly DrawingImage[] Items={
        Sprite(new[]{"...000...","..01110..",".0123210.","012333210",".0133210.","..01210..","...010...","....0...."},"#204153","#2b9d9a","#69ddc1","#e0ffdf"),
        Sprite(new[]{".......01","......012",".....012.","....012..",".0.012...","..012....","...20....","..30.0...",".30......"},"#293642","#e9ecd6","#8dacae","#c98648"),
        Sprite(new[]{"...00...","...11...","..0220..","...20...","..0220..",".024320.","02333320","02343320",".022220."},"#273249","#d39e64","#90b8bb","#bc658b","#ffccdb"),
        Sprite(new[]{"....00...","..00110..",".0112210.","011342210","012342210",".0122210.","..01110..","...000..."},"#282e3b","#ad7547","#efc77e","#75b8bf","#f17656")
    };
    internal static string Accent(int palette) {return Forge.Colors[12+palette];}
    internal static class Forge {
        internal static readonly string[] Colors;
        internal static readonly Brush[] Faces=new Brush[3],Edges=new Brush[3];
        static Forge() {
            using(var reader=new System.IO.StreamReader(AppearancePass.OpenPack(1)))
                Colors=SignedPack.Json.Deserialize<string[]>(reader.ReadToEnd());
            for(int i=0;i<3;i++) {
                Faces[i]=Fade(Colors[2*i],Colors[2*i+1]);
                Edges[i]=Fade(Colors[6+2*i],Colors[7+2*i]);
            }
        }
    }
    internal static LinearGradientBrush Fade(string top,string bottom) {
        var brush=new LinearGradientBrush(((SolidColorBrush)Ink(top)).Color,
            ((SolidColorBrush)Ink(bottom)).Color,90);
        brush.Freeze();
        return brush;
    }
}

// The atlas contains eight animation cells per species, followed by the two
// shark poses, the squid blink and six full-width habitat backgrounds.
internal static class AquariumArt {
    internal const int SpeciesPerHabitat=8;
    static readonly BitmapSource[,] fish=new BitmapSource[16,8];
    static readonly BitmapSource[,] shark=new BitmapSource[2,8];
    static readonly BitmapSource[] squid=new BitmapSource[8];
    static readonly BitmapSource[] beds=new BitmapSource[6];
    static readonly BitmapSource[] verticalBeds=new BitmapSource[6];

    static BitmapSource atlas;
    static int visibleTanks;
    internal static void Attach(){visibleTanks++;}
    internal static void Detach(Dispatcher dispatcher) {
        if(visibleTanks>0)visibleTanks--;
        if(visibleTanks!=0)return;
        dispatcher.BeginInvoke(new Action(delegate{
            if(visibleTanks!=0)return;
            foreach(Array images in new Array[]{fish,shark,squid,beds,verticalBeds})Array.Clear(images,0,images.Length);
            atlas=null;
        }),DispatcherPriority.ApplicationIdle);
    }
    static BitmapSource Atlas {get{
        if(atlas==null){
            using(var stream=AppearancePass.OpenPack(0)) {
                atlas=BitmapFrame.Create(stream,BitmapCreateOptions.PreservePixelFormat,BitmapCacheOption.OnLoad);
                atlas.Freeze();
            }
        }
        return atlas;
    }}


    static BitmapSource Crop(BitmapSource atlas,int x,int y,int width,int height) {
        var image=new CroppedBitmap(atlas,new Int32Rect(x,y,width,height));
        image.Freeze();
        return image;
    }

    internal static BitmapSource Background(int habitat,int palette,bool vertical) {
        int row=habitat*3+palette;
        var list=vertical?verticalBeds:beds;
        if(list[row]==null)list[row]=vertical?Crop(Atlas,384+row*64,0,64,512):Crop(Atlas,0,688+row*64,768,64);
        return list[row];
    }
    internal static BitmapSource Fish(int habitat,int species,int frame) {
        int index=habitat*SpeciesPerHabitat+species;
        return fish[index,frame] ?? (fish[index,frame]=Crop(Atlas,frame*48,index*32,48,32));
    }
    internal static BitmapSource Hammerhead(bool biting,int frame) {
        int pose=biting?1:0;
        return shark[pose,frame] ?? (shark[pose,frame]=Crop(Atlas,frame*96,512+pose*40,96,40));
    }
    internal static BitmapSource Squid(int frame) {
        return squid[frame] ?? (squid[frame]=Crop(Atlas,(frame%4)*192,592+(frame/4)*48,192,48));
    }
    internal static void Draw(DrawingContext dc,BitmapSource sprite,double x,double y,bool left) {
        x=Math.Round(x);
        y=Math.Round(y);
        if(left)dc.PushTransform(new ScaleTransform(-1,1,x,0));
        dc.DrawImage(sprite,new Rect(x-sprite.PixelWidth/2,y-sprite.PixelHeight/2,sprite.PixelWidth,sprite.PixelHeight));
        if(left)dc.Pop();
    }
}

internal sealed class SceneBed : FrameworkElement {
    readonly BitmapSource bed,verticalBed;
    readonly int scale;
    internal SceneBed(int habitat,int palette,int scale) {
        bed=AquariumArt.Background(habitat,palette,false);
        verticalBed=AquariumArt.Background(habitat,palette,true);
        this.scale=scale;
        IsHitTestVisible=false;
        FlowDirection=FlowDirection.LeftToRight;
        ClipToBounds=true;
        RenderOptions.SetBitmapScalingMode(this,BitmapScalingMode.NearestNeighbor);
    }

    protected override void OnRender(DrawingContext dc) {
        double height=ActualHeight/scale;
        if(height<1)return;
        dc.PushTransform(new ScaleTransform(scale,scale));
        double width=ActualWidth/scale;
        if(height<=80) {
            for(int x=0;x<width;x+=bed.PixelWidth)
                dc.DrawImage(bed,new Rect(x,0,bed.PixelWidth,height));
        } else {
            // Crop from the middle for short side docks, repeat the deep water for long ones.
            double cap=Math.Min(128,Math.Floor(height/2));
            DrawBand(dc,width,0,0,cap);
            for(double y=cap;y<height-cap;y+=256)
                DrawBand(dc,width,128,y,Math.Min(256,height-cap-y));
            DrawBand(dc,width,512-cap,height-cap,cap);
        }
        dc.Pop();
    }

    void DrawBand(DrawingContext dc,double width,double from,double top,double height) {
        dc.PushClip(new RectangleGeometry(new Rect(0,top,width,height)));
        dc.DrawImage(verticalBed,new Rect(0,top-from,width,verticalBed.PixelHeight));
        dc.Pop();
    }
}

internal sealed class ReefLife : FrameworkElement {
    // Both sides of the icon row paint from one clock, so a fish and its
    // predicted location at the bite cannot drift apart.
    sealed class NearGlass : FrameworkElement {
        readonly ReefLife tank;
        internal NearGlass(ReefLife tank) {
            this.tank=tank;
            IsHitTestVisible=false;
            ClipToBounds=true;
            FlowDirection=FlowDirection.LeftToRight;
            RenderOptions.SetBitmapScalingMode(this,BitmapScalingMode.NearestNeighbor);
        }
        protected override void OnRender(DrawingContext dc) {tank.DrawLayer(dc,true);}
    }

    internal readonly FrameworkElement Front;
    readonly int habitat,density,scale;
    readonly bool motion,bubbles;
    readonly Stopwatch clock=new Stopwatch();
    readonly DispatcherTimer timer=new DispatcherTimer(DispatcherPriority.Background);
    readonly Random random=new Random(Guid.NewGuid().GetHashCode());
    bool covered;
    double time,nextVisit;
    ReefEncounter visitor;
    const int MaxSchool=6;
    readonly int[] eatenUntilLap=new int[MaxSchool];
    int firstSpecies;

    internal ReefLife(int habitat,bool motion,bool bubbles,int density,int scale) {
        this.habitat=habitat;
        this.motion=motion && SystemParameters.ClientAreaAnimation;
        this.bubbles=bubbles;
        this.density=density;
        this.scale=scale;
        Front=new NearGlass(this);
        ClipToBounds=true;
        IsHitTestVisible=false;
        FlowDirection=FlowDirection.LeftToRight;
        RenderOptions.SetBitmapScalingMode(this,BitmapScalingMode.NearestNeighbor);
        timer.Interval=TimeSpan.FromMilliseconds(40);
        timer.Tick+=Tick;
        Loaded+=delegate {AquariumArt.Attach();UpdateClock();};
        Unloaded+=delegate {timer.Stop();clock.Stop();AquariumArt.Detach(Dispatcher);};
        IsVisibleChanged+=delegate {UpdateClock();};
        SizeChanged+=delegate {
            visitor=null;
            Array.Clear(eatenUntilLap,0,eatenUntilLap.Length);
            ScheduleVisit();
            Front.InvalidateVisual();
        };
        ScheduleVisit();
    }

    double TankWidth {get{return ActualWidth/scale;}}
    double TankHeight {get{return ActualHeight/scale;}}
    int Count {
        get {
            int capacity=Math.Max(1,(int)(Math.Max(TankWidth,TankHeight)/40));
            return Math.Min(density*2,capacity);
        }
    }

    internal bool Animating { get {return timer.IsEnabled;} }
    internal void SetCovered(bool value) {
        if(covered==value)return;
        covered=value;
        UpdateClock();
    }

    void UpdateClock() {
        if(motion && IsLoaded && IsVisible && !covered) {
            clock.Start();
            timer.Start();
        } else {
            timer.Stop();
            clock.Stop();
        }
    }

    void ScheduleVisit() {
        nextVisit=habitat==0?time+random.Next(240,541):Double.PositiveInfinity;
    }

    void Tick(object sender,EventArgs e) {
        time=clock.Elapsed.TotalSeconds;
        if(visitor!=null && visitor.HasBitten(time))eatenUntilLap[visitor.Target]=visitor.Lap+1;
        if(visitor!=null && visitor.Done(time))visitor=null;
        if(time>=nextVisit && visitor==null)Visit(random.Next(4)!=0);
        InvalidateVisual();
        Front.InvalidateVisual();
    }

    struct Swimmer {
        internal double X,Y;
        internal int Lap,Species;
        internal bool Left;
    }

    Swimmer Locate(int i,double seconds) {
        double w=TankWidth,h=TankHeight;
        bool left=(i%2)!=0;
        // Keep each lane evenly spaced. The two lanes swim in opposite
        // directions, with independent tail beats and vertical drift.
        double initial=(24+(i+.5)*w/Count)/(w+48);
        if(h>w && !motion)initial=.5;
        double duration=h>w?9+i*.78:Math.Max(9,(w+48)/(left?22:19));
        double turns=(left?1-initial:initial)+seconds/duration;
        int lap=(int)turns;
        double progress=turns-lap;
        double x=(left?1-progress:progress)*(w+48)-24;
        double lane=h>w || Count==1?(i+.5)/Count:(left?.94:.06);
        double y=15+Math.Max(0,h-33)*lane;
        if(motion) {
            y+=1.9*Math.Sin(1.55*seconds+i*2)+1.2*Math.Sin(seconds*.63+i);
        } else if(w>=270 && h>=68) {
            // The gallery's centre is reserved for the four sample icons.
            double side=(w-158)/2;
            x=side*(i/2+1)/(Math.Ceiling(Count/2.0)+1);
            if(left)x=w-x;
            y=15+(h-34)*(i/2)/Math.Max(1,Math.Ceiling(Count/2.0)-1);
        }
        // The rightmost swimmer exits first in one lane and the leftmost
        // exits first in the other. Rotate the species in the same order.
        int stride=Count==1?1:(left?AquariumArt.SpeciesPerHabitat-2:2);
        int species=(firstSpecies+i+lap*stride)%AquariumArt.SpeciesPerHabitat;
        return new Swimmer {X=x,Y=y,Left=left,Lap=lap,Species=species};
    }

    internal void PreviewSpecies(int species) {
        firstSpecies=species;
        visitor=null;
        Array.Clear(eatenUntilLap,0,eatenUntilLap.Length);
        clock.Reset();
        time=0;
        ScheduleVisit();
        UpdateClock();
        InvalidateVisual();
        Front.InvalidateVisual();
    }

    internal bool Visit(bool shark) {
        if(habitat!=0 || !motion || covered || !IsVisible || TankWidth<12 || TankHeight<12)return false;
        ScheduleVisit();
        if(!shark) {
            var dock=Window.GetWindow(this) as GameDock;
            Point centre=dock==null?new Point(TankWidth/2,TankHeight/2):dock.SquidPosition();
            visitor=ReefEncounter.Squid(time,centre);
            return true;
        }
        int target=-1;
        double best=Double.MaxValue;
        Swimmer prey=new Swimmer();
        for(int i=0;i<Count;i++) {
            Swimmer fish=Locate(i,time+ReefEncounter.Bite);
            if(fish.Lap<eatenUntilLap[i])continue;
            if(fish.X<6 || fish.X>TankWidth-6)continue;
            double score=Math.Abs(fish.X-TankWidth/2)+random.NextDouble()*TankWidth*.1;
            if(fish.Left==(fish.X<TankWidth/2))score+=TankWidth*.12;
            if(score<best) {
                target=i;
                best=score;
                prey=fish;
            }
        }
        if(target<0) {
            // A narrow dock can briefly have every fish outside the glass.
            // A passing shark still plays immediately in the preview.
            visitor=ReefEncounter.Pass(time,TankWidth,TankHeight);
        } else {
            bool right=prey.X>TankWidth*.6 || (prey.X>TankWidth*.4 && prey.Left);
            visitor=ReefEncounter.Hunt(time,prey.X,Math.Max(27,prey.Y),right,target,prey.Lap);
        }
        return true;
    }

    protected override void OnRender(DrawingContext dc) {DrawLayer(dc,false);}

    void DrawLayer(DrawingContext dc,bool front) {
        double w=TankWidth,h=TankHeight;
        if(w<1 || h<1)return;
        dc.PushTransform(new ScaleTransform(scale,scale));
        if(!front) {
            if(visitor!=null)visitor.DrawBehind(dc,time,w,h);
            if(bubbles)DrawBubbles(dc,w,h);
        }
        for(int i=0;i<Count;i++) {
            Swimmer fish=Locate(i,time);
            if(front!=((i+fish.Lap)%3==1))continue;
            if(fish.Lap<eatenUntilLap[i])continue;
            if(visitor!=null && visitor.Target==i && visitor.Lap==fish.Lap)
                fish.Y=visitor.PreyDepth(time,fish.Y);
            int frame=(int)(time*(9+i*.55)+3*i)%8;
            var sprite=AquariumArt.Fish(habitat,fish.Species,frame);
            AquariumArt.Draw(dc,sprite,fish.X,fish.Y,fish.Left);
        }
        if(front && visitor!=null)visitor.DrawShark(dc,time,w,h);
        dc.Pop();
    }

    void DrawBubbles(DrawingContext dc,double w,double h) {
        var glint=DockArt.Ink("#cbeaffff");
        var rim=DockArt.Ink("#9091deeb");
        for(int i=0;i<Math.Min(16,2+(int)(Math.Max(w,h)/54));i++) {
            double phase=(time*(9+i%4*2)/(h+6)+i*.371+.17)%1;
            int x=(int)Math.Round((w-5)*((.11+i*.388)%1)+2*Math.Sin(phase*8+i));
            int y=(int)Math.Round(h-(h+6)*phase);
            int size=1+i%3;
            dc.DrawRectangle(glint,null,new Rect(x+1,y,size,1));
            dc.DrawRectangle(rim,null,new Rect(x,y+1,1,size));
            dc.DrawRectangle(rim,null,new Rect(x+size+1,y+1,1,size));
            dc.DrawRectangle(rim,null,new Rect(x+1,y+size+1,size,1));
        }
    }
}
