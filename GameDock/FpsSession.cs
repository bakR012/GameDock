using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Security.Principal;
using System.Threading;
using System.Threading.Tasks;

// One foreground target. The UI only reads the most recent numeric sample.
// The optional Windows service remains compatible with existing installations.
internal sealed class FpsSession : IDisposable {
    readonly CancellationTokenSource stop=new CancellationTokenSource();
    readonly Task run;
    readonly int pid;
    readonly Func<int,IFpsCapture> create;
    volatile IFpsCapture current;
    volatile int failure;
    int disposed;
    internal Task Completion {get{return run;}}
    internal bool RequiresSetup {get{return failure==5;}}
    internal bool Reconnecting {get{return failure!=0 && failure!=5;}}
    internal static bool NeedsConsent() {
        using(var identity=WindowsIdentity.GetCurrent()) {
            var user=new WindowsPrincipal(identity);
            return !user.IsInRole(WindowsBuiltInRole.Administrator) && !user.IsInRole(new SecurityIdentifier("S-1-5-32-559"));
        }
    }
    static IFpsCapture Open(int target) {
        if(FpsBroker.Installed())return new FpsBroker(target);
        return new NativeFrames(target);
    }
    internal FpsSession(int target,Task predecessor=null,Func<int,IFpsCapture> factory=null) {
        if(target<=0)throw new ArgumentOutOfRangeException("target");
        pid=target;create=factory??Open;
        run=Task.Run(async delegate {
            if(predecessor!=null)await predecessor.ConfigureAwait(false);
            await Capture(stop.Token).ConfigureAwait(false);
        });
    }
    async Task Capture(CancellationToken token) {
        int delay=500;
        while(!token.IsCancellationRequested) {
            long begin=Stopwatch.GetTimestamp();
            try {
                var meter=create(pid);
                token.ThrowIfCancellationRequested();
                current=meter;
                meter.Run(token);
                if(!token.IsCancellationRequested)failure=-1;
            } catch(Exception ex) {
                if(token.IsCancellationRequested)return;
                var win=ex.GetBaseException() as Win32Exception;
                if(ex is UnauthorizedAccessException || (win!=null && win.NativeErrorCode==5)) {
                    failure=5;return;
                }
                failure=-1;
            } finally {current=null;}
            if(token.IsCancellationRequested)return;
            if(Stopwatch.GetTimestamp()-begin>10*Stopwatch.Frequency)delay=500;
            try {await Task.Delay(delay,token).ConfigureAwait(false);}
            catch(OperationCanceledException){return;}
            delay=Math.Min(8000,delay*2);
        }
    }
    internal double Reading(long now) {
        var meter=current;
        if(meter==null || Volatile.Read(ref disposed)!=0)return 0;
        double value=meter.Rate(now);
        if(value>0 && !Double.IsInfinity(value)) {failure=0;return value;}
        return 0;
    }
    public void Dispose() {
        if(Interlocked.Exchange(ref disposed,1)!=0)return;
        // Stopping an ETW trace can flush buffered events. Do that away from the WPF thread.
        Task.Run(delegate {
            try {stop.Cancel();} catch(AggregateException) {}
            run.ContinueWith(delegate(Task t){stop.Dispose();},TaskScheduler.Default);
        });
    }
}
