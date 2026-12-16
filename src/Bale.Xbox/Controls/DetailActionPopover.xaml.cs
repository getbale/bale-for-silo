using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.System;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Controls;

public enum DetailMoreAction
{
    ShowSeriesInfo,
    ToggleFavorite,
    ToggleWatched,
    ToggleSeasonWatched,
    GoToSeason,
    GoToSeries,
    Quality,
    Audio,
    Subtitles,
    Edition,
}

public sealed record DetailMoreState(
    bool ShowSeriesInfo,
    bool IsFavorite,
    string WatchedLabel,
    bool ShowSeasonWatched,
    string SeasonWatchedLabel,
    bool ShowGoToSeason,
    string GoToSeasonLabel,
    bool ShowGoToSeries);

/// <summary>
/// Side-anchored More actions popover for DetailPage, matching tvOS TVActionPopoverMenu
/// (TVActionPopoverMenu.swift:35-503): 280 epx wide beside the More button, no dark scrim,
/// focus entry on first action, Up/Down stop at ends, Back-on-release or outside tap dismisses.
/// </summary>
public sealed partial class DetailActionPopover : UserControl
{

    public DetailActionPopover()
    {
        InitializeComponent();
        V2Menu.Dismissed += () => Dismiss();
        Unloaded += (_, _) => Hide();
    }

    public bool IsOpen => V2Menu.IsOpen;
    public event Action<DetailMoreAction>? ActionSelected;
    public event Action? Dismissed;

    public void Hide()
    {
        V2Menu.Hide();
        IsHitTestVisible = false;
    }

    public bool Dismiss()
    {
        if (!IsOpen) return false;
        Hide();
        Dismissed?.Invoke();
        return true;
    }

    internal XamlFocusRouter.Binding RouterZone() => V2Menu.RouterZone("more");

    private void Select(DetailMoreAction action)
    {
        if (!IsOpen) return;
        Hide();
        ActionSelected?.Invoke(action);
    }

    internal void ShowV2(DetailMoreState state, Button anchor,
        IReadOnlyList<(DetailMoreAction Action, string Label, string? Value)> playbackActions, DetailMoreAction? preferred)
    {
        Hide();
        var actions = new List<(DetailMoreAction Action, OverlayMenuRow Row)>();
        foreach (var (action, label, value) in playbackActions) Add(action, label, value, drillIn: true);
        if (state.ShowSeriesInfo) Add(DetailMoreAction.ShowSeriesInfo, "Show Series Info");
        Add(DetailMoreAction.ToggleFavorite, state.IsFavorite ? "Remove from Favorites" : "Add to Favorites");
        Add(DetailMoreAction.ToggleWatched, state.WatchedLabel);
        if (state.ShowSeasonWatched) Add(DetailMoreAction.ToggleSeasonWatched, state.SeasonWatchedLabel);
        if (state.ShowGoToSeason) Add(DetailMoreAction.GoToSeason, state.GoToSeasonLabel);
        if (state.ShowGoToSeries) Add(DetailMoreAction.GoToSeries, "Go to Series");

        IsHitTestVisible = true;
#if DEBUG_SERVER
        V2Menu.UseRust = DebugRustDetail.Enabled;
#endif
        V2Menu.Show("More", actions.Select(entry => entry.Row).ToArray(),
            () => anchor.TransformToVisual(V2Menu).TransformBounds(new Rect(0, 0, anchor.ActualWidth, anchor.ActualHeight)),
            initialRow: actions.FindIndex(entry => entry.Action == preferred), dividerBefore: playbackActions.Count);

        void Add(DetailMoreAction action, string label, string? value = null, bool drillIn = false) =>
            actions.Add((action, new OverlayMenuRow(label, () => Select(action), value, DrillIn: drillIn)));
    }


}
