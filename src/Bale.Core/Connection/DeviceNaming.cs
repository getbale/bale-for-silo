using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>
/// The name this device gives itself to a server: the name its owner gave it, as Android TV's
/// <c>TvDeviceName</c> (silo-android android-shared/.../pairing/TvDeviceName.kt) and Apple TV's
/// <c>UIDevice.current.name</c> do, so the sign-in approval page, the account's device list and the
/// TV's own screen agree. The hardware model is only the fallback.
/// </summary>
public static class DeviceNaming
{
    /// <summary>TvDeviceName.MAX_UTF8_BYTES: one cut keeps every place showing the same name and stays well
    /// inside the server's device-name limits.</summary>
    public const int MaxUtf8Bytes = 63;

    /// <summary>The trimmed <paramref name="ownName"/> cut to <see cref="MaxUtf8Bytes"/>, else the fitted
    /// <paramref name="fallback"/> (the hardware model), else "Xbox".</summary>
    public static string Choose(string? ownName, string? fallback) => FirstFitted(ownName, fallback) ?? "Xbox";

    /// <summary><paramref name="name"/> trimmed and cut to <see cref="MaxUtf8Bytes"/> without splitting a character.</summary>
    public static string Fitted(string? name) => FirstFitted(name) ?? "";

    // native/bale-core/src/device_naming.rs answers with a range, so the name keeps its own text (JSON replaces lone surrogates).
    private static string? FirstFitted(params string?[] names) =>
        BaleCoreNative.Call("device_naming.first_fitted", writer => writer.Strings("names", names!), BaleCoreJson.Default.FittedNameDto)
            is { } fitted ? names[fitted.Index]!.Substring(fitted.Start, fitted.Length) : null;
}
