namespace Bale.Core.Native;

/// <summary>Slice 24 (docs/rust-port.md): <see cref="Auth.DeviceCodeFormat"/>'s rules in native/bale-core/src/device_code.rs.</summary>
internal static class BaleCoreDeviceCode
{
    public static string Display(string userCode) =>
        BaleCoreNative.Call("device_code.display", writer => writer.WriteString("input", userCode), BaleCoreJson.Default.String);

    public static string Normalize(string input) =>
        BaleCoreNative.Call("device_code.normalize", writer => writer.WriteString("input", input), BaleCoreJson.Default.String);

    public static string ActivateText(string? uri, string complete) =>
        BaleCoreNative.Call("device_code.activate_text", writer =>
        {
            writer.Text("uri", uri);
            writer.WriteString("complete", complete);
        }, BaleCoreJson.Default.String);
}
