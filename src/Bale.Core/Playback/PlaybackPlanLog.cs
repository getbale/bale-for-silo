using System.Text;
using Bale.Core.Api.Models;
using Bale.Core.Native;

namespace Bale.Core.Playback;

/// <summary>
/// The player's one safe log line per accepted plan: why the server chose this delivery and
/// whether it played another version than the one asked for. Only protocol ids are written,
/// each through Rust's <c>playback_stats::metadata_id</c>; a value that fails it shows as "?".
/// Never the plan's stream URL, headers, grants, source details or a warning's message text.
/// </summary>
public static class PlaybackPlanLog
{
    // A plan's lists are short (silo-server plan_v3.go); the bound keeps a line readable anyway.
    private const int MaxListItems = 8;

    /// <summary>
    /// <c>plan delivery=… reason=… requested=… effective=… quality=… warnings=a,b transformations=c</c>,
    /// omitting empty fields. Values can't contain "=", so the keys stay unambiguous.
    /// </summary>
    public static string Describe(PlaybackPlan? plan)
    {
        var line = new StringBuilder("plan");
        if (plan is null) return line.ToString();
        // The code only: a warning's message is server prose and may name tracks or files.
        var warnings = plan.DegradationWarnings?.Select(warning => warning?.Code).ToArray() ?? [];
        // The name is the transformation's id (protocol_v3.go Transformation…V3 constants).
        var transformations = plan.Transformations?.Select(transformation => transformation?.Name).ToArray() ?? [];
        // One call checks every value.
        var ids = Ids([plan.Delivery, plan.DecisionReason, plan.RequestedMediaFileId, plan.EffectiveMediaFileId, plan.ActiveQuality,
            .. warnings, .. transformations]);
        Add("delivery", ids[0]);
        Add("reason", ids[1]);
        Add("requested", ids[2]);
        Add("effective", ids[3]);
        Add("quality", ids[4]);
        Add("warnings", List(ids.AsSpan(5, warnings.Length)));
        Add("transformations", List(ids.AsSpan(5 + warnings.Length)));
        return line.ToString();

        void Add(string key, string? value)
        {
            if (value is not null) line.Append(' ').Append(key).Append('=').Append(value);
        }
    }

    // Absent stays absent; present but unexpected is "?", so the line shows something was sent.
    private static string?[] Ids(string?[] values)
    {
        if (Array.TrueForAll(values, string.IsNullOrWhiteSpace)) return new string?[values.Length];
        var ids = BaleCorePlaybackStats.MetadataIds(values);
        for (var i = 0; i < ids.Length; i++)
        {
            if (ids[i] is null && !string.IsNullOrWhiteSpace(values[i])) ids[i] = "?";
        }
        return ids;
    }

    private static string? List(ReadOnlySpan<string?> values)
    {
        var ids = values.ToArray().OfType<string>().ToList();
        if (ids.Count == 0) return null;
        var shown = string.Join(',', ids.Take(MaxListItems));
        return ids.Count > MaxListItems ? FormattableString.Invariant($"{shown},+{ids.Count - MaxListItems}") : shown;
    }
}
