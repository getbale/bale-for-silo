using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Automation.Peers;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The Rust shell (`rust-shell` stats), retiring the XAML bar, step 2: the bar's keys and focus run in bale_core's shell model
/// (shell_model.rs). While focus is in the bar, XAML focus sits on one invisible host, RustShellFocus, across the bar;
/// its keys go to the model, and C# acts on what comes back: opening and closing the existing menus, painting the
/// focused row, going to a tab, invoking a row. The XAML tabs, avatar and menu rows stay as they are but take no focus.
/// Every way into the bar (Up from a page, FocusSelectedTab, Back to Home or to a menu's anchor, a page's return to the
/// avatar) goes through <see cref="EnterShell"/>; every way out through the model's page focus or <see cref="ClosePanels"/>.
/// </summary>
public sealed partial class ShellPage
{
    private RustShellModel? _shellModel;
    private ShellFocusHost? _shellHost;
    private readonly DispatcherTimer _shellDwell = new();
    private bool _shellMoving;
    private bool _shellActing;
    private Button? _shellRow;
    private readonly Dictionary<Button, Action<bool>> _profilePaint = [];

    /// <summary>The bar's keys and focus are Rust's now.</summary>
    internal bool RustShellKeys => _shellModel is not null && _shellHost is not null && RustShellOn;

    /// <summary>App's key routing and the focus routers leave keys on the host to it.</summary>
    internal bool RustShellOwnsKeys(object? source) => RustShellKeys && ReferenceEquals(source, _shellHost);

    private static byte TabKindOf(TabView tab) =>
        tab is { LibraryTab.Libraries.Count: > 0 } ? (byte)1 : tab.Page == "foryou" ? (byte)2 : (byte)0;

    /// <summary>SyncRustBar: the model and its focus host made once the bar is laid out; the XAML bar takes no focus.</summary>
    private void EnsureRustKeys()
    {
        if (!RustShellOn || _tabs.Count == 0) return;
        var kinds = _tabs.Select(TabKindOf).ToArray();
        if (_shellModel is null)
        {
            _shellModel = new RustShellModel(kinds);
            _shellHost = new ShellFocusHost
            {
                Name = "RustShellFocus",
                IsTabStop = true,
                UseSystemFocusVisuals = false,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                VerticalAlignment = VerticalAlignment.Stretch,
            };
            AutomationProperties.SetName(_shellHost, "Top bar");
            Grid.SetColumnSpan(_shellHost, Math.Max(1, TopBar.ColumnDefinitions.Count));
            TopBar.Children.Add(_shellHost);
            _shellHost.KeyDown += OnShellKey;
            _shellHost.GotFocus += OnShellHostFocus;
            _shellHost.LostFocus += OnShellHostBlur;
            _shellDwell.Tick += (_, _) =>
            {
                _shellDwell.Stop();
                if (_shellModel is { } model) Act(model.Tick(), "dwell");
            };
            Log.Info("Rust shell keys on");
        }
        else _shellModel.SetTabs(kinds);
        foreach (var tab in _tabs)
            if (ButtonFor(tab) is { } button) button.IsTabStop = false;
        AvatarButton.IsTabStop = false;
        foreach (var (row, _, _) in RustMenuRows) row.IsTabStop = false;
        foreach (var row in ForYouPanel.Rows) row.IsTabStop = false;
    }

    private int AnchorIndex(TabView? tab) => tab is null ? -1 : _tabs.IndexOf(tab);

    private int CurrentAnchor => Math.Max(0, AnchorIndex(CurrentTab));

    /// <summary>Focus into the bar: `anchor` a tab index or −1 the avatar; `quiet` for a closed menu's anchor.</summary>
    private bool EnterShell(int anchor, bool quiet, string why)
    {
        if (!RustShellKeys) return false;
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("focus", $"shell enter {(anchor < 0 ? "avatar" : $"tab{anchor}")}{(quiet ? " quiet" : string.Empty)} via {why}");
#endif
        Act(_shellModel!.Enter(anchor, quiet), why);
        return true;
    }

    internal Action? CaptureRustBarFocus()
    {
        if (!RustShellOwnsKeys(FocusManager.GetFocusedElement()) || _shellModel is not { } model) return null;
        var (focus, _) = model.State;
        // The XAML host is shared by every tab and the avatar. Remember the model's anchor before it loses focus.
        return focus.X switch
        {
            1 => () => EnterShell(focus.Y, quiet: true, "leave dialog return"),
            2 => () => EnterShell(-1, quiet: true, "leave dialog return"),
            _ => null,
        };
    }

    private void OnShellHostFocus(object sender, RoutedEventArgs e)
    {
        if (_shellMoving || _shellModel is null) return;
        // XAML put focus here itself (directional navigation from a page): the selected tab, as OnTopBarGettingFocus.
        var (focus, _) = _shellModel.State;
        if (focus.X is 1 or 2 or 3) return;
        EnterShell(ContentFrame.Content is RequestsPage ? -1 : CurrentAnchor, quiet: false, "xaml focus");
    }

    private void OnShellHostBlur(object sender, RoutedEventArgs e)
    {
        if (_shellMoving || _shellModel is null) return;
        if (ReferenceEquals(FocusManager.GetFocusedElement(), _shellHost)) return;
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("focus", $"shell left to {(FocusManager.GetFocusedElement() as FrameworkElement)?.GetType().Name ?? "nothing"}");
#endif
        _shellModel.Release(leave: true);
        _shellHost?.Release();
        PaintShellRow(null);
        UpdateTopBarFocus();
    }

    private static RustShellModel.Key? ShellKey(VirtualKey key) => key switch
    {
        VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft => RustShellModel.Key.Left,
        VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight => RustShellModel.Key.Right,
        VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => RustShellModel.Key.Up,
        VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => RustShellModel.Key.Down,
        VirtualKey.Enter or VirtualKey.Space or VirtualKey.GamepadA => RustShellModel.Key.Select,
        VirtualKey.GamepadMenu or VirtualKey.Application => RustShellModel.Key.Menu,
        // Back and Escape stay with ShellPage.OnBack, which closes menus onto their anchors through EnterShell.
        _ => null,
    };

    private void OnShellKey(object sender, KeyRoutedEventArgs e)
    {
        if (_shellModel is null || ShellKey(e.Key) is not { } key) return;
        e.Handled = true;
        // Right can beat the follow timer. Refresh the section count while the library still has focus.
        if (key == RustShellModel.Key.Right && _libraryMenu.IsOpen && ShellLibraryRow() is { } library &&
            (_cascadeFollow.IsEnabled || !ReferenceEquals(library, _cascadeAnchor)))
        {
            _cascadeFollow.Stop();
            AnchorLibraryFlyout(library);
            SyncShellRows();
        }
        var actions = _shellModel.Press(key);
#if DEBUG_SERVER
        if (!e.KeyStatus.WasKeyDown || key != RustShellModel.Key.Select)
            DebugNavigationHistory.Shared.Add("key", $"shell {key} -> {(actions.Length == 0 ? "nothing" : string.Join(", ", actions))}");
#endif
        Act(actions, $"key {key}");
    }

    /// <summary>The model's actions, in order.</summary>
    private void Act(IReadOnlyList<RustShellModel.Action> actions, string why)
    {
        if (_shellModel is not { } model) return;
        _shellActing = true;
        try
        {
            foreach (var action in actions)
            {
                switch (action.Kind)
                {
                    case 1: OpenShellMenu(action.Menu, action.X); break;
                    case 2: ClosePanels(); break;
                    case 3: FocusShell(action.X, action.Y, action.Z, why); break;
                    case 4 when action.X >= 0 && action.X < _tabs.Count: Select(_tabs[action.X]); break;
                    case 5: ActivateShellRow(action.Menu, action.X, action.Y); break;
                }
            }
        }
        catch (Exception ex)
        {
            Log.Error("Rust shell action", ex);
        }
        finally
        {
            _shellActing = false;
        }
        _shellDwell.Stop();
        if (model.DwellIn is { } wait)
        {
            _shellDwell.Interval = TimeSpan.FromMilliseconds(Math.Max(1, wait));
            _shellDwell.Start();
        }
        UpdateTopBarFocus();
    }

    private void OpenShellMenu(int menu, int anchor)
    {
        if (menu == 2)
        {
            OpenProfilePanel(enter: false);
        }
        else if (anchor >= 0 && anchor < _tabs.Count && ButtonFor(_tabs[anchor]) is { } tab)
        {
            OpenLibraryPanel(tab);
        }
        SyncShellRows();
    }

    /// <summary>The open menu's rows as the model counts them, and the row it enters on.</summary>
    private void SyncShellRows()
    {
        if (_shellModel is null) return;
        if (_libraryMenu.IsOpen)
        {
            var single = SingleLibrarySections.Visibility == Visibility.Visible;
            var first = CascadeButtons(single ? SingleLibrarySections : LibraryRows).ToList();
            foreach (var button in first) button.IsTabStop = false;
            var second = single ? [] : CascadeButtons(LibrarySectionRows).ToList();
            foreach (var button in second) button.IsTabStop = false;
            var entry = single ? 0 : Math.Max(0, first.FindIndex(button => button.DataContext is LibraryChoiceView { IsCurrent: true }));
            _shellModel.SetRows(first.Count, second.Count, entry);
        }
        else if (_forYouMenu.IsOpen) _shellModel.SetRows(ForYouPanel.Rows.Length, 0, 0);
        else if (ProfilePanel.Visibility == Visibility.Visible) _shellModel.SetRows(VisibleProfileRows().Length, 0, 0);
    }

    private Button[] VisibleProfileRows() =>
        RustMenuRows.Select(r => r.Row).Where(row => row.Visibility == Visibility.Visible).ToArray();

    /// <summary>The XAML row the model's (column, row) is in the open menu.</summary>
    private Control? ShellRowButton(int column, int row)
    {
        var rows = ShellRows(column);
        return row >= 0 && row < rows.Length ? rows[row] : null;
    }

    /// <summary>The open menu's XAML rows in the model's column (none when no menu is open).</summary>
    private Control[] ShellRows(int column)
    {
        if (_libraryMenu.IsOpen)
        {
            var single = SingleLibrarySections.Visibility == Visibility.Visible;
            return [.. CascadeButtons(column == 1 ? LibrarySectionRows : single ? SingleLibrarySections : LibraryRows)];
        }
        if (_forYouMenu.IsOpen) return ForYouPanel.Rows;
        if (ProfilePanel.Visibility == Visibility.Visible) return VisibleProfileRows();
        return [];
    }

    /// <summary>
    /// Narrator's view of the bar (ShellFocusHost): the tabs by title (the current one selected), the avatar as the XAML
    /// avatar was named, and the open menu's rows in the focused column by their labels; then the focused one announced.
    /// </summary>
    private void AnnounceShellFocus(int kind, int index, int row)
    {
        if (_shellHost is not { } host) return;
        var items = new List<ShellFocusHost.Item>(_tabs.Count + 8);
        foreach (var tab in _tabs)
            items.Add(new(ShellFocusHost.ItemKind.Tab, tab.Title, ReferenceEquals(tab, CurrentTab)));
        items.Add(new(ShellFocusHost.ItemKind.Avatar, AutomationProperties.GetName(AvatarButton), false));
        var focused = kind switch
        {
            1 when index >= 0 && index < _tabs.Count => index,
            2 => _tabs.Count,
            _ => -1,
        };
        if (kind == 3)
        {
            var rows = ShellRows(index);
            if (row >= 0 && row < rows.Length) focused = items.Count + row;
            foreach (var control in rows) items.Add(new(ShellFocusHost.ItemKind.Row, ShellRowText(control), false));
        }
        host.Announce(items, focused);
    }

    private void FocusShell(int kind, int index, int row, string why)
    {
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("focus", $"shell {RustShellModel.FocusName(kind, index, row)} via {why}");
#endif
        if (kind == 0)
        {
            _shellHost?.Release();
            PaintShellRow(null);
            _shellMoving = true;
            try
            {
                ClosePanels();
                if (!FocusShellContent()) FocusSelectedContent();
            }
            finally { _shellMoving = false; }
            return;
        }
        if (_shellHost is { FocusState: FocusState.Unfocused } host)
        {
            _shellMoving = true;
            try { host.Focus(FocusState.Programmatic); }
            finally { _shellMoving = false; }
        }
        var button = kind == 3 ? ShellRowButton(index, row) as Button : null;
        PaintShellRow(button);
        // A library row shows its sections after the follow delay, as XAML's own focus does.
        if (button is not null && _libraryMenu.IsOpen && index == 0 && SingleLibrarySections.Visibility != Visibility.Visible)
        {
            _cascadeFollow.Stop();
            if (!ReferenceEquals(button, _cascadeAnchor)) _cascadeFollow.Start();
        }
        if (button is not null) button.StartBringIntoView();
        AnnounceShellFocus(kind, index, row);
    }

    /// <summary>A page with nothing to restore keeps focus off the bar: Home's content.</summary>
    private void FocusSelectedContent() => (ContentFrame.Content as IRestoresFocus)?.RestoreFocus();

    /// <summary>The model's focused row painted as XAML paints focus (the row's Focused state, a profile row's Paint).</summary>
    private void PaintShellRow(Button? row)
    {
        if (ReferenceEquals(row, _shellRow)) return;
        if (_shellRow is { } old) Paint(old, false);
        _shellRow = row;
        if (row is not null) Paint(row, true);
        QueueRustPieces();

        void Paint(Button button, bool focused)
        {
            if (_profilePaint.TryGetValue(button, out var paint)) paint(focused);
            else VisualStateManager.GoToState(button, focused ? "Focused" : "Unfocused", false);
        }
    }

    /// <summary>Whether the model's focus is on this row (the Rust menus' and the stats' focused row).</summary>
    internal bool ShellRowFocused(Control row) => RustShellKeys ? ReferenceEquals(row, _shellRow) : row.FocusState != FocusState.Unfocused;

    /// <summary>The library row the model has in column 0, for the follow timer.</summary>
    private Control? ShellLibraryRow() => RustShellKeys && _shellRow is { } row && IsWithin(row, LibraryRows) ? row : null;

    private void ActivateShellRow(int menu, int column, int row)
    {
        if (ShellRowButton(column, row) is not Button button) return;
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("focus", $"shell activate {RustShellModel.MenuName(menu)} {ShellRowText(button)}");
#endif
        _shellProfileActivating = menu == 2;
        try
        {
            if (new ButtonAutomationPeer(button).GetPattern(PatternInterface.Invoke) is Windows.UI.Xaml.Automation.Provider.IInvokeProvider invoke)
                invoke.Invoke();
        }
        finally { _shellProfileActivating = false; }
        // The row's action closed its menu without moving focus off the bar: the model's row goes back to its anchor.
        if (_shellModel is { } model && !_libraryMenu.IsOpen && !_forYouMenu.IsOpen && ProfilePanel.Visibility != Visibility.Visible)
        {
            model.Release(leave: false);
            PaintShellRow(null);
        }
    }

    private bool _shellProfileActivating;

    /// <summary>OpenPersonalList: a profile row the model invoked returns to the avatar, as a focused XAML row did.</summary>
    internal bool ShellProfileActivating => _shellProfileActivating;

    /// <summary>The bar's state through the model, for the tab states: whether focus is in the bar and on which tab.</summary>
    private (bool InBar, TopBarTab? Tab)? ShellBarFocus()
    {
        if (!RustShellKeys) return null;
        var (focus, _) = _shellModel!.State;
        return focus.X switch
        {
            1 when focus.Y >= 0 && focus.Y < _tabs.Count => (true, _tabs[focus.Y].Destination),
            2 or 3 => (true, null),
            _ => (false, null),
        };
    }

    /// <summary>ClosePanels from anywhere but the model: it is told, and a row's focus goes back to its anchor.</summary>
    private void ShellPanelsClosed()
    {
        if (!RustShellKeys || _shellActing) return;
        _shellModel!.Release(leave: false);
        PaintShellRow(null);
    }

    /// <summary>A row's label: its automation name, else its first text (library and For You rows have no name).</summary>
    private static string ShellRowText(Control row)
    {
        if (AutomationProperties.GetName(row) is { Length: > 0 } name) return name;
        return FirstShellText(row);
    }

    private static string FirstShellText(DependencyObject node)
    {
        if (node is TextBlock { Text: { Length: > 1 } text }) return text;
        var count = VisualTreeHelper.GetChildrenCount(node);
        for (var i = 0; i < count; i++)
            if (FirstShellText(VisualTreeHelper.GetChild(node, i)) is { Length: > 0 } found) return found;
        return string.Empty;
    }

#if DEBUG_SERVER
    /// <summary>Whether the profile menu is on screen, for the stats (the Rust slot may outlive a close).</summary>
    internal bool ProfileMenuVisible => ProfilePanel.Visibility == Visibility.Visible;

    /// <summary>The debug server's focus line while the host holds focus.</summary>
    internal string? RustShellFocusText()
    {
        if (!RustShellKeys) return null;
        var (focus, open) = _shellModel!.State;
        var row = _shellRow is { } button ? $" \"{ShellRowText(button)}\"" : string.Empty;
        return $"rust shell {RustShellModel.FocusName(focus.X, focus.Y, focus.Z)}{row} menu={RustShellModel.MenuName(open.Menu)}";
    }

#endif
    /// <summary>The focus router's top-bar zone while the model has the bar: entering it goes through the model.</summary>
    private XamlFocusRouter.Binding ShellRouterBar()
    {
        var zone = new FocusZone(FocusMap.TopBar, _tabs.Count + 1) { Selected = CurrentAnchor };
        return new XamlFocusRouter.Binding(zone, _ => null,
            (index, _, _) => EnterShell(index >= _tabs.Count ? -1 : index, quiet: false, "router"));
    }

    private void CloseRustKeys()
    {
        if (_shellModel is null) return;
        _shellDwell.Stop();
        PaintShellRow(null);
        _shellModel.Dispose();
        _shellModel = null;
        if (_shellHost is not null) TopBar.Children.Remove(_shellHost);
        _shellHost = null;
        foreach (var tab in _tabs)
            if (ButtonFor(tab) is { } button) button.IsTabStop = true;
        AvatarButton.IsTabStop = true;
        foreach (var (row, _, _) in RustMenuRows) row.IsTabStop = true;
        foreach (var row in ForYouPanel.Rows) row.IsTabStop = true;
    }
}
