using System.Text.Json;
using Bale.Core.Auth;
using Bale.Core.Connection;

namespace Bale.Core.Native;

/// <summary>What sign-in needs to know of this Xbox.</summary>
/// <param name="Device">As a server gets to know it.</param>
/// <param name="ServerName">What the open server is called, as far as this Xbox remembers it.</param>
public sealed record SignInAttach(ClientIdentity Device, string? ServerName);

/// <summary>What sign-in gets and is told (native/bale-app's host.rs).</summary>
public sealed partial class AppPage
{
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
}
