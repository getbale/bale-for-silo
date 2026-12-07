using Bale.Core.Detail;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

public sealed partial class DetailPage
{
    private readonly Rail _actionsRail;
    private Control? _actionEntryTarget;
    private PlaybackSelectionState _playbackSelections = new();
    private PlaybackSelectorKind _selectorKind;
    private Button? _selectorOpener;
    private Controls.DetailMoreAction? _selectorParentRow;
    private ItemDetail? _selectorPlaybackDetail;
    private int _trackChoiceRevision;

    // A series/season container's own files are never its episode's selector inventory
    // (TvItemDetailScreen.kt / TvItemDetailViewModel.kt's next-up variants).
    private ItemDetail? PlaybackDetail => _detail is { } detail
        ? detail.PlaysEpisodes
            ? _nextUpPlaybackDetail is { } episode && episode.ContentId == _playEpisode?.ContentId ? episode : null
            : detail
        : null;

    // The hero row's memory for this page (TVDetailActions.swift lastFocusedAction, Apple 067e6cee): null is Play.
    private DetailHeroAction? _heroAction;

    private Button? HeroButton(DetailHeroAction action) => action switch
    {
        DetailHeroAction.StartOver => StartOverButton,
        DetailHeroAction.Edition => EditionSelector,
        DetailHeroAction.Version => VersionSelector,
        DetailHeroAction.Audio => AudioSelector,
        DetailHeroAction.Subtitles => SubtitleSelector,
        DetailHeroAction.Watchlist => WatchlistButton,
        DetailHeroAction.More => MoreButton,
        DetailHeroAction.Trailer => _v2Trailer,
        _ => PlayButton,
    };

    private static readonly DetailHeroAction[] HeroActions =
    [
        DetailHeroAction.Play, DetailHeroAction.StartOver, DetailHeroAction.Edition, DetailHeroAction.Version,
        DetailHeroAction.Audio, DetailHeroAction.Subtitles, DetailHeroAction.Watchlist, DetailHeroAction.More, DetailHeroAction.Trailer,
    ];

    private DetailHeroAction? HeroActionOf(object? source)
    {
        foreach (var action in HeroActions)
        {
            if (HeroButton(action) is { } button && ReferenceEquals(source, button)) return action;
        }

        return null;
    }

    /// <summary>Where entering the hero row lands: the remembered action when it can take focus (DetailHeroFocus).</summary>
    private Button HeroEntry() => HeroButton(DetailHeroFocus.Entry(_heroAction,
        action => HeroButton(action) is { Visibility: Visibility.Visible, IsEnabled: true })) ?? PlayButton;

    private void OnEditionSelectorClick(object sender, RoutedEventArgs e) => OpenSelectorMenu(PlaybackSelectorKind.Edition, EditionSelector, "Edition");
    private void OnVersionSelectorClick(object sender, RoutedEventArgs e) => OpenSelectorMenu(PlaybackSelectorKind.Version, VersionSelector, "Version");
    private void OnAudioSelectorClick(object sender, RoutedEventArgs e) => OpenSelectorMenu(PlaybackSelectorKind.Audio, AudioSelector, "Audio");
    private void OnSubtitleSelectorClick(object sender, RoutedEventArgs e) => OpenSelectorMenu(PlaybackSelectorKind.Subtitles, SubtitleSelector, "Subtitles");

    private void OpenSelectorMenu(PlaybackSelectorKind kind, Button opener, string label, Controls.DetailMoreAction? parentRow = null)
    {
        if (SelectorMenu.IsOpen) return;
        if (PlaybackDetail is not { } detail)
        {
            if (parentRow is not null) ShowMoreMenu(parentRow);
            return;
        }
        var selection = _playbackSelections.For(detail);
        // Single-version and not-yet-loaded triggers remain focusable; only opening is gated.
        if (!PlaybackFormatting.SelectorIsInteractive(kind, detail, selection))
        {
            if (parentRow is not null) ShowMoreMenu(parentRow);
            return;
        }
        _selectorKind = kind;
        _selectorOpener = opener;
        _selectorPlaybackDetail = detail;
        PageScroller.IsEnabled = false;
        var options = PlaybackFormatting.SelectorOptions(kind, detail, selection);
        _selectorParentRow = parentRow;
        if (UsesLayoutV2) SelectorMenu.ShowV2(label, options, opener, drillIn: parentRow is not null);
        else SelectorMenu.Show(label, options, opener);
    }

    private async void OnPlaybackOptionChosen(PlaybackSelectorOption option)
    {
        if (_selectorPlaybackDetail is not { } detail || PlaybackDetail?.ContentId != detail.ContentId)
        {
            CloseSelectorMenu();
            return;
        }

        var kind = _selectorKind;
        var selection = _playbackSelections.Select(detail, kind, option);
        CloseSelectorMenu();
        ShowPlaybackSummary();
        // Edition and Version carry the file-specific picks (PlaybackSelectionState, Apple 417508d9) and never
        // write or delete durable preferences (TvPlaybackSelectorRow.kt / TvItemDetailViewModel.kt).
        if (kind is PlaybackSelectorKind.Edition or PlaybackSelectorKind.Version || Session.Client is not { } client
            || PlaybackFormatting.SelectDisplayVersion(detail, selection) is not { } version) return;

        var revision = ++_trackChoiceRevision;
        ActionStatus.Text = string.Empty;
        try
        {
            await client.Detail.SaveTrackChoiceAsync(detail, version, kind, option.TrackIndex);
        }
        catch (Exception ex)
        {
            Log.Error("Detail playback choice", ex);
            if (_active && revision == _trackChoiceRevision && ReferenceEquals(client, Session.Client))
            {
                ActionStatus.Text = "Couldn't save that playback choice. Try again.";
            }

            return;
        }

        // A series pick also changes other episodes' Auto context. Refresh the current target,
        // not necessarily the episode that was focused when the write began. Older writes and
        // A -> B -> A loads must never replace a newer choice or a newer target's inventory.
        if (!_active || revision != _trackChoiceRevision || !ReferenceEquals(client, Session.Client)
            || _detail is not { } owner || PlaybackTrackChoices.OwnerId(owner) != PlaybackTrackChoices.OwnerId(detail)) return;
        await RefreshPlaybackChoicesAsync(client.Detail, revision);
    }

    private async Task RefreshPlaybackChoicesAsync(DetailFeed feed, int revision)
    {
        if (_detail is not { } owner) return;
        var targetId = owner.PlaysEpisodes ? _playEpisode?.ContentId : owner.ContentId;
        if (targetId is null) return;
        var generation = ++_playbackLoadVersion;
        try
        {
            feed.Forget(targetId);
            var refreshed = await feed.GetAsync(targetId);
            if (!_active || revision != _trackChoiceRevision || generation != _playbackLoadVersion
                || _detail?.ContentId != owner.ContentId || !ReferenceEquals(feed, Session.Client?.Detail)
                || (owner.PlaysEpisodes && _playEpisode?.ContentId != targetId)) return;
            if (owner.PlaysEpisodes)
            {
                _nextUpPlaybackTargetId = targetId;
                _nextUpPlaybackDetail = refreshed;
                _nextUpPlaybackLoading = false;
            }
            else if (_detail is { } current)
            {
                // A concurrent watched/favorite write owns its flags; refresh only playback data.
                _detail = current with
                {
                    Versions = refreshed.Versions,
                    PlaybackVariants = refreshed.PlaybackVariants,
                    LastFileId = refreshed.LastFileId,
                    LastEditionKey = refreshed.LastEditionKey,
                    EffectiveSubtitleLanguage = refreshed.EffectiveSubtitleLanguage,
                    EffectiveSubtitleMode = refreshed.EffectiveSubtitleMode,
                    EffectiveShowForcedSubtitles = refreshed.EffectiveShowForcedSubtitles,
                    EffectiveSubtitleTrackSignature = refreshed.EffectiveSubtitleTrackSignature,
                };
            }

            ShowPlaybackSummary();
        }
        catch (Exception ex)
        {
            // Do not roll back a successful server write because its following read failed.
            Log.Error("Detail playback choice refresh", ex);
            if (_active && revision == _trackChoiceRevision && generation == _playbackLoadVersion)
            {
                _nextUpPlaybackLoading = false;
                ActionStatus.Text = "Saved, but couldn't refresh playback choices. Try again.";
                ShowPlaybackSummary();
            }
        }
    }

    private void CloseSelectorMenu() => HideSelectorMenu(restoreFocus: true);

    private void DismissSelectorMenu()
    {
        if (_selectorParentRow is not { } parentRow)
        {
            CloseSelectorMenu();
            return;
        }

        // TVActionPopoverMenu.swift pops the submenu and restores the row that opened it.
        HideSelectorMenu(restoreFocus: false);
        ShowMoreMenu(parentRow);
    }

    private void HideSelectorMenu(bool restoreFocus)
    {
        var opener = _selectorOpener;
        SelectorMenu.Hide();
        _selectorOpener = null;
        _selectorParentRow = null;
        _selectorPlaybackDetail = null;
        PageScroller.IsEnabled = !MorePopover.IsOpen;
        if (restoreFocus && opener is not null)
        {
            FocusRetry.Until(Actions, () => !_active || SelectorMenu.IsOpen || FocusAction(opener));
        }
    }

    private bool FocusAction(Control target, FocusState state = FocusState.Programmatic)
    {
        var previous = _actionEntryTarget;
        _actionEntryTarget = target;
        try
        {
            return target.Focus(state);
        }
        finally
        {
            _actionEntryTarget = previous;
        }
    }

    private void ShowSelectorDescriptions(PlaybackSummaryValues values)
    {
        string? editionValue = null;
        var versionValue = values.Version;
        var versionChoice = false;
        if (PlaybackDetail is { } detail)
        {
            // TVPlaybackSelectorRow.swift isVersionDisabled (owner, 2026-11-17; silo-android #906): Version stays in the
            // row but is disabled, dimmed and skipped by focus without two files inside the edition. A series uses
            // its Play episode; until that loads there is nothing to choose either.
            versionChoice = PlaybackFormatting.SelectorIsInteractive(PlaybackSelectorKind.Version, detail, _playbackSelections.For(detail));
            var selection = _playbackSelections.For(detail);
            var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
            var editions = PlaybackEditions.For(detail.Versions, detail.PlaybackVariants);
            // TvPlaybackSelectorRow.kt: two or more edition keys and a resolved playable file show
            // Edition. A series/season uses its identity-checked Play episode, never the container.
            // Version keeps its Auto value: Auto picks inside the edition.
            if (version is not null && PlaybackEditions.HasChoices(editions))
                editionValue = PlaybackEditions.Current(editions, version)?.Label;
        }

        EditionSelector.Visibility = UsesLayoutV2 || editionValue is null ? Visibility.Collapsed : Visibility.Visible;
        if (!versionChoice && SelectorMenu.IsOpen && _selectorOpener == VersionSelector) CloseSelectorMenu();
        if (!versionChoice && VersionSelector.FocusState != FocusState.Unfocused) FocusAction(AudioSelector, FocusState.Keyboard);
        VersionSelector.IsEnabled = versionChoice;
        AutomationProperties.SetName(EditionSelector, SelectorDescription("Edition", editionValue));
        AutomationProperties.SetName(VersionSelector, SelectorDescription("Version", versionValue));
        AutomationProperties.SetName(AudioSelector, SelectorDescription("Audio", values.Audio));
        AutomationProperties.SetName(SubtitleSelector, SelectorDescription("Subtitles", values.Subtitles));
    }

    private static string SelectorDescription(string label, string? value) =>
        string.IsNullOrWhiteSpace(value) ? label : label + ", " + value;
}
