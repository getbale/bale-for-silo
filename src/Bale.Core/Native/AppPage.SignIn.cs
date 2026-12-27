using System.Text.Json;
using Bale.Core.Auth;
using Bale.Core.Connection;

namespace Bale.Core.Native;

/// <summary>What sign-in is opened for (native/bale-app's <c>sign_in_page::Opens</c>).</summary>
public enum SignInReason
{
    /// <summary>To type an address: there is no server yet, or the viewer adds one.</summary>
    Address,
    /// <summary>The same, but nothing can be added: the list of servers can't be read, and must not be replaced.</summary>
    UnreadableList,
    /// <summary>To sign in to the open server.</summary>
    Login,
    /// <summary>The same, after the server ended the login.</summary>
    Expired,
    /// <summary>The same, from a page about accounts, which Back leads to.</summary>
    Account,
}

/// <summary>What the debug server's sign-in shows first (<c>sign_in_page::Sample</c>).</summary>
public enum SignInSample { Address, Consent, Nearby, Code, Expired, Password }

/// <summary>What sign-in needs to know of this Xbox.</summary>
/// <param name="Device">As a server gets to know it.</param>
/// <param name="ServerName">What the open server is called, as far as this Xbox remembers it.</param>
public sealed record SignInAttach(ClientIdentity Device, string? ServerName);

/// <summary>What a sign-in came to, as the page hands it over. A class and not a record, because a record's text shows its members.</summary>
public sealed class SignInLogin
{
    public required Uri Server { get; init; }
    public required TokenPair Tokens { get; init; }
    /// <summary>The profile of whoever approved the code; null for a password.</summary>
    public string? ProfileId { get; init; }
    /// <summary>That its PIN was given.</summary>
    public string? ProfileToken { get; init; }

    public static SignInLogin Read(JsonElement request) => new()
    {
        Server = new Uri(request.GetProperty("address").GetString()!),
        Tokens = request.GetProperty("tokens").Deserialize(BaleCoreApiJson.Default.TokenPair)!,
        ProfileId = request.GetProperty("profile_id").GetString(),
        ProfileToken = request.GetProperty("profile_proof").GetString(),
    };
}

/// <summary>What sign-in starts with and is told (native/bale-app's host.rs).</summary>
public sealed partial class AppPage
{
    internal static byte[] SignInStart(SignInReason opens, SignInSample? sample = null) => Json(json =>
    {
        json.WriteString("page", "sign_in");
        json.WriteString("opens", SnakeCase(opens));
        if (sample is { } first) json.WriteString("sample", SnakeCase(first));
    });

    /// <summary>Makes sign-in.</summary>
    /// <param name="sample">With made-up servers, of which none is asked anything (debug server).</param>
    public static AppPage SignIn(SignInReason opens, SignInSample? sample = null) => BaleCoreApi.CreatePageOfNobody(SignInStart(opens, sample));

    private static string SnakeCase<T>(T value) where T : struct, Enum => JsonNamingPolicy.SnakeCaseLower.ConvertName(value.ToString());

    private static void WriteSignIn(Utf8JsonWriter json, SignInAttach attach)
    {
        json.WriteStartObject("sign_in");
        json.WriteStartObject("device");
        json.WriteString("name", attach.Device.DeviceName);
        json.WriteString("platform", attach.Device.Platform);
        json.WriteStartArray("headers");
        foreach (var (name, value) in SiloRequestHeaders.All(attach.Device))
        {
            json.WriteStartArray();
            json.WriteStringValue(name);
            json.WriteStringValue(value);
            json.WriteEndArray();
        }
        json.WriteEndArray();
        json.WriteEndObject();
        json.WriteString("server_name", attach.ServerName);
        json.WriteEndObject();
    }

    /// <summary>The servers on the network, as they are now.</summary>
    public void TellServersFound(IReadOnlyList<DiscoveredServer> servers) => Tell("servers_found", json => WriteServersFound(json, servers));

    internal static void WriteServersFound(Utf8JsonWriter json, IReadOnlyList<DiscoveredServer> servers)
    {
        json.WriteStartArray("servers");
        foreach (var server in servers)
        {
            json.WriteStartObject();
            json.WriteString("id", server.ServerId);
            json.WriteString("name", server.Name);
            json.WriteString("address", ServerAddress.ToBaseUrl(server.Server));
            json.WriteEndObject();
        }
        json.WriteEndArray();
    }

    /// <summary>This server is the open one now, with nobody signed in to it.</summary>
    /// <param name="name">What it is called, as far as this Xbox remembers it.</param>
    /// <param name="canGoBack">There is still a page behind this one.</param>
    public void TellServerReady(Uri server, string? name, bool canGoBack) => Tell("server_ready", json => WriteServerReady(json, server, name, canGoBack));

    internal static void WriteServerReady(Utf8JsonWriter json, Uri server, string? name, bool canGoBack)
    {
        json.WriteString("address", ServerAddress.ToBaseUrl(server));
        json.WriteString("name", name);
        json.WriteBoolean("can_go_back", canGoBack);
    }

    /// <param name="svg">Null: there can be no QR code of that text.</param>
    public void TellQrCode(long ticket, string? svg) => Tell("qr_code", json => WriteQrCode(json, ticket, svg));

    internal static void WriteQrCode(Utf8JsonWriter json, long ticket, string? svg)
    {
        json.WriteNumber("ticket", ticket);
        json.WriteString("svg", svg);
    }

    /// <summary>Whether the login that the page handed over is kept.</summary>
    public void TellSignInKept(bool isKept) => Tell("sign_in_kept", json => json.WriteBoolean("is_kept", isKept));
}
