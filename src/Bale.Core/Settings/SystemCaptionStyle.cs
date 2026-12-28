namespace Bale.Core.Settings;

/// <summary>The console's caption font (UWP ClosedCaptionStyle, same order).</summary>
public enum SystemCaptionFont
{
    Default, MonospacedWithSerifs, ProportionalWithSerifs, MonospacedWithoutSerifs, ProportionalWithoutSerifs, Casual, Cursive,
    SmallCapitals,
}

/// <summary>The console's caption edge (UWP ClosedCaptionEdgeEffect, same order).</summary>
public enum SystemCaptionEdge { Default, None, Raised, Depressed, Uniform, DropShadow }

/// <summary>
/// The console's own caption settings (Settings › Accessibility › Closed captions; UWP ClosedCaptionProperties), each
/// null or Default where the system leaves it to the app. Settings › Subtitles › Use Device Settings draws subtitles
/// in them, as Android TV follows the system captioning style (tvOS "Match Device Settings" parity).
/// </summary>
/// <param name="FontColor">#rrggbb, or null for Default.</param>
/// <param name="FontOpacity">Percent, or null for Default.</param>
/// <param name="FontScale">0.5, 1, 1.5 or 2; null for Default, which is 100%.</param>
/// <param name="BackgroundColor">#rrggbb, or null for Default.</param>
/// <param name="BackgroundOpacity">Percent, or null for Default.</param>
public sealed record SystemCaptionStyle(string? FontColor = null, int? FontOpacity = null, double? FontScale = null,
    SystemCaptionFont Font = SystemCaptionFont.Default, SystemCaptionEdge Edge = SystemCaptionEdge.Default,
    string? BackgroundColor = null, int? BackgroundOpacity = null);
