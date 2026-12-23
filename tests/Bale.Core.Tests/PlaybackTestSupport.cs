using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Playback;

namespace Bale.Core.Tests;

internal static class PlaybackTestSupport
{
    public static ClientIdentity Identity { get; } = new("device", "Living Room", "xbox", "Bale", "0.1.0", "1", "dev", "tv", "Test Xbox");
    public sealed record Installation(string InstallationId = "installation") : IPlaybackInstallationId;

    public const string Capabilities = """
        {"installation_id":"installation","state":"available","allowed":true,"protocol_versions":[3],
         "features":["sequenced_progress_v1"],"deliveries":["original_http","hls"],"revision":"1"}
        """;
    public const string Decision = """
        {"protocol_version":3,"server_features":["playback_plan_v3","neutral_playback_v3_contract_v1"],
         "outcome":"playable","session_id":"session"}
        """;

    /// <summary>A client whose server answers as <paramref name="transport"/> does.</summary>
    public static SiloClient Create(HttpMessageHandler transport, string profile = "profile", string account = "account")
    {
        var server = new HandlerServer(transport);
        return SignedIn(new SiloClient(server.Uri, Identity, server), profile, account, refreshToken: null);
    }

    /// <summary>For tests about addresses: nothing is asked through Rust there.</summary>
    public static SiloClient CreateAt(Uri server, HttpMessageHandler transport) =>
        SignedIn(new SiloClient(server, Identity, transport), "profile", "account", refreshToken: null);

    /// <summary>With a login that can be renewed.</summary>
    public static SiloClient Create(LoopbackApiServer server, TimeProvider? time = null) =>
        SignedIn(new SiloClient(server.Uri, Identity, time: time), "profile", "account", "test-refresh");

    private static SiloClient SignedIn(SiloClient client, string profile, string account, string? refreshToken)
    {
        client.SignIn(new TokenPair
        {
            AccessToken = "test-access", RefreshToken = refreshToken, ExpiresIn = 3600,
            User = new Account { Id = account },
        }, profileId: profile, profileToken: "test-profile-proof");
        return client;
    }

    /// <summary>A decision as the server sends it.</summary>
    public static string ServerJson(PlaybackDecision decision) => JsonSerializer.Serialize(decision, AsServer);

    private static readonly JsonSerializerOptions AsServer = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower, DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    public static PlaybackStartRequestV3 Start(PlaybackSelection? selection = null, double? position = 0) =>
        PlaybackStartBuilder.Build("file", "profile", "attempt-id", position, selection ?? PlaybackSelection.Auto,
            ConsoleEvidence.Default, Identity);
}
