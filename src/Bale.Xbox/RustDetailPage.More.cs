using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

/// <summary>
/// The panels over the Rust Detail page: the synopsis reader (Select on the synopsis), and the "…" popover (ui-pages B.1: on the
/// right content edge, its bottom level with the buttons; the shared Rust menu panel places it from its anchor). Its rows are
/// Audio, Subtitles, Edition and Version, each drilling into a selector in the same panel, then the title's page's own
/// (<see cref="TitlePage.More"/>). Play, Start Over and an episode play with the picks (LaunchSelection). The panels take XAML
/// focus while open; closing gives it back to Rust's page, its focus still on "…".
/// </summary>
public sealed partial class RustDetailPage
{
    // The open selector: Back in it goes to its row of "…".
    private PlaybackSelectorKind? _selector;

    private bool PanelOpen => MoreMenu.IsOpen || SelectorMenu.IsOpen || SynopsisReader.IsOpen;

    private void InitPanels()
    {
        SynopsisReader.Dismissed += GiveFocusBack;
        SelectorMenu.UseRust = true;
        SelectorMenu.Dismissed += DismissSelector;
        MoreMenu.UseRust = true;
        MoreMenu.Dismissed += () => DismissMore();
    }

    /// <summary>Back closes the open panel first.</summary>
    private bool PanelBack()
    {
        if (SynopsisReader.Dismiss()) return true;
        if (SelectorMenu.IsOpen)
        {
            DismissSelector();
            return true;
        }
        return DismissMore();
    }

    /// <summary>Back or an outside tap on More: it closes and focus returns to Rust's "…".</summary>
    private bool DismissMore()
    {
        if (!MoreMenu.IsOpen) return false;
        MoreMenu.Hide();
        GiveFocusBack();
        return true;
    }

    private void GiveFocusBack()
    {
        if (!PanelOpen && _rust is not null) Host.Focus(FocusState.Programmatic);
    }

    /// <summary>Every synopsis opens in the reader, the episode's when the hero shows it.</summary>
    private void OpenReader(TitlePage page)
    {
        if (PanelOpen || page.Reader() is not { } content) return;
        SynopsisReader.ShowReader(content, () => Host.Focus(FocusState.Programmatic));
    }

    /// <param name="from">The selector the viewer comes back from: its row gets focus.</param>
    private void ShowMoreMenu(PlaybackSelectorKind? from = null)
    {
        if (_page is not { } page || page.Line() is not { } line || PanelOpen || !PlaceMoreAnchor()) return;
        var playbackActions = PlaybackActions(line);
        var rows = playbackActions
            .Select(action => new OverlayMenuRow(action.Label, () => OpenSelector(page, action.Kind, action.Label), action.Value, DrillIn: true))
            .Concat(page.More().Select(row => new OverlayMenuRow(row.Label, () => RunMoreAction(page, row))))
            .ToArray();
        // ST-6a: when the panel can't open, the toast shows and focus stays on "…".
        if (!MoreMenu.Show("More", rows, () => AnchorRect(MoreMenu),
                initialRow: Array.FindIndex(playbackActions, action => action.Kind == from), dividerBefore: playbackActions.Length))
            GiveFocusBack();
    }

    /// <summary>The "…" anchor in <paramref name="panel"/>'s coordinates.</summary>
    private Rect AnchorRect(UIElement panel) =>
        MoreAnchor.TransformToVisual(panel).TransformBounds(new Rect(0, 0, MoreAnchor.ActualWidth, MoreAnchor.ActualHeight));

    /// <summary>Puts the invisible anchor on Rust's "…", the last of its buttons.</summary>
    private bool PlaceMoreAnchor()
    {
        Rect? last = null;
        for (var button = 0; _rust?.DetailActionRect(button) is { } rect; button++) last = rect;
        if (last is not { } anchor) return false;
        try
        {
            var width = Host.ActualWidth;
            Canvas.SetLeft(MoreAnchor, anchor.X * width);
            Canvas.SetTop(MoreAnchor, anchor.Y * width);
            MoreAnchor.Width = anchor.Width * width;
            MoreAnchor.Height = anchor.Height * width;
            MoreAnchor.UpdateLayout();
            return true;
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: More anchor", ex);
            return false;
        }
    }

    /// <summary>
    /// The selectors that can open, with the values the details line shows; none on an item that can't play
    /// (<see cref="Playability"/>).
    /// </summary>
    private (PlaybackSelectorKind Kind, string Label, string? Value)[] PlaybackActions(TitlePageLine line)
    {
        // An audiobook can't play yet: "…" keeps Favorite and Watched only (ui-pages B.1, decisions #41).
        if (line.Playable is not { } playable || !Playability.CanPlay(line.Title.Type)) return [];
        var states = PlaybackFormatting.SelectorStates(playable, _entry.Picks.For(playable));
        (PlaybackSelectorKind Kind, string Label, string? Value)[] rows =
        [
            (PlaybackSelectorKind.Audio, "Audio", _playback?.Audio),
            (PlaybackSelectorKind.Subtitles, "Subtitles", _playback?.Subtitles),
            // Edition before Version, as Silo's web app: an edition holds its versions (decision 38).
            (PlaybackSelectorKind.Edition, "Edition", states.EditionLabel),
            (PlaybackSelectorKind.Version, "Version", _playback?.Version),
        ];
        return rows.Where(row => states.CanOpen(row.Kind)).ToArray();
    }

    private void RunMoreAction(TitlePage page, TitlePageMoreRow row)
    {
        MoreMenu.Hide();
        switch (row.Action)
        {
            case "show_series_info":
                page.Tell(new TitlePageEvent.Info());
                break;
            case "toggle_favorite":
                page.Tell(new TitlePageEvent.Toggle("favorite"));
                break;
            case "toggle_watched":
                page.Tell(new TitlePageEvent.Toggle("watched"));
                break;
            case "toggle_season_watched":
                page.Tell(new TitlePageEvent.ToggleSeason());
                break;
            case "go_to_season" when row is { SeriesId: { } series, Season: { } season }:
                var (target, entry) = DetailRoute.Target(new SeriesDetailEntry(series, season, null));
                Frame.Navigate(target, entry);
                return;
            case "go_to_series" when row.SeriesId is { } series:
                DetailRoute.Navigate(Frame, series, "series");
                return;
        }
        GiveFocusBack();
    }

    /// <summary>Only an interactive selector opens; else back to More on that row.</summary>
    private void OpenSelector(TitlePage page, PlaybackSelectorKind kind, string label)
    {
        MoreMenu.Hide();
        if (page.Line()?.Playable is not { } playable
            || PlaybackFormatting.InteractiveSelectorOptions(kind, playable, _entry.Picks.For(playable)) is not { } options)
        {
            ShowMoreMenu(kind);
            return;
        }
        _selector = kind;
        var rows = options.Select(option => new OverlayMenuRow(option.Title, () => OnOptionChosen(page, playable, kind, option), option.Detail,
            Selected: option.IsSelected, Enabled: option.IsEnabled)).ToArray();
        // ST-6a: when the panel can't open, the toast shows and focus goes back to "…", not to More.
        if (!SelectorMenu.Show(label, rows, () => AnchorRect(SelectorMenu), PlaybackSelectorNavigation.InitialIndex(options), drillIn: true))
        {
            _selector = null;
            GiveFocusBack();
        }
    }

    /// <summary>Back in a selector: back to More on the row that opened it (TVActionPopoverMenu).</summary>
    private void DismissSelector()
    {
        var from = _selector;
        CloseSelector();
        if (from is not null) ShowMoreMenu(from);
        else GiveFocusBack();
    }

    private void CloseSelector()
    {
        SelectorMenu.Hide();
        _selector = null;
    }

    /// <summary>The pick applies at once; audio and subtitles are saved as preferences.</summary>
    /// <param name="playable">The title the selector was opened for.</param>
    private async void OnOptionChosen(TitlePage page, ItemDetail playable, PlaybackSelectorKind kind, PlaybackSelectorOption option)
    {
        CloseSelector();
        GiveFocusBack();
        if (page.Line()?.Playable?.ContentId != playable.ContentId) return;
        var entry = _entry;
        var picks = entry.Picks.Select(playable, kind, option);
        page.Tell(new TitlePageEvent.Alert(string.Empty));
        page.DrawTop();
        if (kind is PlaybackSelectorKind.Edition or PlaybackSelectorKind.Version || Session.Client is not { } client
            || PlaybackFormatting.SelectDisplayVersion(playable, picks) is not { } version) return;
        var pick = ++entry.TrackPicks;
        var failure = PlaybackTrackChoices.SaveFailedMessage;
        try
        {
            await client.Detail.SaveTrackChoiceAsync(playable, version, kind, option.TrackIndex);
            if (pick != entry.TrackPicks) return;
            // Its effective tracks are others now.
            failure = PlaybackTrackChoices.RefreshFailedMessage;
            var read = await client.Detail.ReadAgainAsync(playable.ContentId);
            if (pick == entry.TrackPicks) page.TakeTracks(read);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail playback choice", ex);
            if (pick == entry.TrackPicks) page.Tell(new TitlePageEvent.Alert(failure));
        }
    }
}
