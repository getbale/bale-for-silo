using Bale.Core.Native;

namespace Bale.Core.Auth;

/// <summary>
/// How device sign-in codes are shown. The server issues eight digits ("4821-7730");
/// older servers issue eight letters and digits. Both are shown grouped 4+4.
/// Mirrors <c>DeviceCodeFormat</c> in Silo's Android client; the rules are in
/// native/bale-core/src/device_code.rs.
/// </summary>
public static class DeviceCodeFormat
{
    public const int Length = 8;

    /// <summary>"4821-7730" → "4821 7730". Anything that isn't eight characters is shown as sent, dashes as spaces.</summary>
    public static string Display(string userCode) => BaleCoreDeviceCode.Display(userCode);

    /// <summary>Strips everything but letters and digits and uppercases, the form the server compares.</summary>
    public static string Normalize(string input) => BaleCoreDeviceCode.Normalize(input);

    /// <summary>
    /// The typed-URL form of the verification address: "silo.example.com/activate", without
    /// the https scheme (http keeps it, since the browser needs it).
    /// </summary>
    public static string ActivateText(string? verificationUri, string verificationUriComplete) =>
        BaleCoreDeviceCode.ActivateText(verificationUri, verificationUriComplete);
}
