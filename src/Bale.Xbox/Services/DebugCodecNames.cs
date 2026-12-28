#if DEBUG_SERVER
namespace Bale.Xbox.Services;

/// <summary>Explicit GUID aliases; unknown subtypes stay raw.</summary>
internal sealed class DebugCodecNames
{
    private readonly Dictionary<string, string> _names = new(StringComparer.OrdinalIgnoreCase);

    internal DebugCodecNames((string Subtype, string Name)[] names)
    {
        foreach (var (subtype, name) in names) _names[Key(subtype)] = name;
    }

    internal string Describe(string subtype) => _names.TryGetValue(Key(subtype), out var name) ? $"{name} [{subtype}]" : subtype;

    private static string Key(string subtype) => Guid.TryParse(subtype, out var guid) ? guid.ToString("D") : subtype;
}
#endif
