using System.Text;

namespace Bale.Core.Native;

/// <summary>
/// Carries text with lone surrogates through one call. JSON can't hold them, and <c>PlaybackStats.CompactValue</c> can cut a
/// codec name inside a pair. Each one crosses as a private-use character (U+10F800 and up), which .NET's and Rust's text
/// rules leave alone, and comes back as it was. Real characters from that range cross as their two halves.
/// </summary>
/// <param name="comesBack">False: the text doesn't, and JSON's replacement character may take their place.</param>
internal sealed class LoneSurrogates(bool comesBack = true)
{
    private const char FirstHigh = '\uDBFE';
    private bool _replaced;

    public string? Replace(string? value)
    {
        if (value is null || !comesBack) return value;
        StringBuilder? result = null;
        for (var i = 0; i < value.Length; i++)
        {
            var unit = value[i];
            if (char.IsHighSurrogate(unit) && unit < FirstHigh && i + 1 < value.Length && char.IsLowSurrogate(value[i + 1]))
            {
                result?.Append(unit).Append(value[i + 1]);
                i++;
            }
            else if (char.IsSurrogate(unit))
            {
                var index = unit - 0xD800;
                result ??= new StringBuilder(value, 0, i, value.Length + 8);
                result.Append((char)(FirstHigh + (index >> 10))).Append((char)(0xDC00 + (index & 0x3FF)));
            }
            else result?.Append(unit);
        }
        if (result is null) return value;
        _replaced = true;
        return result.ToString();
    }

    public string? Restore(string? value)
    {
        if (!_replaced || value is null) return value;
        var result = new StringBuilder(value.Length);
        for (var i = 0; i < value.Length; i++)
        {
            // Rust returns valid text, so a high surrogate is always followed by its low one.
            if (value[i] < FirstHigh || !char.IsHighSurrogate(value[i])) result.Append(value[i]);
            else result.Append((char)(0xD800 + ((value[i] - FirstHigh) << 10) + (value[++i] - 0xDC00)));
        }
        return result.ToString();
    }
}
