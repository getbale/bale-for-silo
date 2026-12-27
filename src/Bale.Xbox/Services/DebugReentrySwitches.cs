#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>
/// Re-entry memory ablations (docs/ui-memory.md, "Home re-entry bisect"): each switch turns off or alters one piece of
/// work the cached shell does when it comes back (Back from Detail, Settings, the player…). "playback-teardown=off" keeps cached
/// menu trees during video. Memory only: restart/reset turns all on; nothing is saved to settings or the art cache.
/// </summary>
internal sealed class DebugReentrySwitches
{
    internal const string Names = "art-reuse|fade|overlap|residency|shell-cache|playback-teardown";
    /// <summary>Taken as before, and nothing changes: what a shell knows is Rust's, and there is no cached tree to do without.</summary>
    private const string Over = "shell-cache";
    private static readonly string[] Keys = Names.Split('|');
    private const int DefaultDisabled = 0;
    private int _disabled = DefaultDisabled;

    internal bool Enabled(string name) => Array.IndexOf(Keys, name) is var index && index >= 0
        && (Volatile.Read(ref _disabled) & (1 << index)) == 0;

    // Validate the entire request before changing anything. CAS preserves concurrent updates.
    internal bool TryApply(IReadOnlyDictionary<string, string> values)
    {
        if (values.Count == 0) return false;
        if (values.Count == 1 && values.GetValueOrDefault("reset") == "1")
        {
            Interlocked.Exchange(ref _disabled, DefaultDisabled);
            return true;
        }
        var on = 0;
        var off = 0;
        foreach (var (name, value) in values)
        {
            var index = Array.IndexOf(Keys, name);
            if (index < 0 || value is not ("on" or "off")) return false;
            if (value == "on") on |= 1 << index;
            else off |= 1 << index;
        }
        int previous;
        do { previous = Volatile.Read(ref _disabled); }
        while (Interlocked.CompareExchange(ref _disabled, (previous & ~on) | off, previous) != previous);
        return true;
    }

    internal string Describe()
    {
        var disabled = Volatile.Read(ref _disabled);
        return string.Join(" ", Keys.Select((key, index) =>
            key == Over ? key + "=does-nothing-any-more" : $"{key}={((disabled & (1 << index)) == 0 ? "on" : "off")}"));
    }
}

internal static class DebugReentry
{
    internal static readonly DebugReentrySwitches Switches = new();
}
#endif
