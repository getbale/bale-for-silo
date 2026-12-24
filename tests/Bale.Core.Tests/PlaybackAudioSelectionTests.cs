using Bale.Core.Detail;

namespace Bale.Core.Tests;

/// <summary>The language that Auto looks for. Which track it takes is native/bale-core/src/title_choice/auto_audio.rs.</summary>
public class PlaybackAudioSelectionTests
{
    [Theory]
    [InlineData("  es  ", "en", "es")]
    [InlineData("", "  ja ", "ja")]
    [InlineData(" \t ", "fr", "fr")]
    [InlineData(null, "es", "es")]
    [InlineData(null, " ", null)]
    [InlineData(null, null, null)]
    public void SettingsLanguageWinsThenProfileWithBlankValuesIgnored(string? settings, string? profile, string? expected) =>
        Assert.Equal(expected, PlaybackAudioSelection.EffectivePreferredAudioLanguage(settings, profile));
}
