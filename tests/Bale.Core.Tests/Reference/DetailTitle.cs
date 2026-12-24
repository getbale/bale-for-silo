namespace Bale.Core.Tests.Reference;

/// <summary>
/// The C# original of the no-logo title treatment (TvDetailHero.splitDisplayTitle), before the Rust port (docs/rust-port.md,
/// "Page data"), for differential tests only.
/// </summary>
internal static class DetailTitle
{
    public static (string Title, string? Subtitle) Split(string title)
    {
        foreach (var separator in new[] { ": ", " — ", " – ", " - " })
        {
            var index = title.IndexOf(separator, StringComparison.Ordinal);
            if (index <= 0)
            {
                continue;
            }

            var head = title[..index].Trim();
            var tail = title[(index + separator.Length)..].Trim();
            if (head.Length > 0 && tail.Length > 0)
            {
                return (head, tail);
            }
        }

        return (title, null);
    }
}
