using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// What a play asks the server for. The request is made of it in Rust (native/bale-core/src/player_session/start_body.rs).
/// </summary>
/// <param name="ProfileId">Whose play it is. It doesn't start once another profile watches.</param>
/// <param name="Picks">The tracks: Auto leaves them to the server.</param>
/// <param name="Position">In seconds of the film.</param>
public sealed record PlaybackStart(string FileId, string ProfileId, PlaybackSelection Picks, double? Position,
    DeviceCapabilities Device, ClientIdentity Identity)
{
    /// <summary>The console maps this file's range itself.</summary>
    public bool ManagesDynamicRange { get; init; }

    /// <summary>Debugging: the one way the server may bring it (delivery_choice.rs); <c>auto</c> is any.</summary>
    public string Delivery { get; init; } = "auto";

    /// <summary>A start of the file that these picks name on this console. Pass the episode, not its series or season.</summary>
    public static PlaybackStart Of(ItemDetail detail, PlaybackSelection picks, string profileId, double? position,
        DeviceCapabilities device, ClientIdentity identity)
    {
        var file = detail.Files.Start(picks, device);
        return file.Refused switch
        {
            "picked_file_gone" => throw new ArgumentException("The selected version is no longer available.", nameof(picks)),
            "nothing_playable" => throw new InvalidOperationException("This item has no playable version."),
            _ => new(picks.FileId ?? file.FileId!, profileId, picks, position, device, identity) { ManagesDynamicRange = file.ManagesDynamicRange },
        };
    }

    /// <summary>start_body.rs's <c>StartArguments</c>.</summary>
    internal void Write(Utf8JsonWriter json)
    {
        json.WriteStartObject("arguments");
        json.WriteString("file_id", FileId);
        json.WriteBoolean("manages_dynamic_range", ManagesDynamicRange);
        json.WriteString("profile_id", ProfileId);
        json.WriteString("attempt_id", Guid.NewGuid().ToString());
        if (Position is { } position) json.WriteNumber("start_position", position);
        json.Number("audio_index", Picks.AudioIndex);
        json.Number("subtitle_index", Picks.SubtitleIndex);
        json.Record("device", Device, BaleCoreJson.Default.DeviceCapabilities);
        json.WriteStartObject("client");
        json.WriteString("platform", Identity.Platform);
        json.Text("client_version", Identity.ClientVersion);
        json.Text("client_build", Identity.ClientBuild);
        json.Text("client_channel", Identity.ClientChannel);
        json.Text("device_model", Identity.DeviceModel);
        json.WriteEndObject();
        json.WriteEndObject();
        json.WriteString("delivery", Delivery);
    }
}
