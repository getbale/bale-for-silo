using System.Text.Json;
using System.Text.Json.Serialization;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// One play as the server knows it, for the tests. What it asked for, its plan and the plans that failed are in Rust
/// (native/bale-core/src/player_session/attempt.rs), which makes every request for another plan of them. The answer to such a
/// request changes nothing until it is taken (<see cref="Take"/>).
/// </summary>
public sealed class PlaybackAttempt
{
    private readonly PlaybackClient _client;
    private readonly BaleCoreApi.Player _player;

    internal PlaybackAttempt(PlaybackClient client, BaleCoreApi.Player player, ulong number, PlaybackPlan plan) =>
        (_client, _player, Number, Plan) = (client, player, number, plan);

    /// <summary>The play's, by which Rust knows it.</summary>
    internal ulong Number { get; }

    /// <summary>The plan that plays.</summary>
    public PlaybackPlan Plan { get; private set; }

    /// <summary>
    /// The same route from <paramref name="position"/>. It costs none of the recoveries and holds nothing against the plan that
    /// plays.
    /// </summary>
    public Task<PlaybackNewPlan> AskForSeekAsync(double position, CancellationToken cancellationToken) => _player.AskAsync(json =>
    {
        Write(json, "new_plan");
        json.WriteString("kind", "seek");
        json.WriteNumber("position", position);
        _client.WriteLimits(json);
    }, BaleCoreApiJson.Default.PlaybackNewPlan, cancellationToken);

    /// <summary>The play goes on with this plan.</summary>
    public void Take(PlaybackNewPlan answer)
    {
        _player.Tell(json =>
        {
            Write(json, "take_plan");
            json.WriteNumber("answer", answer.Number);
        }, BaleCoreApiJson.Default.JsonElement);
        Plan = answer.Decision.PlaybackPlan!;
    }

    private void Write(Utf8JsonWriter json, string ask)
    {
        json.WriteString("ask", ask);
        json.WriteNumber("attempt", Number);
    }
}

/// <summary>The server's answer to a request for another plan, as far as the tests read it.</summary>
/// <param name="AttemptCount">How many plans were opened, as the server heard it.</param>
/// <param name="KeepsRoute">A seek's plan is the same route, so the seek may use it.</param>
[JsonUnmappedMemberHandling(JsonUnmappedMemberHandling.Skip)]
public sealed record PlaybackNewPlan(ulong Number, PlaybackDecision Decision, int AttemptCount, bool KeepsRoute);
