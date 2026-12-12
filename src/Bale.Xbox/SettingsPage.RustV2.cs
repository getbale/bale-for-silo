#if DEBUG_SERVER
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Hosting;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// The debug switch `rust-settings` (DebugRustSettings): native/bale-ui draws the title, the categories and the rows in
/// a host over the page; the XAML frame stays built, invisible, so that every setting, panel and sub-page works as
/// before (a panel anchors on its hidden row, which follows Rust's scroll). Focus on a category or a row button goes to
/// Rust (<see cref="FocusRust"/>); Rust tells the page where focus went and which row was chosen.
/// </summary>
public sealed partial class SettingsPage
{
    private RustGridHost? _rustHost;
    private ContainerVisual? _rustContainer;
    private DebugRustUi? _rust;
    // The open Rust choice panel's options and what a choice does.
    private (Bale.Core.Settings.SettingsPickerModel Model, Action<string> Chosen)? _rustChoice;

    private bool OpenRustChoice(Bale.Core.Settings.SettingsPickerModel model, Action<string> chosen,
        Func<string, SubtitleAppearance>? look)
    {
        if (_rust is not { } rust || _rustHost is not { } host || model.Options.Count == 0) return false;
        _rustChoice = (model, chosen);
        rust.OpenChoice(RustSettingsRows.ChoiceJson(model, SettingsTextV2.ChoiceHint, SettingsTextV2.Sample, look));
        FocusRetry.Until(this, () => !OwnsSettings || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    /// <summary>The accent chooser in Rust (slice 4): it takes the list's place; a choice comes back as an event.</summary>
    private bool OpenRustAccent()
    {
        if (_rust is not { } rust || _rustHost is not { } host) return false;
        rust.OpenAccent(RustSettingsRows.AccentJson(ProfileAccent.Override, ProfileAccent.Server, SettingsTextV2.Accent, SettingsTextV2.ServerAccentHint,
            SettingsTextV2.Custom, SettingsTextV2.CustomAccent, SettingsTextV2.CustomAccentHint));
        FocusRetry.Until(this, () => !OwnsSettings || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    /// <summary>The host's Back: the Rust choice panel closes with nothing changed, as OnBack closes the XAML one.</summary>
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

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    private FrameworkElement? FrameV2 => _contentV2?.Parent as FrameworkElement;

    /// <summary>Opens or closes the Rust page as the switch is now; before focus is restored.</summary>
    private string? _rustSettingsSent;

    private void SyncRust()
    {
        if (_rust is { IsOpen: false }) CloseRust();
        if (!DebugRustSettings.Enabled || !_active)
        {
            CloseRust();
            return;
        }
        if (_rust is not null) return;
        if (_rustHost is null)
        {
            _rustHost = new RustGridHost
            {
                HorizontalAlignment = HorizontalAlignment.Stretch,
                VerticalAlignment = VerticalAlignment.Stretch,
                IsTabStop = true,
                UseSystemFocusVisuals = false,
                XYFocusKeyboardNavigation = Windows.UI.Xaml.Input.XYFocusKeyboardNavigationMode.Disabled,
                Title = SettingsTextV2.Title,
            };
            _rustHost.SizeChanged += (_, e) =>
            {
                TraceFocus($"send resize {e.NewSize.Width:0}x{e.NewSize.Height:0}");
                _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
            };
            _rustHost.KeyDown += OnRustKey;
            _rustHost.KeyUp += (_, e) =>
            {
                if (_rust?.Key(e.OriginalKey, down: false, repeat: false) == DebugRustUi.KeyReply.Handled) e.Handled = true;
            };
            _rustHost.GotFocus += (_, _) =>
            {
                TraceFocus("send host focused");
                _rust?.SetFocused(true);
            };
            _rustHost.LostFocus += (_, _) =>
            {
                TraceFocus("send host unfocused");
                _rust?.SetFocused(false);
            };
            // Over the frame, under the panels and dialogs.
            Root.Children.Insert(Root.Children.IndexOf(FrameV2) + 1, _rustHost);
        }
        _rustHost.Visibility = Visibility.Visible;
        var compositor = Window.Current.Compositor;
        _rustContainer = compositor.CreateContainerVisual();
        _rust = DebugRustUi.OpenSettings(compositor, _rustContainer, (float)Root.ActualWidth, (float)Root.ActualHeight, PixelScale,
            OnRustEvent);
        if (_rust is null)
        {
            CloseRust();
            return;
        }
        ElementCompositionPreview.SetElementChildVisual(_rustHost, _rustContainer);
        if (FrameV2 is { } frame)
        {
            frame.Opacity = 0;
            frame.IsHitTestVisible = false;
        }
        _rust.SetFocused(_rustHost.FocusState != FocusState.Unfocused);
        Application.Current.Suspending += OnRustSuspending;
        Application.Current.Resuming += OnRustResuming;
        SendRust();
    }

    private void CloseRust()
    {
        if (_rustHost is null) return;
        _rustChoice = null;
        _rustSettingsSent = null;
        Application.Current.Suspending -= OnRustSuspending;
        Application.Current.Resuming -= OnRustResuming;
        ElementCompositionPreview.SetElementChildVisual(_rustHost, null);
        _rust?.Dispose();
        _rust = null;
        _rustContainer?.Dispose();
        _rustContainer = null;
        _rustHost.Clear();
        _rustHost.Visibility = Visibility.Collapsed;
        if (FrameV2 is { } frame)
        {
            frame.Opacity = 1;
            frame.IsHitTestVisible = true;
        }
    }

    private void OnRustSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnRustResuming(object? sender, object e) => _rust?.Resume();

    /// <summary>The categories and their visible lines, as the panes show them now.</summary>
    private void SendRust()
    {
        if (_rust is not { } rust) return;
        var categories = new List<RustSettingsRows.Category>();
        foreach (var category in Enum.GetValues<CategoryV2>())
        {
            var lines = new List<RustSettingsRows.Line>();
            foreach (var child in _panesV2[category].Children)
            {
                if (child is not FrameworkElement { Visibility: Visibility.Visible }) continue;
                switch (child)
                {
                    case Button button when _rowsV2.TryGetValue(button, out var row):
                        var locked = row.LockReason?.Invoke();
                        lines.Add(RustSettingsRows.Line.Row(row.Label.Text, row.Value.Text, row.Chevron is not null,
                            row.Kind == RowKindV2.Destructive, locked is not null, locked ?? row.Description));
                        break;
                    case TextBlock header when _headersV2.Contains(header):
                        lines.Add(RustSettingsRows.Line.Header(header.Text));
                        break;
                    case TextBlock result when !string.IsNullOrEmpty(result.Text):
                        lines.Add(RustSettingsRows.Line.Result(result.Text));
                        break;
                    case Border:
                        lines.Add(RustSettingsRows.Line.Sample(SettingsTextV2.Sample, _sampleLookV2));
                        break;
                }
            }
            categories.Add(new(_categoriesV2[category].Label.Text, lines));
        }
        var json = RustSettingsRows.Json(SettingsTextV2.Title, categories);
        // navlog "focus": a settings list Rust gets (only when it changed: Rust ignores the same list).
        if (json != _rustSettingsSent) TraceFocus("send settings");
        _rustSettingsSent = json;
        rust.SetSettings(json);
        // A row that went away moves Rust's focus by index; put it back on the row the page means.
        if (_rustHost?.FocusState != FocusState.Unfocused && _returnTarget is { } target && RustPlace(target) is { } place)
        {
            TraceFocus($"send focus {(CategoryV2)place.Category}/{place.Row} (settings sent)");
            rust.FocusSettings(place.Category, place.Row);
        }
    }

    /// <summary>A category button's or a visible row button's place in the Rust page.</summary>
    private (int Category, int Row)? RustPlace(Control target)
    {
        foreach (var (category, entry) in _categoriesV2)
            if (ReferenceEquals(entry.Button, target)) return ((int)category, -1);
        if (target is not Button button || !_rowsV2.ContainsKey(button)) return null;
        foreach (var (category, pane) in _panesV2)
        {
            if (!pane.Children.Contains(button)) continue;
            var index = Array.IndexOf(VisibleRowsIn(category), button);
            return index < 0 ? null : ((int)category, index);
        }
        return null;
    }

    /// <summary>A hidden XAML frame button got focus while the Rust page is open: focus moves to the host, nothing changes.</summary>
    private bool RustHoldsHiddenFocus(Control button)
    {
        if (_rust is not { IsOpen: true } || _rustHost is not { } host) return false;
        TraceFocus($"xaml focus on hidden {AutomationProperties.GetName(button)} moved to rust");
        FocusRetry.Until(this, () => !OwnsSettings || host.Focus(FocusState.Programmatic) || host.FocusState != FocusState.Unfocused);
        return true;
    }

    /// <summary>OnGettingFocus while the Rust page is open: XAML focus never lands on the hidden XAML frame (its first
    /// category button took it after a sub-page closed, and its GotFocus made that category the return target). It
    /// goes to the Rust host instead, where Rust keeps its own place.</summary>
    private bool HoldRustFocus(GettingFocusEventArgs e)
    {
        if (_rust is not { IsOpen: true } || _rustHost is not { } host || FrameV2 is not { } frame
            || e.NewFocusedElement is not DependencyObject target || !SettingsInput.IsWithin(target, frame)) return false;
        TraceFocus($"xaml focus to {(target as Control)?.Name ?? target.GetType().Name} held on rust");
        if (!e.TrySetNewFocusedElement(host)) e.Cancel = true;
        return true;
    }

    /// <summary>FocusTarget's way while the Rust page is open: true when Rust took focus on <paramref name="target"/>.</summary>
    private bool FocusRust(Control target)
    {
        if (_rust is not { IsOpen: true } rust || _rustHost is not { } host || RustPlace(target) is not { } place) return false;
        if ((CategoryV2)place.Category != _categoryV2) SelectCategoryV2((CategoryV2)place.Category);
        _returnTarget = target;
        if (place.Row >= 0) _rememberedV2[(CategoryV2)place.Category] = (Button)target;
        TraceFocus($"send focus {(CategoryV2)place.Category}/{place.Row} (focus target)");
        rust.FocusSettings(place.Category, place.Row);
        RevealHidden(target);
        FocusRetry.Until(this, () => !OwnsSettings || (host.Focus(FocusState.Programmatic) && host.FocusState != FocusState.Unfocused));
        return true;
    }

    /// <summary>navlog "focus": the return target Settings has now and why (pending sub-page row, Rust open or not).</summary>
    private void TraceFocus(string why)
    {
        static string Name(Control? control) => control switch
        {
            null => "none",
            SettingsValueRow value => "source:" + value.Label,
            Button button when button.Content is string text => text,
            _ => control.GetType().Name + (string.IsNullOrEmpty(control.Name) ? "" : "#" + control.Name),
        };
        var place = _returnTarget is { } target && _sourceRows.TryGetValue(target, out var v2) ? RustPlace(v2.Button)
            : _returnTarget is { } t ? RustPlace(t) : null;
        DebugServer.RecordFocus($"Settings {why}: return={Name(_returnTarget)} place={(place is { } p ? $"{(CategoryV2)p.Category}/{p.Row}" : "none")} "
            + $"pending={Name(_subPageReturn)} category={_categoryV2} rust={(_rust is null ? "none" : _rust.IsOpen ? "open" : "closed")}");
    }

    /// <summary>The hidden list follows Rust's (the same pivot rule), so that a panel anchors on its row where Rust shows it.</summary>
    private void RevealHidden(Control target)
    {
        if (_scrollV2 is { } scroller && target is Button button && _rowsV2.ContainsKey(button))
            SettingsScroll.Reveal(scroller, _panesV2[_categoryV2], button, animate: false);
    }

    /// <summary>BackV2's way while the Rust page has focus: a row goes to its category, a category leaves the page.</summary>
    private bool BackRust()
    {
        if (_rust is not { } rust || _rustHost?.FocusState is null or FocusState.Unfocused) return false;
        var reply = rust.Key(VirtualKey.Escape, down: true, repeat: false);
        rust.Key(VirtualKey.Escape, down: false, repeat: false);
        if (reply == DebugRustUi.KeyReply.LeaveBack && Frame.CanGoBack) Frame.GoBack();
        return true;
    }

    private void OnRustKey(object sender, Windows.UI.Xaml.Input.KeyRoutedEventArgs e)
    {
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case DebugRustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveUp:
                // Up from the first category: the back bar (TB-9), as MoveFocusV2.
                BackBar.FocusFrom(_rustHost!);
                e.Handled = true;
                break;
            case DebugRustUi.KeyReply.LeaveBack:
                if (Frame.CanGoBack) Frame.GoBack();
                e.Handled = true;
                break;
        }
    }

    private void OnRustEvent(DebugRustUi.SettingsEventKind kind, int first, int second, string text)
    {
        if (!OwnsSettings || _rust is null) return;
        switch (kind)
        {
            case DebugRustUi.SettingsEventKind.Chosen:
                if (_rustChoice is { } open && first >= 0 && first < open.Model.Options.Count)
                {
                    _rustChoice = null;
                    open.Chosen(open.Model.Options[first].Id);
                }
                return;
            case DebugRustUi.SettingsEventKind.ChoiceClosed:
                CloseRustChoice();
                return;
            case DebugRustUi.SettingsEventKind.ChoiceFocus:
            case DebugRustUi.SettingsEventKind.AccentFocus:
                _rustHost?.FocusChanged(-1, text);
                return;
            case DebugRustUi.SettingsEventKind.AccentChosen:
                // Server (0) clears the override; then the presets in order. The page repaints when the accent changes.
                if (first == 0) SaveAccentV2(null);
                else if (first - 1 < Bale.Core.Layout.SettingsAccent.Presets.Count)
                    SaveAccentV2(Bale.Core.Layout.SettingsAccent.Presets[first - 1]);
                return;
            case DebugRustUi.SettingsEventKind.AccentCustom:
                if (first >= 0 && first < Bale.Core.Layout.SettingsAccent.Custom.Count)
                    SaveAccentV2(Bale.Core.Layout.SettingsAccent.Custom[first]);
                return;
            case DebugRustUi.SettingsEventKind.AccentClosed:
                return;
        }
        if (first < 0 || first >= _categoriesV2.Count) return;
        var category = (CategoryV2)first;
        switch (kind)
        {
            case DebugRustUi.SettingsEventKind.CategoryFocus:
                TraceFocus($"rust category {category}");
                // A page opened again starts on its first category and says so after the return was already asked
                // for: that report must not replace a sub-page's row as the return target.
                if (_subPageReturn is not null) break;
                SelectCategoryV2(category);
                _rustHost?.FocusChanged(-1, text);
                break;
            case DebugRustUi.SettingsEventKind.RowFocus:
                if (VisibleRowsIn(category) is var rows && second >= 0 && second < rows.Length)
                {
                    if (category != _categoryV2) SelectCategoryV2(category);
                    _returnTarget = _rememberedV2[category] = rows[second];
                    RevealHidden(rows[second]);
                    SubPageRowFocused(rows[second]);
                    TraceFocus($"rust row {category}/{second}");
                }
                _rustHost?.FocusChanged(-1, text);
                break;
            case DebugRustUi.SettingsEventKind.Select:
                if (VisibleRowsIn(category) is var chosen && second >= 0 && second < chosen.Length
                    && _selectV2.TryGetValue(chosen[second], out var select))
                {
                    _returnTarget = _rememberedV2[category] = chosen[second];
                    select();
                }
                break;
        }
    }
}
#endif
