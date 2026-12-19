using System;
using System.Windows;
using System.Windows.Media;

// The squid belongs to the background plane. Only the hammerhead crosses
// the glass in front of the game icons.
internal sealed class ReefEncounter {
    internal const double Bite=5;
    const double SquidDuration=2.24;
    const double SharkDuration=10.5;
    readonly double start,x,y;
    readonly bool shark,right;
    internal readonly int Target,Lap;

    ReefEncounter(double start,bool shark,double x,double y,bool right,int target,int lap) {
        this.start=start;
        this.shark=shark;
        this.x=x;
        this.y=y;
        this.right=right;
        Target=target;
        Lap=lap;
    }

    internal static ReefEncounter Squid(double start,Point centre) {
        return new ReefEncounter(start,false,centre.X,centre.Y,false,-1,0);
    }
    internal static ReefEncounter Pass(double start,double width,double height) {
        return new ReefEncounter(start,true,width/2,height/2,true,-1,0);
    }
    internal static ReefEncounter Hunt(double start,double x,double y,bool right,int target,int lap) {
        return new ReefEncounter(start,true,x,y,right,target,lap);
    }
    internal bool Done(double now) {return now-start>=(shark?SharkDuration:SquidDuration);}
    internal bool HasBitten(double now) {return Target>=0 && now-start>=Bite;}
    internal double PreyDepth(double now,double current) {
        return current+(y-current)*Ease((now-start-Bite+1.1)/1.1);
    }

    internal void DrawBehind(DrawingContext dc,double now,double width,double height) {
        if(shark)return;
        double t=now-start;
        if(t<0 || t>=SquidDuration)return;
        // The lids snap apart, the pupil tracks across the glass, then shuts.
        int frame;
        if(t<.15)frame=(int)(t/.05);
        else if(t<.82)frame=3;
        else if(t<.89)frame=4;
        else if(t<1.96)frame=5;
        else if(t<2.13)frame=6;
        else if(t<2.19)frame=7;
        else frame=0;

        double alpha=Math.Min(1,Math.Min(t/.09,(SquidDuration-t)/.08));
        dc.PushOpacity(alpha);
        dc.DrawRectangle(DockArt.Ink("#45081832"),null,new Rect(0,0,width,height));
        // The eye is four pixels left of the centre of the sprite.
        AquariumArt.Draw(dc,AquariumArt.Squid(frame),x+4,y,false);
        dc.Pop();
    }

    static double Ease(double t) {
        t=Math.Max(0,Math.Min(1,t));
        return t*t*(3-2*t);
    }

    internal void DrawShark(DrawingContext dc,double now,double width,double height) {
        if(!shark)return;
        double t=now-start;
        double contact=right?x:width-x;
        // Local mouth position is (81,27) on a 96 x 40 frame.
        double strike=contact-33;
        double approach=strike-Math.Min(84,contact*.39);
        double centre;
        if(Target<0)centre=-50+(width+100)*t/SharkDuration;
        else if(t<4.46)centre=-50+(approach+50)*t/4.46;
        else if(t<Bite)centre=approach+(strike-approach)*Ease((t-4.46)/.54);
        else centre=strike+(width+50-strike)*(t-Bite)/(SharkDuration-Bite);

        double dive=Ease((t-3.5)/1.5)*(1-Ease((t-Bite)/1.7));
        double cruise=height/2+Math.Sin(t*1.6)*2;
        double depth=cruise+(y-7-cruise)*dive;
        // A hunt along a vertical dock stays in the prey's section of water.
        if(height>width)depth=y-7+2*Math.Sin(t*1.6);
        int beat=(int)(t*8+Ease((t-4.1)/1.4)*9)%8;
        bool jaw=Target>=0 && t>Bite-.28 && t<Bite+.06;
        AquariumArt.Draw(dc,AquariumArt.Hammerhead(jaw,beat),right?centre:width-centre,depth,!right);
        if(HasBitten(now))DrawSplash(dc,t-Bite);
    }

    void DrawSplash(DrawingContext dc,double age) {
        if(age>=1)return;
        dc.PushOpacity(1-Ease(age));
        for(int i=0;i<16;i++) {
            double reach=(1-Math.Exp(-age*4))*(6+i%6*3);
            double px=x+reach*Math.Cos(i*2.4);
            double py=y+reach*.6*Math.Sin(i*2.4)-age*7;
            string tint=i%4==0?"#b6ffff":i%2==0?"#ef4555":"#a32949";
            dc.DrawRectangle(DockArt.Ink(tint),null,new Rect(Math.Round(px),Math.Round(py),1+i%3,1+i%2));
        }
        dc.Pop();
    }
}
