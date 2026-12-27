using System.Text.Json;
using System.Text.Json.Serialization;

namespace Bale.Core.Tests;

// The same call of the C# original and of Rust.
public sealed partial class GridFeedTests
{
    internal static readonly JsonSerializerOptions ByAddress = new() { Converters = { new AddressConverter() } };

    /// <summary>Writes what an address is requested as, not the text it was made from.</summary>
    private sealed class AddressConverter : JsonConverter<Uri>
    {
        public override Uri Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) => throw new NotSupportedException();
        public override void Write(Utf8JsonWriter writer, Uri value, JsonSerializerOptions options) => writer.WriteStringValue(value.AbsoluteUri);
    }

    /// <summary>Asks both; they give the same, whatever the order of the requests, or fail the same way.</summary>
    internal static async Task<T?> SameCallAsync<T>(LoopbackApiServer server, SiloClient old, SiloClient client, Func<SiloClient, Task<T>> today,
        Func<SiloClient, Task<T>> now)
    {
        T? expected = default, actual = default;
        var start = server.Requests.Length;
        var expectedError = await Record.ExceptionAsync(async () => expected = await today(old));
        var middle = server.Requests.Length;
        var error = await Record.ExceptionAsync(async () => actual = await now(client));
        var asked = server.Requests;
        Assert.Equal(Asked(asked[start..middle]).Order(StringComparer.Ordinal), Asked(asked[middle..]).Order(StringComparer.Ordinal));
        AssertSameError(expectedError, error);
        Assert.Equal(JsonSerializer.Serialize(expected, ByAddress), JsonSerializer.Serialize(actual, ByAddress));
        return actual;
    }

    internal static async Task<T?> SameCallAsync<T>(Answer answer, Func<SiloClient, Task<T>> today, Func<SiloClient, Task<T>> now)
    {
        using var server = new LoopbackApiServer(request => answer(request));
        using var old = SignedIn(server);
        using var client = SignedIn(server);
        return await SameCallAsync(server, old, client, today, now);
    }
}
