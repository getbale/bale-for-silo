using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Tests.Reference;

namespace Bale.Core.Tests;

// A cast credit's person.
public sealed partial class GridFeedTests
{
    private static readonly DateOnly Today = new(2026, 12, 22);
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

    [Theory]
    [InlineData("""{"items":[{"id":"first","name":"Similar"},{"id":"exact","name":"NÄME o'x"}]}""", "exact")]
    [InlineData("""{"items":[{"id":"first","name":"Similar"},{"id":"second"}]}""", "first")]
    [InlineData("""{"items":[{"id":"first"},{"name":"näme O'X"}]}""", null)]
    [InlineData("""{"items":[]}""", null)]
    [InlineData("{}", null)]
    [InlineData("""{"items":[{"id":"a","name":"näme o'x"}],"page":{"has_more":true}}""", null)]
    [InlineData("""{"items":[{"id":"a","name":"näme o'x"}],"page":{"next_cursor":"n"}}""", null)]
    public async Task ACreditFindsItsPersonByName(string json, string? id)
    {
        var member = new CastMember("Näme O'x", null, null);
        Assert.Equal(id, await SameCallAsync(_ => (200, json), client => PeopleReference.Of(client).ResolveAsync(member),
            client => client.Grids.ResolvePersonAsync(member)));
        Assert.Null(await SameCallAsync(_ => (500, """{"title":"Down"}"""), client => PeopleReference.Of(client).ResolveAsync(member),
            client => client.Grids.ResolvePersonAsync(member)));
    }

    [Fact]
    public async Task AStoppedLookupSendsNothing()
    {
        using var server = new LoopbackApiServer(_ => (200, "{}"));
        using var client = SignedIn(server);
        using var cancelled = new CancellationTokenSource();
        cancelled.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => client.Grids.ResolvePersonAsync(new CastMember("x", null, null), cancelled.Token));
        Assert.Empty(server.Requests);
    }
}
