using System.Text.Json;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>What sign-in asks of the host. Who is signed in, and where, is Rust's (native/bale-app/src/session_calls).</summary>
internal sealed partial class HostedPage
{
    private bool OnSignInRequest(string? what, JsonElement request, bool isOnScreen)
    {
        switch (what)
        {
            // The server is the open one by now: its colours count.
            case "connect":
                if (isOnScreen) Page.TellLook(RustUi.AccentTextArgb(), ProfileAccent.Mark);
                return true;
            case "qr_code":
                if (isOnScreen) Page.TellQrCode(request.GetProperty("ticket").GetInt64(), QrCode(Text(request, "text")!));
                return true;
            default:
                return false;
        }
    }

    private static string? QrCode(string text)
    {
        try { return AboutLinks.QrSvg(text); }
        catch (Exception error)
        {
            Log.Info($"Sign-in QR failed type={error.GetType().Name}");
            return null;
        }
    }
}
