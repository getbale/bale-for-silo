using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>
/// The headers a request to a Silo server says its sender with, as plain lists for the requests Rust sends. Header names
/// match Silo's official clients. Rust writes them (native/bale-core/src/client_identity.rs) and adds the login
/// (sign_in/headers.rs).
/// </summary>
internal static class SiloRequestHeaders
{
    /// <summary>All of them, in the order the official clients send them. The first is the User-Agent.</summary>
    public static IReadOnlyList<KeyValuePair<string, string>> All(ClientIdentity identity) =>
        BaleCoreNative.Call("client_identity.headers", identity, BaleCoreJson.Default.ClientIdentity, BaleCoreJson.Default.StringArrayArray)
            .Select(header => new KeyValuePair<string, string>(header[0], header[1])).ToArray();
}
