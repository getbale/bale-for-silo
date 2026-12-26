using Bale.Core.Settings;

namespace Bale.Core.Tests;

/// <summary>Settings › Subtitles › Language (silo-android shared LanguageOptions.kt over the manifest's language floor).</summary>
public class SettingsLanguagesTests
{
    [Fact]
    public void TheFloorIsTheManifestsSetWithItsRegionalVariants()
    {
        // contracts/settings/v1/manifest.json playback_subtitle_languages at revision 39.
        Assert.Equal(46, SettingsLanguages.SubtitleFloor.Count);
        Assert.Equal(["ar", "bn", "bg", "zh", "zh-Hans", "zh-Hant", "hr"], SettingsLanguages.SubtitleFloor.Take(7));
        Assert.Equal(["en-US", "en-GB", "fr-CA", "pt-BR", "pt-PT", "es-419", "es-ES"],
            SettingsLanguages.SubtitleFloor.Where(tag => tag.Contains('-') && !tag.StartsWith("zh")));
        Assert.Equal(SettingsLanguages.SubtitleFloor.Count, SettingsLanguages.SubtitleFloor.Distinct().Count());
    }

    [Fact]
    public void NoneLeadsThenTheFloorSuggestionsAndTheCurrentValueEachOnce()
    {
        var options = SettingsLanguages.SubtitleOptions("eng", ["ja", "x-klingon", "Off", "de-AT", "de_AT", "pt_BR", "und", " "]);
        Assert.Equal(new SettingsChoice("", "None"), options[0]);
        var ids = options.Select(option => option.Id).ToList();
        // A suggestion already in the floor is not repeated; one that is a new language or region is added once.
        Assert.Single(ids, id => id == "ja");
        Assert.Single(ids, id => id is "de-AT" or "de_AT");
        Assert.Single(ids, id => id is "pt-BR" or "pt_BR");
        Assert.DoesNotContain("x-klingon", ids);
        Assert.DoesNotContain("Off", ids);
        Assert.DoesNotContain("und", ids);
        // The current value replaces its alias in the floor, so its exact spelling is the checked row.
        Assert.Contains("eng", ids);
        Assert.DoesNotContain("en", ids);
        Assert.Equal(1 + SettingsLanguages.SubtitleFloor.Count + 1, options.Count);
    }

    [Fact]
    public void TheAudioLanguagesAreTheSubtitlesOnesWithoutNone()
    {
        string[] suggested = ["ja", "ko", "x-klingon", "pt-BR"];
        Assert.Equal(SettingsLanguages.SubtitleOptions(null, suggested).Skip(1), SettingsLanguages.AudioOptions(null, suggested, false));
        Assert.Equal(SettingsLanguages.SubtitleFloor.Count, SettingsLanguages.AudioOptions("", null, false).Count);
        Assert.Contains("eng", SettingsLanguages.AudioOptions("eng", null, false).Select(option => option.Id));
    }

    [Theory]
    [InlineData(null)]
    [InlineData("")]
    [InlineData("ja")]
    public void TheOriginalLanguageLeadsTheAudioLanguagesWhereTheServerHasIt(string? current)
    {
        var options = SettingsLanguages.AudioOptions(current, null, true);
        Assert.Equal(new SettingsChoice("x-silo-original", "Original language"), options[0]);
        Assert.Equal(SettingsLanguages.AudioOptions(current, null, false), options.Skip(1));
        // The choice that is checked for a value of this device's own.
        if (current is not null) Assert.Contains(SettingsLanguages.AudioId(current), options.Select(option => option.Id));
    }

    [Fact]
    public void LabelsAreEnglishLanguageNamesAndNoneForNoPreference()
    {
        Assert.Equal("None", SettingsLanguages.SubtitleLabel(null));
        Assert.Equal("Original language", SettingsLanguages.AudioLabel(""));
        Assert.Equal("Japanese", SettingsLanguages.AudioLabel("ja"));
        Assert.Equal("None", SettingsLanguages.SubtitleLabel(""));
        Assert.Equal("None", SettingsLanguages.SubtitleLabel("Off"));
        Assert.Equal("English", SettingsLanguages.SubtitleLabel("en"));
        Assert.Equal("English", SettingsLanguages.SubtitleLabel("eng"));
        Assert.Equal("Japanese", SettingsLanguages.SubtitleLabel("ja"));
        Assert.Equal("Portuguese (Brazil)", SettingsLanguages.SubtitleLabel("pt-BR"));
        Assert.Equal("Chinese (Simplified)", SettingsLanguages.SubtitleLabel("zh-Hans"));
        Assert.Equal("Chinese (Traditional)", SettingsLanguages.SubtitleLabel("zh-Hant"));
        Assert.Equal("Spanish (Latin America)", SettingsLanguages.SubtitleLabel("es-419"));
        Assert.Equal("English (United Kingdom)", SettingsLanguages.SubtitleLabel("en-GB"));
        var labels = SettingsLanguages.SubtitleOptions(null, null).Skip(1).Select(option => option.Label).ToList();
        Assert.All(labels, label => Assert.False(string.IsNullOrWhiteSpace(label)));
        Assert.Equal(labels.Count, labels.Distinct().Count());
        Assert.Equal("Language", SettingsLanguages.SubtitleTitle);
    }

    [Fact]
    public void PreservableTagsAreLanguageTagsOnly()
    {
        Assert.True(SettingsLanguages.IsPreservable("en"));
        Assert.True(SettingsLanguages.IsPreservable("es-419"));
        Assert.True(SettingsLanguages.IsPreservable("zh_Hant"));
        Assert.False(SettingsLanguages.IsPreservable("Default"));
        Assert.False(SettingsLanguages.IsPreservable("English"));
        Assert.False(SettingsLanguages.IsPreservable("und"));
        Assert.False(SettingsLanguages.IsPreservable("e"));
        Assert.False(SettingsLanguages.IsPreservable(null));
    }
}
