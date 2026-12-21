using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// Bounded playback diagnostics from v2 Problem metadata, never free-text details. The recognized types, titles and
/// fields are in native/bale-core/src/problem_log.rs (docs/rust-port.md, slice 27).
/// </summary>
public static class PlaybackProblemLog
{
    public static string Describe(Problem problem) =>
        BaleCoreNative.Call("problem_log.describe", writer =>
        {
            writer.Text("type", problem.Type);
            writer.Text("title", problem.Title);
            writer.WriteNumber("response_status_code", problem.ResponseStatusCode);
            writer.Number("status", problem.Status);
            writer.WriteStartArray("errors");
            foreach (var error in problem.Errors ?? [])
            {
                writer.WriteStartObject();
                writer.Text("location", error.Location);
                writer.Text("code", error.Code);
                writer.WriteEndObject();
            }
            writer.WriteEndArray();
        }, BaleCoreJson.Default.String);
}
