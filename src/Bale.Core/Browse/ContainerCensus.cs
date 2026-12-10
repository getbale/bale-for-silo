namespace Bale.Core.Browse;

/// <summary>
/// Developer statistic: groups the container names Silo reports for catalog items (its overlay summary's
/// container, an ffprobe format name upper-cased) into the buckets that decide which demuxers matter.
/// Counts only; it never keeps item identities.
/// </summary>
public sealed class ContainerCensus
{
    public const string Mkv = "MKV/WebM";
    public const string Mp4 = "MP4/M4V/MOV";
    public const string Ts = "TS/M2TS/MTS";
    public const string Avi = "AVI";
    public const string Unknown = "(no container info)";

    private readonly Dictionary<string, Dictionary<string, int>> _counts = new(StringComparer.Ordinal);

    /// <summary>Maps a reported container (ffprobe format list or a file extension) to its bucket.</summary>
    public static string Bucket(string? container)
    {
        if (string.IsNullOrWhiteSpace(container)) return Unknown;
        var names = container.Trim().ToLowerInvariant().Split(',', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
        bool Has(params string[] any) => names.Any(n => any.Contains(n.TrimStart('.')));
        if (Has("matroska", "webm", "mkv", "mka", "mk3d")) return Mkv;
        if (Has("mov", "mp4", "m4v", "m4a", "3gp", "3g2", "mj2", "ismv")) return Mp4;
        if (Has("mpegts", "mpegtsraw", "ts", "m2ts", "mts", "m2t", "tp")) return Ts;
        if (Has("avi")) return Avi;
        return "other: " + string.Join(",", names);
    }

    public void Add(string kind, string? container)
    {
        if (!_counts.TryGetValue(kind, out var byBucket)) _counts[kind] = byBucket = new(StringComparer.Ordinal);
        var bucket = Bucket(container);
        byBucket[bucket] = byBucket.GetValueOrDefault(bucket) + 1;
    }

    public IReadOnlyCollection<string> Kinds => _counts.Keys;

    public int Count(string kind, string bucket) => _counts.TryGetValue(kind, out var b) ? b.GetValueOrDefault(bucket) : 0;

    /// <summary>Every bucket seen, the four named ones first.</summary>
    public IReadOnlyList<string> Buckets()
    {
        string[] fixedOrder = [Mkv, Mp4, Ts, Avi];
        var seen = _counts.Values.SelectMany(b => b.Keys).Distinct().ToHashSet();
        return fixedOrder.Concat(seen.Where(b => !fixedOrder.Contains(b) && b != Unknown).Order(StringComparer.Ordinal)).Append(Unknown).ToList();
    }
}
