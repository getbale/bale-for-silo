using System.Collections.Concurrent;
using System.Net;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Connection;

namespace Bale.Core.Tests;

/// <summary>
/// A signed-in client of a server on this machine that gives its answers in turn: a <see cref="StubHandler"/> for reads that
/// run in Rust and ask for one thing at a time.
/// </summary>
internal sealed class TestSilo : IDisposable
{
    private readonly ConcurrentQueue<(int Status, string Json)> _answers = new();
    private readonly LoopbackApiServer _server;

    public TestSilo(params string[] answers)
    {
        foreach (var json in answers) Enqueue(json);
        _server = new LoopbackApiServer(_ => _answers.TryDequeue(out var answer) ? answer : (500, """{"title":"No answer is left"}"""));
        Client = new SiloClient(_server.Uri, new ClientIdentity("device", "Test Xbox", "xbox", "Bale"));
        Client.SignIn(new TokenPair { AccessToken = "access", RefreshToken = "refresh", ExpiresIn = 3600 }, "me", "proof");
    }

    public SiloClient Client { get; }

    /// <summary>Every request so far, in order.</summary>
    public LoopbackApiRequest[] Requests => _server.Requests;

    public TestSilo Enqueue(string json, HttpStatusCode status = HttpStatusCode.OK)
    {
        _answers.Enqueue(((int)status, json));
        return this;
    }

    public void Dispose()
    {
        Client.Dispose();
        _server.Dispose();
    }
}

internal static class GridTestExtensions
{
    /// <summary>What the cards name on the server, in order; none before the first page.</summary>
    public static string[] Ids(this GridCards? cards) =>
        Enumerable.Range(0, cards?.Count ?? 0).Select(index => cards!.ContentId(index)!).ToArray();

    /// <summary>Reads a source's first page, or the one after <paramref name="before"/>, as a list asks for it.</summary>
    public static Task<GridPageResult> LoadAsync(this ICatalogGridSource source, TestSilo silo, ArtworkWidths? widths = null,
        GridPageResult? before = null, CancellationToken cancellationToken = default) => source.LoadPageAsync(silo.Client.Grids,
            widths ?? ArtworkWidths.Tv1080, new GridRequest(1, before?.Next, null, Append: before is not null), cancellationToken);
}
