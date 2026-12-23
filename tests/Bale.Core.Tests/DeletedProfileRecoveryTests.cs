using System.Net;
using Bale.Core.Api.Models;
using Bale.Core.Connection;
using Bale.Core.Profiles;
using Profile = Bale.Core.Profiles.Profile;

namespace Bale.Core.Tests;

/// <summary>Apple b5c73e3a: Home's not_found while a profile is active re-reads the list; only a missing profile recovers.</summary>
public class DeletedProfileRecoveryTests
{
    private const string NotFound = """{"type":"https://siloserver.org/docs/api/v2/problems/not_found","title":"Not found","status":404}""";
    private const string WithViewer = """{"items":[{"id":"primary"},{"id":"viewer"}]}""";
    private const string WithoutViewer = """{"items":[{"id":"primary"}]}""";

    private static SiloClient Create(LoopbackApiServer server) => Create(server.Uri);

    private static SiloClient Create(Uri server, StubHandler? stub = null)
    {
        var client = new SiloClient(server, new ClientIdentity("d", "Test Xbox", "xbox", "Bale"), stub);
        client.RestoreSession("refresh", "access", DateTimeOffset.UtcNow.AddHours(1), "viewer", "viewer-proof");
        return client;
    }

    private static Problem Problem(int status, string type) => new()
    {
        ResponseStatusCode = status, Status = status, Type = "https://siloserver.org/docs/api/v2/problems/" + type,
    };

    [Fact]
    public async Task HomesNotFoundProblemIsRecognised()
    {
        var stub = new StubHandler().Enqueue(HttpStatusCode.NotFound, NotFound);
        using var client = Create(new Uri("https://media.example.com/"), stub);
        var error = await Assert.ThrowsAnyAsync<Exception>(() => client.Api.Api.V2.Home.Sections.GetAsync());
        Assert.True(DeletedProfileRecovery.IsNotFound(error));
        // Home itself still names the acting profile; only the list read drops it.
        Assert.Equal("viewer", stub.Requests[0].Headers.GetValues("X-Profile-Id").Single());
    }

    [Fact]
    public void OnlyA404NotFoundCounts()
    {
        Assert.True(DeletedProfileRecovery.IsNotFound(Problem(404, "not_found")));
        Assert.False(DeletedProfileRecovery.IsNotFound(Problem(404, "library_not_found")));
        Assert.False(DeletedProfileRecovery.IsNotFound(Problem(403, "not_found")));
        Assert.False(DeletedProfileRecovery.IsNotFound(new HttpRequestException("offline")));
    }

    [Fact]
    public void TheActiveProfileIsMissingOnlyFromAListWithoutIt()
    {
        Profile[] list = [new() { Id = "primary" }, new() { Id = "viewer" }];
        Assert.False(DeletedProfileRecovery.ActiveProfileMissing(list, "viewer"));
        Assert.True(DeletedProfileRecovery.ActiveProfileMissing(list, "gone"));
        Assert.True(DeletedProfileRecovery.ActiveProfileMissing([], "viewer"));
        Assert.False(DeletedProfileRecovery.ActiveProfileMissing(list, null));
    }

    [Fact]
    public async Task ADeletedProfileIsFoundByReadingTheListWithoutIt()
    {
        using var server = LoopbackApiServer.InOrder(WithoutViewer);
        using var client = Create(server);
        Assert.True(await client.ActiveProfileWasDeletedAsync(Problem(404, "not_found"), "viewer"));
        var list = Assert.Single(server.Requests);
        Assert.Equal("/api/v2/profiles", list.Path);
        Assert.False(list.Headers.ContainsKey("X-Profile-Id"));
        Assert.Equal("viewer-proof", list.Headers["X-Profile-Token"]);
    }

    [Fact]
    public async Task AValidProfileStaysAfterAnotherNotFound()
    {
        using var server = LoopbackApiServer.InOrder(WithViewer);
        using var client = Create(server);
        Assert.False(await client.ActiveProfileWasDeletedAsync(Problem(404, "not_found"), "viewer"));
        Assert.Single(server.Requests);
    }

    [Fact]
    public async Task OtherFailuresNeverReadTheList()
    {
        using var server = LoopbackApiServer.InOrder(WithoutViewer);
        using var client = Create(server);
        Assert.False(await client.ActiveProfileWasDeletedAsync(Problem(404, "item_not_found"), "viewer"));
        Assert.False(await client.ActiveProfileWasDeletedAsync(Problem(500, "internal"), "viewer"));
        Assert.False(await client.ActiveProfileWasDeletedAsync(new HttpRequestException("offline"), "viewer"));
        Assert.False(await client.ActiveProfileWasDeletedAsync(Problem(404, "not_found"), null));
        Assert.Empty(server.Requests);
    }

    [Fact]
    public async Task AFailedReReadOrANewerChoiceLeavesTheProfile()
    {
        using var failing = LoopbackApiServer.InOrder(new LoopbackApiAnswer(500, """{"status":500,"title":"Error"}"""));
        using (var client = Create(failing))
        {
            Assert.False(await client.ActiveProfileWasDeletedAsync(Problem(404, "not_found"), "viewer"));
        }
        Assert.Single(failing.Requests);

        // The request was made as an earlier profile; the viewer chose another one meanwhile.
        using var server = LoopbackApiServer.InOrder(WithoutViewer);
        using var switched = Create(server);
        Assert.False(await switched.ActiveProfileWasDeletedAsync(Problem(404, "not_found"), "earlier"));
    }
}
