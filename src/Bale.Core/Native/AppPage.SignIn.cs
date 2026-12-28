using System.Text.Json;

namespace Bale.Core.Native;

/// <summary>What only the host can make for sign-in (native/bale-app's host.rs).</summary>
public sealed partial class AppPage
{
    /// <param name="svg">Null: there can be no QR code of that text.</param>
    public void TellQrCode(long ticket, string? svg) => Tell("qr_code", json => WriteQrCode(json, ticket, svg));

    internal static void WriteQrCode(Utf8JsonWriter json, long ticket, string? svg)
    {
        json.WriteNumber("ticket", ticket);
        json.WriteString("svg", svg);
    }
}
