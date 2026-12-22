using Bale.Core.Playback;

/// <summary>Saves bytes of an original_http stream (its head, or one range) to a private local file for offline probes.</summary>
internal static class PlayPlanHeadFile
{
    internal static Task<long> SaveAsync(PlaybackMedia media, string path, long bytes, CancellationToken cancellationToken)
        => SaveAsync(media, path, 0, bytes, cancellationToken);

    internal static async Task<long> SaveAsync(PlaybackMedia media, string path, long offset, long bytes, CancellationToken cancellationToken)
    {
        if (OperatingSystem.IsWindows()) throw new PlatformNotSupportedException("Head files require Unix permissions.");
        // The response carries auth-gated media; never print its URL, headers or failure text.
        // The player's own reader: an API answer is held in memory whole, and a range can be far larger.
        await using var source = await media.OpenNativeStreamAsync(cancellationToken);
        source.Position = Math.Min(offset, source.Length);
        await using var destination = new FileStream(Path.GetFullPath(path), new FileStreamOptions
        {
            Mode = FileMode.CreateNew,
            Access = FileAccess.Write,
            Share = FileShare.None,
            Options = FileOptions.Asynchronous,
            UnixCreateMode = UnixFileMode.UserRead | UnixFileMode.UserWrite,
        });
        var buffer = new byte[1 << 20];
        while (destination.Length < bytes)
        {
            var read = await source.ReadAsync(buffer.AsMemory(0, (int)Math.Min(buffer.Length, bytes - destination.Length)), cancellationToken);
            if (read == 0) break;
            await destination.WriteAsync(buffer.AsMemory(0, read), cancellationToken);
        }
        return destination.Length;
    }
}
