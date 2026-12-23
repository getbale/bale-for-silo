using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Native;

namespace Bale.Core.Connection;

/// <summary>What an address says of the API it has, or why it says nothing (server_probe/setup.rs's <c>Contract</c>).</summary>
[JsonConverter(typeof(JsonStringEnumConverter<ServerContractOutcome>))]
public enum ServerContractOutcome { V2, UpdateRequired, Connection, Timeout, Authentication, RateLimited, ServerError, MalformedResponse, UnexpectedStatus, JellyfinCompatEndpoint }
public sealed record ServerSetupResult(Uri? Server, bool NeedsSetup = false, bool SignupEnabled = false, string? VerifiedServerId = null, string? Error = null);

/// <summary>
/// ApiV2Probe.kt / TvServerSetupViewModel.kt: public contract/setup reads before saving or signing in. What an address's
/// answers mean is native/bale-core/src/server_probe.rs's part.
/// </summary>
public sealed class ServerSetupProbe(Action<string>? log = null) : IDisposable
{
    public const string NetworkError = "Could not reach a Silo server at that address.";
    // ServerContract.kt UPDATE_REQUIRED_MESSAGE, shared by every official v2 gate.
    public const string UpdateRequired = "This server runs an older Silo release that this app no longer supports. Update the server, then try again.";
    public const string JellyfinCompatEndpoint = "This address is for Jellyfin-compatible apps. Use your main Silo server address instead.";
    private readonly CancellationTokenSource _lifetime = new();

    public async Task<ServerSetupResult> ProbeAsync(IReadOnlyList<Uri> candidates, CancellationToken cancellationToken = default)
    {
        for (var i = 0; i < candidates.Count; i++)
        {
            var candidate = candidates[i];
            var answer = await CheckAsync(candidate, last: i == candidates.Count - 1, cancellationToken).ConfigureAwait(false);
            log?.Invoke($"Server probe candidate={i + 1}/{candidates.Count} tls={candidate.Scheme == "https"} contract={answer.Contract}");
            if (answer.Outcome is "ready" or "needs_setup") log?.Invoke($"Server probe setup=ready needsSetup={answer.Outcome == "needs_setup"}");
            switch (answer.Outcome)
            {
                case "ready": return new(candidate, SignupEnabled: answer.Signup == true, VerifiedServerId: answer.ServerId);
                case "needs_setup": return new(candidate, NeedsSetup: true);
                case "update_required": return new(null, Error: UpdateRequired);
                case "jellyfin": return new(null, Error: JellyfinCompatEndpoint);
                case "unreachable": return new(null, Error: answer.Detail is { Length: > 0 } detail ? "Could not reach server: " + detail : NetworkError);
            }
        }
        return new(null, Error: NetworkError);
    }

    public async Task<ServerContractOutcome> ContractAsync(Uri server, CancellationToken cancellationToken = default) =>
        (await CheckAsync(server, last: true, cancellationToken).ConfigureAwait(false)).Contract;

    /// <summary>
    /// The server's build identity from the public contract probe (`server_version`: short revision, "+dirty", or
    /// "unavailable"). The server documents it as diagnostic only, so Bale logs and reports it but never branches on it.
    /// </summary>
    public async Task<string?> VersionAsync(Uri server, CancellationToken cancellationToken = default) =>
        await AskAsync(server, "server.version", BaleCoreApiJson.Default.String, cancellationToken).ConfigureAwait(false);

    public async Task<string?> IdentityAsync(Uri server, CancellationToken cancellationToken = default) =>
        await AskAsync(server, "server.identity", BaleCoreApiJson.Default.String, cancellationToken).ConfigureAwait(false);

    public async Task<string?> NameAsync(Uri server, CancellationToken cancellationToken = default) =>
        await AskAsync(server, "server.name", BaleCoreApiJson.Default.String, cancellationToken).ConfigureAwait(false);

    /// <param name="last">No other address is left to try.</param>
    private Task<ServerSetupAnswer> CheckAsync(Uri server, bool last, CancellationToken cancellationToken) =>
        AskAsync(server, "server.setup", BaleCoreApiJson.Default.ServerSetupAnswer, cancellationToken, arguments => arguments.WriteBoolean("last", last));

    private async Task<T> AskAsync<T>(Uri server, string call, JsonTypeInfo<T> resultType, CancellationToken cancellationToken,
        Action<Utf8JsonWriter>? arguments = null)
    {
        // LanServerProbe: unsolicited addresses get no credentials/device headers.
        using var api = new BaleCoreApi(ServerAddress.ToBaseUrl(server), SiloRequestHeaders.Uncached);
        using var disposed = _lifetime.Token.Register(api.Dispose);
        return await api.CallAsync(call, resultType, cancellationToken, arguments).ConfigureAwait(false);
    }

    /// <summary>Also ends the reads under way.</summary>
    public void Dispose() => _lifetime.Cancel();
}

/// <summary>The call <c>server.setup</c> (server_probe/setup.rs).</summary>
/// <param name="Outcome">"ready", "needs_setup", "update_required", "jellyfin", "try_next" or "unreachable".</param>
/// <param name="Signup">Only with "ready", like <paramref name="ServerId"/>.</param>
/// <param name="Detail">Only with "unreachable": what the address said about itself.</param>
internal sealed record ServerSetupAnswer(ServerContractOutcome Contract, string Outcome, bool? Signup = null, string? ServerId = null, string? Detail = null);
