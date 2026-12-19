// Public deployment identifiers only. Keep the signing key and paid packs on the server.
internal static class StoreConfig {
#if STORE_SANDBOX
    internal const string Mode="sandbox", Seller="", Endpoint="", Modulus="";
    internal const string AquaId="", AquaUrl="", ForgeId="", ForgeUrl="";
#else
    internal const string Mode="live", Seller="", Endpoint="", Modulus="";
    internal const string AquaId="", AquaUrl="", ForgeId="", ForgeUrl="";
#endif
}
