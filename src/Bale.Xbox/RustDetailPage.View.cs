using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Profiles;
using Bale.Core.Settings;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// The page as the view of its title's page: that one's drawings go to bale_ui as they are. The details line is put together
/// here, as it goes by the viewer's picks and by what this console plays; the pictures come from the disk cache.
/// </summary>
public sealed partial class RustDetailPage
{
    // The details line's values, which the rows of "…" show too.
    private PlaybackSummaryValues? _playback;

    TitlePageLook ITitlePageView.Look(TitlePageLine line)
    {
        var playable = line.Playable;
        var picks = _entry.Picks.For(playable);
        return new(LayoutV2.Tokens, XamlRoot?.RasterizationScale ?? RailSlotLayout.PixelScaleAt1080p, MenuCardOverlays.Current,
            DetailsLine(line, picks), SameClock: playable is null || PlayLabel.StartOverrideFor(playable, picks) is null);
    }

    /// <summary>The details line after the credit: "audio · subtitles · quality" of what Play plays.</summary>
    private string DetailsLine(TitlePageLine line, PlaybackSelection picks)
    {
        var version = line.Playable is { } playable ? PlaybackFormatting.SelectDisplayVersion(playable, picks) : null;
        // An AV1 version the viewer may play warms rav1g while they read this page, once per process and off the UI
        // thread (owner, 2026-11-26; Rav1gPrewarm).
        if (string.Equals(version?.CodecVideo?.Trim(), "av1", StringComparison.OrdinalIgnoreCase))
            Rav1gPrewarm.ForDetail(line.Playable!.Files, version!.FileId);
        var auto = _entry.Auto;
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, auto?.AudioLanguage, auto?.Audio,
            _entry.Picks.PendingAudioChoiceFor(line.Playable));
        _playback = _entry.Summary.Update(line.Title, line.Play, line.Playing, line.Transitioning,
            picks.FileId, picks.AudioIndex, picks.SubtitleIndex,
            automaticAudioResolutionKnown: auto is not null, automaticAudioTrackOrdinal: automaticAudio,
            subtitleAutoContext: auto?.Subtitles, selectedEditionId: picks.EditionId);
        return LayoutV2Editorial.Details(credit: null, _playback);
    }

    void ITitlePageView.DrawAll(ReadOnlySpan<byte> drawing)
    {
        _rust?.SetDetail(drawing);
        Host.SetItems(Array.Empty<string>(), append: false);
#if DEBUG_SERVER
        // The DetailOpen breakdown (PageFrame starts it): Rust lays the page out and draws it in this call.
        var timing = DebugDetailOpenTiming.Shared;
        if (!timing.IsActive) return;
        timing.MarkHero();
        timing.RecordLayoutPass();
        timing.MarkCastRail(none: _entry.Line?.Title.Cast.Count is not > 0);
#endif
    }

    void ITitlePageView.DrawTop(ReadOnlySpan<byte> drawing) => _rust?.SetDetailTop(drawing);

    void ITitlePageView.ShowLoading(string shape) => _rust?.SetDetailState(RustUi.DetailState.Loading, shape);

    void ITitlePageView.ShowError(string message)
    {
        _rust?.SetDetailState(RustUi.DetailState.Error, message, HomeFeedback.RetryLabel);
        Host.Clear();
    }

    /// <summary>
    /// What Auto goes by: the audio language and the viewer's subtitle settings. After a failed read it stays what it was on an
    /// earlier visit, else it is the console's own setting.
    /// </summary>
    private async Task LoadAudioPolicyAsync(SiloClient client, CancellationToken token)
    {
        var language = PlaybackAudioSelection.EffectivePreferredAudioLanguage(AppSettings.AudioLanguage, null);
        SubtitleAutoContext? subtitles = null;
        if (_entry.Auto is { } known) (language, subtitles) = (known.AudioLanguage, known.Subtitles);
        try
        {
            if (client.ProfileId is { } profileId)
            {
                var preferences = client.SubtitleSettings.ReadPreferencesAsync(token);
                Profile? profile = null;
                try { profile = (await client.GetProfilesAsync(token)).FirstOrDefault(item => item.Id == profileId); }
                catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
                catch (Exception ex) { Log.Error("Rust detail audio policy", ex); }
                subtitles = SubtitlePreferences.AutoContextFor(await preferences, profile);
                language = PlaybackAudioSelection.EffectivePreferredAudioLanguage(AppSettings.AudioLanguage, profile?.Language);
            }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { return; }
        catch (Exception ex)
        {
            Log.Error("Rust detail audio policy", ex);
        }
        if (token.IsCancellationRequested) return;
        _entry.Auto = new(language, subtitles, XboxAudioCapabilities.Current);
        _page?.DrawTop();
    }

    private void DeliverPictures(TitlePage page, string[] keys)
    {
        if (_rust is not { } rust || _life is not { } life) return;
        var addresses = page.Pictures(keys);
        foreach (var (key, address) in keys.Zip(addresses))
        {
            if (address is null) rust.DetailPicture(key, null);
            else _ = DeliverPictureAsync(rust, key, address, life.Token);
        }
    }

    private async Task DeliverPictureAsync(RustUi rust, string key, Uri uri, CancellationToken cancellation)
    {
        string? path;
        var cached = false;
        try
        {
            path = await Artwork.CachedFileAsync(uri, out cached);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail artwork", ex);
            path = null;
        }
        if (!cancellation.IsCancellationRequested && ReferenceEquals(rust, _rust)) rust.DetailPicture(key, path, cached);
    }

#if DEBUG_SERVER
    /// <summary>The DetailOpen breakdown's wait for the title: the read that the title's page asks for next, which DetailFeed keeps.</summary>
    private async Task DebugTimeReadAsync(SiloClient client)
    {
        var timing = DebugDetailOpenTiming.Shared;
        timing.At("loadStart");
        if (!timing.IsActive) return;
        var read = client.Detail.GetAsync(_entry.ContentId);
        timing.MarkDataStart(preloaded: read.IsCompleted);
        try
        {
            await read;
        }
        catch (Exception)
        {
            // The title's page shows it.
            return;
        }
        timing.MarkDataReady();
    }
#endif
}
