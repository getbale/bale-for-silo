#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>
/// Home re-entry memory ablations (docs/ui-memory.md, "Home re-entry bisect"): each switch turns off or alters one piece
/// of work the cached shell does when it comes back (Back from Detail, Settings, the player…). Two more replace the cached
/// tree instead (same doc, "Fresh shell and Home tree"): "shell-cache" off builds a new shell on every return, "home-tree"
/// off (the default in every build) drops Home's rails while the shell is covered; on restores the old cached tree.
/// "playback-teardown=off" keeps cached menu trees during video. Memory only: restart/reset restores production defaults
/// (home-tree off, all others on); nothing is saved to settings or the art cache.
/// </summary>
internal sealed class DebugReentrySwitches
{
    internal const string Names = "read|apply|notify|art-reuse|watch|marquee|shadows|fade|overlap|focus|rail|residency|shell-cache|home-tree|playback-teardown";
    private static readonly string[] Keys = Names.Split('|');
    private static readonly int DefaultDisabled = 1 << Array.IndexOf(Keys, "home-tree");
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
        return string.Join(" ", Keys.Select((key, index) => $"{key}={((disabled & (1 << index)) == 0 ? "on" : "off")}"));
    }
}

internal static class DebugReentry
{
    internal static readonly DebugReentrySwitches Switches = new();

    /// <summary>
    /// The "notify" ablation: set on the UI thread around a returning Home's row update, so row and card models take
    /// the new data without raising PropertyChanged (x:Bind keeps the old values). Thread-static, never seen elsewhere.
    /// </summary>
    [ThreadStatic] internal static bool SilentBindings;
}
#endif
