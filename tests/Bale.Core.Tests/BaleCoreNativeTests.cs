using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Core.Tests;

// The C# side of the Rust bridge (native/bale-core, docs/rust-port.md).
public class BaleCoreNativeTests
{
    [Fact]
    public void CallsRoundTripThroughRust()
    {
        Assert.Equal(" H.265 ", BaleCoreNative.Call("dotnet.upper", " h.265 ", BaleCoreJson.Default.String, BaleCoreJson.Default.String));
        Assert.Equal(JsonValueKind.Null, BaleCoreNative.Call("dotnet.parse_float", "no number", BaleCoreJson.Default.String,
            BaleCoreJson.Default.JsonElement).ValueKind);
    }

    [Fact]
    public void AnUnknownFunctionThrowsWithoutEchoingItsArgument()
    {
        var error = Assert.Throws<BaleCoreException>(() => BaleCoreNative.Call("no.such_function", "secret-value",
            BaleCoreJson.Default.String, BaleCoreJson.Default.String));
        Assert.Contains("no.such_function", error.Message);
        Assert.DoesNotContain("secret-value", error.Message);
    }
}
