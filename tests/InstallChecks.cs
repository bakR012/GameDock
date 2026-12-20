using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;

internal static class InstallChecks {
    static void Require(bool ok,string description) { if(!ok)throw new Exception(description); }
    static string VersionOf(string file) {return FileVersionInfo.GetVersionInfo(file).FileVersion;}
    static string Unpack(string setup,string folder,string version) {
        string name=Path.Combine(folder,"app-"+version+".exe");
        Require(VersionOf(setup)==version,"wrong installer version");
        var assembly=Assembly.Load(File.ReadAllBytes(setup));
        using(var stream=assembly.GetManifestResourceStream("GameDock.exe"))
        using(var dest=File.Create(name))stream.CopyTo(dest);
        Require(VersionOf(name)==version,"wrong payload version");
        return name;
    }
    static void Install(string dest,string app,string setup,bool commit) {
        using(var tx=new Distribution.Changes()){
            tx.Replace(Path.Combine(dest,"GameDock.exe"),app);
            tx.Replace(Path.Combine(dest,"GameDock-Uninstall.exe"),setup);
            using(var panel=Assembly.Load(File.ReadAllBytes(setup)).GetManifestResourceStream("GameDock.Desktop.exe")){
                if(panel!=null){
                    string temp=Path.Combine(dest,"panel-payload.tmp");
                    using(var file=File.Create(temp))panel.CopyTo(file);
                    tx.Replace(Path.Combine(dest,"GameDock.Desktop.exe"),temp);File.Delete(temp);
                }
            }
            if(commit)tx.Commit();
        }
    }
    static string Hash(string file) {
        using(var hash=SHA256.Create())using(var f=File.OpenRead(file))return Convert.ToBase64String(hash.ComputeHash(f));
    }
    public static void Main(string[] args) {
        string d=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"GameDock-Payload-"+Guid.NewGuid().ToString("N"))).FullName;
        try{
            var app=Unpack(args[0],d,"1.14.0.0");
            Require(Hash(app)==Hash(args[1]),"unexpected embedded app bytes");
            var bundle=Assembly.Load(File.ReadAllBytes(args[0]));
            var panel=Path.Combine(d,"panel-check.exe");
            using(var input=bundle.GetManifestResourceStream("GameDock.Desktop.exe"))
            using(var outFile=File.Create(panel))input.CopyTo(outFile);
            Require(VersionOf(panel)=="1.14.0.0" && FileVersionInfo.GetVersionInfo(panel).OriginalFilename=="GameDock.Desktop.exe","panel metadata");
            var resources=Assembly.Load(File.ReadAllBytes(panel)).GetManifestResourceNames();
            Require(!resources.Contains("GameDock.Aquarium.png") && !resources.Contains("GameDock.Forge.json")
                && resources.Contains("GameDock.FrameService.exe") && resources.Count(s=>s.StartsWith("sample-"))==15,"unexpected public assets");
            var current=Path.Combine(d,"GameDock.exe");
            Install(d,app,args[0],true);
            Require(Hash(current)==Hash(app),"clean payload mismatch");
            Console.WriteLine("PASS installer embeds the exact 1.14.0 executable, 15 public previews, no private packs, clean file transaction");
            if(args.Length>2) {
                var old=Unpack(args[2],d,"1.13.1.0");
                var migration=Directory.CreateDirectory(Path.Combine(d,"upgrade")).FullName;
                Install(migration,old,args[2],true);
                var folder=Path.Combine(migration,"folder.txt");
                File.WriteAllText(folder,@"C:\Games");
                var pin=Path.Combine(Directory.CreateDirectory(Path.Combine(migration,"Pinned")).FullName,"sample.lnk");
                File.WriteAllText(pin,"sample");
                Install(migration,app,args[0],false);
                Require(!File.Exists(Path.Combine(migration,"GameDock.Desktop.exe")) && Hash(Path.Combine(migration,"GameDock.exe"))==Hash(old) &&
                    Hash(Path.Combine(migration,"GameDock-Uninstall.exe"))==Hash(args[2]),"rollback mismatch");
                Install(migration,app,args[0],true);
                Require(Hash(Path.Combine(migration,"GameDock.Desktop.exe"))==Hash(panel) && Hash(Path.Combine(migration,"GameDock.exe"))==Hash(app) && File.ReadAllText(folder)==@"C:\Games"
                    && File.ReadAllText(pin)=="sample","upgrade mismatch");
                Console.WriteLine("PASS actual 1.13.1 payload rollback and upgrade to 1.14.0 with sample folder and pin preserved");
            }
        }finally{Directory.Delete(d,true);}
    }
}
