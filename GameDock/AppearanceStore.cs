using System;
using System.IO;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using Microsoft.Win32;

internal sealed class AppearanceProduct {
    internal static readonly AppearanceProduct[] Catalog={
        new AppearanceProduct("aquadrift",199,StoreConfig.AquaId,StoreConfig.AquaUrl),
        new AppearanceProduct("pixel-forge",99,StoreConfig.ForgeId,StoreConfig.ForgeUrl)
    };
    internal readonly string Id,Product,Checkout;
    internal readonly int Cents;
    internal string Price {get{return "$"+(Cents/100m).ToString("F2",System.Globalization.CultureInfo.InvariantCulture);}}
    internal AppearanceProduct(string id,int cents,string product,string checkout) {
        Id=id;Cents=cents;Product=product;Checkout=checkout;
    }
    internal static bool SafeUrl(string url,bool store) {
        Uri u;
        if(!Uri.TryCreate(url,UriKind.Absolute,out u) || u.Scheme!="https" || !u.IsDefaultPort ||
            u.HostNameType!=UriHostNameType.Dns || u.IsLoopback || u.UserInfo!="" || u.Query!="" ||
            u.Fragment!="" || u.AbsoluteUri!=url)return false;
        if(!store)return u.AbsolutePath=="/v1/activate";
        return Regex.IsMatch(u.Host,@"^([a-z0-9-]+\.)?gumroad\.com$") && Regex.IsMatch(u.AbsolutePath,@"^/l/[a-zA-Z0-9_-]+$");
    }
    internal bool Available {get {
        return !String.IsNullOrWhiteSpace(Product) && !String.IsNullOrWhiteSpace(StoreConfig.Seller) &&
            StoreConfig.Modulus.Length==512 && !String.Equals(StoreConfig.AquaId,StoreConfig.ForgeId) &&
            SafeUrl(Checkout,true) && SafeUrl(StoreConfig.Endpoint,false);
    }}
}

internal sealed class SignedPack {
    public string ticket {get;set;}
    public string signature {get;set;}
    public string asset {get;set;}
    internal sealed class Ticket {
        public int v {get;set;}
        public long issued {get;set;}
        public long expires {get;set;}
        public string mode {get;set;}
        public string product {get;set;}
        public string seller {get;set;}
        public string sku {get;set;}
        public string device {get;set;}
        public string challenge {get;set;}
        public string hash {get;set;}
    }
    internal static long Now {get{return (DateTime.UtcNow.Ticks-621355968000000000L)/TimeSpan.TicksPerSecond;}}
    internal static JavaScriptSerializer Json {get{return new JavaScriptSerializer{MaxJsonLength=800000,RecursionLimit=6};}}
    internal byte[] Validate(AppearanceProduct item,string seller,string modulus,string device,string challenge,long now,out Ticket data) {
        data=null;
        try {
            if(ticket.Length>4096 || signature.Length!=512 || asset.Length>700000)return null;
            byte[] bytes=Convert.FromBase64String(ticket);
            using(var rsa=new RSACryptoServiceProvider(new CspParameters(24){Flags=CspProviderFlags.CreateEphemeralKey})){
                rsa.PersistKeyInCsp=false;
                rsa.ImportParameters(new RSAParameters{Modulus=Convert.FromBase64String(modulus),Exponent=new byte[]{1,0,1}});
                if(rsa.KeySize!=3072 || !rsa.VerifyData(bytes,CryptoConfig.MapNameToOID("SHA256"),Convert.FromBase64String(signature)))return null;
            }
            var t=Json.Deserialize<Ticket>(Encoding.UTF8.GetString(bytes));
            if(t.v!=1 || t.mode!=StoreConfig.Mode || t.product!=item.Product || t.seller!=seller || t.sku!=item.Id ||
               t.device!=device || String.IsNullOrEmpty(t.challenge) || (challenge!=null && t.challenge!=challenge) ||
               t.issued<1 || t.issued>now+60 || t.expires<=now || t.expires<=t.issued || t.expires-t.issued>604800)return null;
            byte[] blob=Convert.FromBase64String(asset);
            if(blob.Length>524288 || blob.Length==0)return null;
            using(var sha=SHA256.Create())if(Convert.ToBase64String(sha.ComputeHash(blob))!=t.hash)return null;
            if(item.Id=="aquadrift") {
                if(blob.Length<32 || BitConverter.ToString(blob,0,24)!="89-50-4E-47-0D-0A-1A-0A-00-00-00-0D-49-48-44-52-00-00-03-00-00-00-04-30")return null;
                using(var stream=new MemoryStream(blob,false))
                    System.Windows.Media.Imaging.BitmapFrame.Create(stream,System.Windows.Media.Imaging.BitmapCreateOptions.None,
                        System.Windows.Media.Imaging.BitmapCacheOption.OnLoad);
            } else {
                var palette=Json.Deserialize<string[]>(Encoding.UTF8.GetString(blob));
                if(palette.Length!=15 || Array.Exists(palette,x=>x==null || !Regex.IsMatch(x,"^#[0-9a-fA-F]{6}$")))return null;
            }
            data=t;return blob;
        } catch(Exception){return null;}
    }
}

internal sealed class AppearancePass {
    const string RegistryPath=@"Software\GameDock\Receipts\"+StoreConfig.Mode;
    static readonly byte[][] packs=new byte[2][];
    readonly AppearanceProduct product;
    readonly int slot;
    string key,device;
    long issued,expires;
    internal bool Busy {get;private set;}
    internal enum Result { Valid, Rejected, Unavailable, Limit }
    internal static bool HasArt(int id) {
#if GAMEDOCK_LIVE || PRIVATE_ART
        return true;
#else
        return packs[id-1]!=null;
#endif
    }
    internal static Stream OpenPack(int index) {
#if GAMEDOCK_LIVE || PRIVATE_ART
        return typeof(AppearancePass).Assembly.GetManifestResourceStream(index==0?"GameDock.Aquarium.png":"GameDock.Forge.json");
#else
        return new MemoryStream(packs[index],false);
#endif
    }
    internal bool Owned {get {return key!=null && packs[slot]!=null && issued<=SignedPack.Now+60 && SignedPack.Now<expires;}}
    internal bool Due {get{return key!=null && (!Owned || SignedPack.Now-issued>=86400);}}
    byte[] Salt {get{return Encoding.UTF8.GetBytes("GameDock/"+StoreConfig.Mode+"/"+StoreConfig.Seller+"/"+product.Product+"/"+product.Id);}}
    static string Device() {
        using(var k=Registry.CurrentUser.CreateSubKey(RegistryPath)) {
            var bytes=k.GetValue("Install") as byte[];
            if(bytes!=null) {
                var saved=Encoding.ASCII.GetString(ProtectedData.Unprotect(bytes,null,DataProtectionScope.CurrentUser));
                if(Regex.IsMatch(saved,"^[a-f0-9]{32}$"))return saved;
                throw new InvalidDataException();
            }
            string id=Guid.NewGuid().ToString("N");
            k.SetValue("Install",ProtectedData.Protect(Encoding.ASCII.GetBytes(id),null,DataProtectionScope.CurrentUser),RegistryValueKind.Binary);
            return id;
        }
    }
    internal AppearancePass(AppearanceProduct product) {
        this.product=product;slot=product.Id=="aquadrift"?0:1;
        if(!product.Available)return;
        try {
            using(var k=Registry.CurrentUser.OpenSubKey(RegistryPath)) {
                var b=k==null?null:k.GetValue(product.Id) as byte[];
                if(b==null || b.Length>850000)return;
                var pair=Encoding.UTF8.GetString(ProtectedData.Unprotect(b,Salt,DataProtectionScope.CurrentUser)).Split(new[]{'\n'},2);
                if(pair.Length!=2)return;
                device=Device();key=pair[0];
                Accept(pair[1],key,null);
            }
        } catch(Exception) {key=null;}
    }
    bool Accept(string json,string candidate,string challenge) {
        var receipt=SignedPack.Json.Deserialize<SignedPack>(json);
        SignedPack.Ticket data;
        var bytes=receipt.Validate(product,StoreConfig.Seller,StoreConfig.Modulus,device,challenge,SignedPack.Now,out data);
        if(bytes==null)return false;
        if(challenge!=null){
            var encrypted=ProtectedData.Protect(Encoding.UTF8.GetBytes(candidate+"\n"+json),Salt,DataProtectionScope.CurrentUser);
            using(var k=Registry.CurrentUser.CreateSubKey(RegistryPath))k.SetValue(product.Id,encrypted,RegistryValueKind.Binary);
        }
        packs[slot]=bytes;key=candidate;issued=data.issued;expires=data.expires;return true;
    }
    internal async Task<Result> Verify(string input) {
        if(!product.Available || Busy)return Result.Unavailable;
        bool refresh=input==null;
        string candidate=refresh?key:input.Trim();
        if(candidate==null || !Regex.IsMatch(candidate,@"\A[a-zA-Z0-9_-]{8,200}\z"))return Result.Rejected;
        Busy=true;
        try {
            if(device==null)device=Device();
            string challenge=Guid.NewGuid().ToString("N"),json=null;
            var result=await Task.Run(delegate {
                var request=(HttpWebRequest)WebRequest.Create(StoreConfig.Endpoint);
                request.Method="POST";request.Accept=request.ContentType="application/json";
                request.AllowAutoRedirect=false;request.Timeout=request.ReadWriteTimeout=10000;
                var body=Encoding.UTF8.GetBytes(SignedPack.Json.Serialize(new {sku=product.Id,key=candidate,device=device,challenge=challenge}));
                request.ContentLength=body.Length;
                using(var stream=request.GetRequestStream())stream.Write(body,0,body.Length);
                try {
                    using(var response=(HttpWebResponse)request.GetResponse())
                    using(var stream=response.GetResponseStream())
                    using(var buffer=new MemoryStream()) {
                        if(response.StatusCode!=HttpStatusCode.OK || response.ContentLength>800000)return Result.Unavailable;
                        var chunk=new byte[8192];int count;
                        while((count=stream.Read(chunk,0,chunk.Length))!=0){
                            if(buffer.Length+count>800000)return Result.Unavailable;
                            buffer.Write(chunk,0,count);
                        }
                        json=Encoding.UTF8.GetString(buffer.ToArray());
                        return Result.Valid;
                    }
                } catch(WebException ex) {
                    using(var response=ex.Response as HttpWebResponse) {
                        if(response!=null && response.StatusCode==HttpStatusCode.Forbidden)return Result.Rejected;
                        if(response!=null && response.StatusCode==HttpStatusCode.Conflict)return Result.Limit;
                        return Result.Unavailable;
                    }
                }
            });
            if(result==Result.Valid && !Accept(json,candidate,challenge))return Result.Unavailable;
            if(result==Result.Rejected && refresh) {
                key=null;packs[slot]=null;
                using(var branch=Registry.CurrentUser.OpenSubKey(RegistryPath,true))
                    if(branch!=null)branch.DeleteValue(product.Id,false);
            }
            return result;
        } catch(Exception){return Result.Unavailable;}
        finally{Busy=false;}
    }
}
