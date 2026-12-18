using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Hosting;

namespace Bale.Xbox;

/// <summary>
/// Settings drawn by native/bale-ui in Host: the title, the categories, the rows, the description, the choice panels and
/// the accent chooser. This page keeps every setting, the actions and focus memory (<see cref="_returnTarget"/>); Rust
/// moves focus inside the page and tells the page where focus went and which row or option was chosen. A failed open
/// shows the error state (RustPageFailure, behavior-spec ST-6). The dialogs and sub-pages stay the page's.
/// </summary>
public sealed partial class SettingsPage
{
    private RustPageFailure _failure = null!;
    private ContainerVisual? _rustContainer;
    private RustUi? _rust;
    private bool _rustEventsAttached;
    // SyncRust came before the page had a size: the first SizeChanged opens the page.
    private bool _rustWaitingForSize;
    // The open Rust choice panel's options and what a choice does.
    private (SettingsPickerModel Model, Action<string> Chosen)? _rustChoice;
    // The last settings list sent (navlog "focus" only traces a changed one).
    private string? _rustSettingsSent;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private void InitRust()
    {
        _failure = new RustPageFailure(Root, Host, RestoreFocus);
        Host.Title = SettingsTextV2.Title;
        Host.SizeChanged += (_, e) =>
        {
            TraceFocus($"send resize {e.NewSize.Width:0}x{e.NewSize.Height:0}");
            _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        };
        Host.KeyDown += OnRustKey;
        Host.KeyUp += (_, e) =>
        {
            if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
        };
        Host.GotFocus += (_, _) =>
        {
            TraceFocus("send host focused");
            _rust?.SetFocused(true);
        };
        Host.LostFocus += (_, _) =>
        {
            TraceFocus("send host unfocused");
            _rust?.SetFocused(false);
        };
    }

    /// <summary>A choice row's panel: the options, the subtitle look each one previews when <paramref name="look"/> is given.</summary>
    private bool OpenRustChoice(SettingsPickerModel model, Action<string> chosen, Func<string, SubtitleAppearance>? look)
    {
        if (_rust is not { } rust || model.Options.Count == 0) return false;
        _rustChoice = (model, chosen);
        rust.OpenChoice(RustSettingsRows.ChoiceJson(model, SettingsTextV2.ChoiceHint, SettingsTextV2.Sample, look));
        FocusHost();
        return true;
    }

    /// <summary>The accent chooser: it takes the list's place; a choice comes back as an event.</summary>
    private bool OpenRustAccent()
    {
        if (_rust is not { } rust) return false;
        rust.OpenAccent(RustSettingsRows.AccentJson(ProfileAccent.Override, ProfileAccent.Server, SettingsTextV2.Accent, SettingsTextV2.ServerAccentHint,
            SettingsTextV2.Custom, SettingsTextV2.CustomAccent, SettingsTextV2.CustomAccentHint));
        FocusHost();
        return true;
    }

    /// <summary>Back on the choice panel: it closes with nothing changed.</summary>
    private bool CloseRustChoice()
    {
        if (_rustChoice is null) return false;
        _rustChoice = null;
        _rustSettingsSent = null;
        _rust?.CloseChoice();
        _sheet = null;
        _subtitlePicker = null;
        _sheetRow = null;
        return true;
    }

    private void FocusHost() =>
        FocusRetry.Until(this, () => !OwnsSettings || (Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused));

    /// <summary>Opens the Rust page once the page has a size, then sends the lines.</summary>
    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!_active || _failure.IsShown || _rust is not null) return;
        if (Root.ActualWidth < 1 || Root.ActualHeight < 1)
        {
            // Called before layout: open on the first real size, then take focus into Rust.
            if (!_rustWaitingForSize)
            {
                _rustWaitingForSize = true;
                Root.SizeChanged += OnRustFirstSize;
            }
            return;
        }
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        var container = _rustContainer;
        _rust = RustPageFailure.Open(() => RustUi.OpenSettings(compositor, container, (float)Root.ActualWidth,
            (float)Root.ActualHeight, PixelScale, OnRustEvent));
        if (_rust is null)
        {
            CloseRust();
            _failure.Show();
            return;
        }
        ElementCompositionPreview.SetElementChildVisual(Host, _rustContainer);
        _rust.SetFocused(Host.FocusState != FocusState.Unfocused);
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        _rustEventsAttached = true;
        SendRust();
    }

    private void OnRustFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnRustFirstSize;
        _rustWaitingForSize = false;
        if (_active) RestoreFocus();
    }

    private void CloseRust()
    {
        _rustChoice = null;
        _rustSettingsSent = null;
        if (_rustEventsAttached)
        {
            Application.Current.Suspending -= OnRustSuspending;
            Application.Current.Resuming -= OnRustResuming;
            _rustEventsAttached = false;
        }
        ElementCompositionPreview.SetElementChildVisual(Host, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        Host.Clear();
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The categories and their visible lines as they are now.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var categories = new List<RustSettingsRows.Category>();
        foreach (var category in Enum.GetValues<CategoryV2>())
        {
            var lines = new List<RustSettingsRows.Line>();
            foreach (var line in _linesV2[category])
            {
                if (line.Row is { } row)
                {
                    if (!row.Visible) continue;
                    var locked = row.LockReason;
                    lines.Add(RustSettingsRows.Line.Row(row.Label, row.Value, row.Kind == RowKindV2.Panel,
                        row.Kind == RowKindV2.Destructive, locked is not null, locked ?? row.Description));
                }
                else if (line.Header is { } header)
                {
                    if (line.HeaderShown?.Invoke() ?? true) lines.Add(RustSettingsRows.Line.Header(header));
                }
                else if (line.Result is { } result)
                {
                    var (text, shown) = result();
                    if (shown && !string.IsNullOrEmpty(text)) lines.Add(RustSettingsRows.Line.Result(text));
                }
                else if (line.Sample) lines.Add(RustSettingsRows.Line.Sample(SettingsTextV2.Sample, _sampleLookV2));
            }
            categories.Add(new(CategoryLabelV2(category), lines));
        }
        var json = RustSettingsRows.Json(SettingsTextV2.Title, categories);
        // navlog "focus": a settings list Rust gets (only when it changed: Rust ignores the same list).
        if (json != _rustSettingsSent) TraceFocus("send settings");
        _rustSettingsSent = json;
        rust.SetSettings(json);
        // A row that went away moves Rust's focus by index; put it back on the row the page means.
        if (Host.FocusState != FocusState.Unfocused && RustPlace(_returnTarget) is { } place)
        {
            TraceFocus($"send focus {(CategoryV2)place.Category}/{place.Row} (settings sent)");
            rust.FocusSettings(place.Category, place.Row);
        }
    }

    /// <summary>A category's or a visible row's place in the Rust page.</summary>
    private (int Category, int Row)? RustPlace(object? target)
    {
        if (target is CategoryV2 category) return ((int)category, -1);
        if (RowOf(target) is not { } row || CategoryOf(row) is not { } owner) return null;
        var index = Array.IndexOf(VisibleRowsIn(owner), row);
        return index < 0 ? null : ((int)owner, index);
    }

    /// <summary>
    /// Focus on <paramref name="target"/> (a category, a row or its source control): it becomes the return target, and
    /// Rust focuses it once the page is open. A row that doesn't show gives its place to the shown category.
    /// </summary>
    private void FocusTarget(object target)
    {
        if (RowOf(target) is { } row) target = row.Visible ? row : _categoryV2;
        if (RustPlace(target) is { } place && (CategoryV2)place.Category != _categoryV2) SelectCategoryV2((CategoryV2)place.Category);
        _returnTarget = target;
        if (_rust is not { IsOpen: true } rust || RustPlace(target) is not { } at) return;
        TraceFocus($"send focus {(CategoryV2)at.Category}/{at.Row} (focus target)");
        rust.FocusSettings(at.Category, at.Row);
        FocusHost();
    }

    /// <summary>navlog "focus": the return target Settings has now and why (pending sub-page row, Rust open or not).</summary>
    [System.Diagnostics.Conditional("DEBUG_SERVER")]
    private void TraceFocus(string why)
    {
#if DEBUG_SERVER
        string Name(object? target) => target switch
        {
            null => "none",
            CategoryV2 category => category.ToString(),
            _ when RowOf(target) is { } row => row.Label,
            _ => target.GetType().Name,
        };
        var place = RustPlace(_returnTarget);
        DebugServer.RecordFocus($"Settings {why}: return={Name(_returnTarget)} place={(place is { } p ? $"{(CategoryV2)p.Category}/{p.Row}" : "none")} "
            + $"pending={Name(_subPageReturn)} category={_categoryV2} rust={(_rust is null ? "none" : _rust.IsOpen ? "open" : "closed")}");
#endif
    }

    /// <summary>BackV2's way while the Rust page has focus: a row goes to its category, a category leaves the page.</summary>
    private bool BackRust()
    {
        if (_rust is not { } rust || Host.FocusState == FocusState.Unfocused) return false;
        var reply = rust.Key(VirtualKey.Escape, down: true, repeat: false);
        rust.Key(VirtualKey.Escape, down: false, repeat: false);
        if (reply == RustUi.KeyReply.LeaveBack && Frame.CanGoBack) Frame.GoBack();
        return true;
    }

    private void OnRustKey(object sender, Windows.UI.Xaml.Input.KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                // Up from the first category: the back bar (TB-9).
                BackBar.FocusFrom(Host);
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                if (Frame.CanGoBack) Frame.GoBack();
                e.Handled = true;
                break;
        }
    }

    private void OnRustEvent(RustUi.SettingsEventKind kind, int first, int second, string text)
    {
        if (!OwnsSettings || _rust is null) return;
        switch (kind)
        {
            case RustUi.SettingsEventKind.Chosen:
                if (_rustChoice is { } open && first >= 0 && first < open.Model.Options.Count)
                {
                    _rustChoice = null;
                    open.Chosen(open.Model.Options[first].Id);
                }
                return;
            case RustUi.SettingsEventKind.ChoiceClosed:
                CloseRustChoice();
                return;
            case RustUi.SettingsEventKind.ChoiceFocus:
            case RustUi.SettingsEventKind.AccentFocus:
                Host.FocusChanged(-1, text);
                return;
            case RustUi.SettingsEventKind.AccentChosen:
                // Server (0) clears the override; then the presets in order. The page repaints when the accent changes.
                if (first == 0) SaveAccentV2(null);
                else if (first - 1 < Bale.Core.Layout.SettingsAccent.Presets.Count)
                    SaveAccentV2(Bale.Core.Layout.SettingsAccent.Presets[first - 1]);
                return;
            case RustUi.SettingsEventKind.AccentCustom:
                if (first >= 0 && first < Bale.Core.Layout.SettingsAccent.Custom.Count)
                    SaveAccentV2(Bale.Core.Layout.SettingsAccent.Custom[first]);
                return;
            case RustUi.SettingsEventKind.AccentClosed:
                return;
        }
        if (first < 0 || first >= _linesV2.Count) return;
        var category = (CategoryV2)first;
        switch (kind)
        {
            case RustUi.SettingsEventKind.CategoryFocus:
                TraceFocus($"rust category {category}");
                // A page opened again starts on its first category and says so after the return was already asked
                // for: that report must not replace a sub-page's row as the return target.
                if (_subPageReturn is not null) break;
                SelectCategoryV2(category);
                Host.FocusChanged(-1, text);
                break;
            case RustUi.SettingsEventKind.RowFocus:
                if (VisibleRowsIn(category) is var rows && second >= 0 && second < rows.Length)
                {
                    if (category != _categoryV2) SelectCategoryV2(category);
                    _returnTarget = rows[second];
                    SubPageRowFocused(rows[second]);
                    TraceFocus($"rust row {category}/{second}");
                }
                Host.FocusChanged(-1, text);
                break;
            case RustUi.SettingsEventKind.Select:
                if (VisibleRowsIn(category) is var chosen && second >= 0 && second < chosen.Length)
                {
                    _returnTarget = chosen[second];
                    chosen[second].Select();
                }
                break;
        }
    }
}
