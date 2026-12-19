using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;

internal static class ReceiptChecks {
    static void Require(bool ok) {if(!ok)throw new InvalidDataException("Receipt assertion failed");}
    public static void Main(string[] args) {
        var item=new AppearanceProduct("pixel-forge",99,"product1","");
        string dir=args[0], modulus=File.ReadAllText(Path.Combine(dir,"modulus.txt"));
        string device=new string('b',32),challenge=new string('c',32);
        var json=File.ReadAllText(Path.Combine(dir,StoreConfig.Mode+".json"));
        var pack=SignedPack.Json.Deserialize<SignedPack>(json);
        SignedPack.Ticket t;
        long now=SignedPack.Now;
        Require(pack.Validate(item,"store",modulus,device,challenge,now,out t)!=null);
        long expiry=t.expires;
        Require(pack.Validate(item,"store",modulus,device,null,expiry-1,out t)!=null);
        Require(pack.Validate(item,"store",modulus,device,null,expiry,out t)==null);
        Require(pack.Validate(item,"store",modulus,device,null,now-600,out t)==null);
        Require(pack.Validate(item,"store",modulus,device,"old",now,out t)==null);
        Require(pack.Validate(item,"other",modulus,device,challenge,now,out t)==null);
        Require(pack.Validate(item,"store",modulus,"other",challenge,now,out t)==null);
        Require(pack.Validate(new AppearanceProduct("aquadrift",199,"product0",""),"store",modulus,device,challenge,now,out t)==null);
        pack.asset=Convert.ToBase64String(new byte[]{1,2,3});
        Require(pack.Validate(item,"store",modulus,device,challenge,now,out t)==null);
        pack=SignedPack.Json.Deserialize<SignedPack>(json);pack.signature=(pack.signature[0]=='A'?"B":"A")+pack.signature.Substring(1);
        Require(pack.Validate(item,"store",modulus,device,challenge,now,out t)==null);
        string other=StoreConfig.Mode=="live"?"sandbox":"live";
        pack=SignedPack.Json.Deserialize<SignedPack>(File.ReadAllText(Path.Combine(dir,other+".json")));
        Require(pack.Validate(item,"store",modulus,device,challenge,now,out t)==null);
        var data=Encoding.UTF8.GetBytes(json);
        var sealedBytes=ProtectedData.Protect(data,null,DataProtectionScope.CurrentUser);
        Require(Encoding.UTF8.GetString(ProtectedData.Unprotect(sealedBytes,null,DataProtectionScope.CurrentUser))==json);
        Console.WriteLine("PASS "+StoreConfig.Mode+" signatures, SKU, seller, device, nonce, expiry, clock, offline cache, tampering, DPAPI and environment separation");
    }
}
