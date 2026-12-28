using System.Text.Json;
using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.Playback;
using Windows.System;
using Windows.UI.Xaml;

namespace Bale.Xbox.Services;

/// <summary>What a page starts: the player, its programs and its AV1 decoder ahead of it, and the app that opens a trailer's link.</summary>
internal sealed partial class HostedPage
{
    // What went out for the player while the page still read its title.
    private PlaybackHeadStart? _headStart;
    private bool _isLoadingPlay;

    /// <summary>What Auto goes by as far as the console knows it.</summary>
    private static AppPlayback Playback(SiloClient client)
    {
        // The TV may have changed since launch: refresh before the page picks a version.
        PlaybackClaims.RefreshVersionMatch();
        return new(XboxAudioCapabilities.Current, client.Settings.AudioLanguage is { Known: true } setting ? setting.Language : null,
            DisplayVersionMatch.Current);
    }

    private bool OnTitleRequest(string? what, JsonElement request)
    {
        switch (what)
        {
            case "prepare_player":
                _headStart = PlayerRequest.BeginStart(_client!);
                return true;
            case "link":
                _ = OpenLinkAsync(Text(request, "url")!);
                return true;
            default:
                return false;
        }
    }

    /// <summary>Makes a player ready with a title that the page has, on the file and the tracks it chose.</summary>
    /// <param name="play">navigation/host.rs's <c>Play</c>.</param>
    internal bool MakePlayer(JsonElement play)
    {
        var headStart = _headStart;
        _headStart = null;
        try
        {
            var title = Page.Title(Text(play, "content_id")!, Text(play, "library"))
                ?? throw new InvalidOperationException("The page has no such title.");
            // Its own title doesn't say which episode is the last one its file plays.
            if (Number(play, "episode_number_end") is { } end) title = title with { EpisodeNumberEnd = (long)end };
            PagesWindow.Prepare(new PlayerRequest(title, AppPage.ReadTracks(play.GetProperty("tracks")),
                Number(play, "start"), SuppressResumeRewind: Is(play, "is_exact")) { HeadStart = headStart });
            return true;
        }
        catch (Exception ex)
        {
            Log.Error("Rust page: player handoff", ex);
            return false;
        }
    }

    private static double? Number(JsonElement json, string name) =>
        json.GetProperty(name) is { ValueKind: JsonValueKind.Number } number ? number.GetDouble() : null;

    /// <summary>
    /// Play in the menu of a card starts a title without its page. One at a time: a second Play while the first one's title loads
    /// does nothing.
    /// </summary>
    internal async Task LoadPlayAsync(string contentId, string? library)
    {
        if (_isLoadingPlay || _client is not { } client) return;
        _isLoadingPlay = true;
        try
        {
            var request = await CardPlayback.RequestAsync(client, contentId, library);
            // Detail, Back or a profile change while the target loaded owns the next screen: never push over it.
            if (_wasLeft || !IsForViewer) return;
            if (request is null)
            {
                Toasts.Show(CardPlayback.LoadFailed);
                return;
            }
            PagesWindow.Prepare(request);
            PagesWindow.Tell(WindowEvent.PlayReady(Page.Id));
        }
        catch (Exception ex)
        {
            Log.Info($"Rust page: play handoff type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            Toasts.Show(CardPlayback.LoadFailed);
        }
        finally
        {
            _isLoadingPlay = false;
        }
    }

    /// <summary>
    /// An AV1 version the viewer may play warms rav1g while they read the page, once per process and off the UI thread (owner,
    /// 2026-11-26; Rav1gPrewarm).
    /// </summary>
    private void WarmDecoder(string contentId, string? file)
    {
        if (!Rav1gPrewarm.Requested && Page.Title(contentId, library: null) is { } title) Rav1gPrewarm.ForDetail(title.Files, file);
    }

    /// <summary>A trailer goes to the app that opens its link, which is never logged. The page says when there is none.</summary>
    private async Task OpenLinkAsync(string url)
    {
        var opened = false;
        try
        {
            opened = await Launcher.LaunchUriAsync(new Uri(url));
        }
        catch (Exception ex)
        {
            Log.Info($"Rust page: link type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
        }
        Page.TellLink(opened);
    }

    // ---- Home at rest

    // Made when first asked for; looks twice a second whether the page rests, until it has rested once.
    private DispatcherTimer? _rest;
    private long _restSince, _restMs;
    private Av1Title? _restAv1;

    /// <summary>
    /// Once Home rests, AV1's and the tone map's GPU programs are built ahead of the title that will need them (host.rs's
    /// <c>PrepareAtRest</c>). A button counts wherever it was pressed, also in the shell's bar.
    /// </summary>
    private void PrepareAtRest(JsonElement request)
    {
        if (_wasLeft || (Rav1gPrewarm.Requested && !ToneMapPrepare.Wanted)) return;
        _restSince = Environment.TickCount64;
        _restMs = request.GetProperty("after_ms").GetInt64();
        _restAv1 = request.GetProperty("av1") is { ValueKind: JsonValueKind.Object } av1 ? new Av1Title(Text(av1, "resolution"), Text(av1, "hdr")) : null;
        if (_rest is null)
        {
            _rest = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(500) };
            _rest.Tick += (_, _) => OnRest();
        }
        _rest.Start();
    }

    private void OnRest()
    {
        if (Environment.TickCount64 - Math.Max(_restSince, UiCollection.LastInput) < _restMs) return;
        _rest?.Stop();
        Rav1gPrewarm.ForHome(_restAv1);
        ToneMapPrepare.ForHome();
    }
}
