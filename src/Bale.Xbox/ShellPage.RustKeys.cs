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
/// The Rust shell (`rust-shell` stats): the bar's keys and focus run in bale_core's shell model (shell_model.rs). While
/// focus is in the bar, XAML focus sits on one invisible host, RustShellFocus, across the bar; its keys go to the model,
/// and C# acts on what comes back: opening and closing the menus, going to a tab, choosing a row (the menus' row data,
/// ShellRows). Narrator reads the host's peers, named from the same data. Every way into the bar (Up from a page, FocusSelectedTab, Back to Home or to a menu's anchor, a page's return to the
/// avatar) goes through <see cref="EnterShell"/>; every way out through the model's page focus or <see cref="ClosePanels"/>.
/// </summary>
public sealed partial class ShellPage
{
    private RustShellModel? _shellModel;
    private ShellFocusHost? _shellHost;
    private readonly DispatcherTimer _shellDwell = new();
    private bool _shellMoving;
    private bool _shellActing;

    /// <summary>The bar's keys and focus run in the model: false while the Rust bar is down.</summary>
    internal bool RustShellKeys => _shellModel is not null && _shellHost is not null;

    /// <summary>App's key routing and the focus routers leave keys on the host to it.</summary>
    internal bool RustShellOwnsKeys(object? source) => RustShellKeys && ReferenceEquals(source, _shellHost);

    private static byte TabKindOf(TabView tab) =>
        tab is { LibraryTab.Libraries.Count: > 0 } ? (byte)1 : tab.Page == "foryou" ? (byte)2 : (byte)0;

    /// <summary>SyncRustBar: the model and its focus host made once the bar is open.</summary>
    private void EnsureRustKeys()
    {
        if (_tabs.Count == 0) return;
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
        // XAML put focus here itself (directional navigation from a page): the selected tab (the avatar from Requests).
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
        if (key == RustShellModel.Key.Right && _libraryMenuOpen && ShellLibraryRow() is { } library &&
            (_cascadeFollow.IsEnabled || library != _cascadeAnchor))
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
        if (menu == 2) OpenProfilePanel();
        else if (anchor >= 0 && anchor < _tabs.Count) OpenLibraryPanel(_tabs[anchor]);
        SyncShellRows();
    }

    /// <summary>The open menu's rows as the model counts them, and the row it enters on.</summary>
    private void SyncShellRows()
    {
        if (_shellModel is null) return;
        if (_libraryMenuOpen)
            _shellModel.SetRows(CascadeFirstColumnCount, _cascadeSingle ? 0 : _cascadeSections.Count, Math.Max(0, LibraryCascadeEntryRow()));
        else if (_forYouMenuOpen) _shellModel.SetRows(ForYouRows.Length, 0, 0);
        else if (_profileMenuOpen) _shellModel.SetRows(ProfileRows().Length, 0, 0);
    }

    /// <summary>A row of the open menu: its label (the drawn text and Narrator's name) and what choosing it does.</summary>
    private readonly record struct ShellRow(string Label, Action Choose);

    /// <summary>The open menu's rows in the model's column (none when no menu is open).</summary>
    private ShellRow[] ShellRows(int column)
    {
        if (_libraryMenuOpen)
        {
            if (column == 1 || _cascadeSingle)
            {
                if (column == 1 && _cascadeSingle) return [];
                return [.. _cascadeSections.Select(section => new ShellRow(section.ToString(), () => ChooseLibrarySection(section)))];
            }
            return [.. _cascadeLibraries.Select(library => new ShellRow(library.Name, () => ChooseLibrary(library)))];
        }
        if (column != 0) return [];
        if (_forYouMenuOpen) return [.. ForYouRows.Select(row => new ShellRow(row.Title, () => ChooseForYou(row.Kind)))];
        if (_profileMenuOpen) return [.. ProfileRows().Select(row => new ShellRow(row.Label, row.Choose))];
        return [];
    }

    /// <summary>The model's focused row while <paramref name="menu"/> (0 library, 1 For You, 2 profile) is open, else null;
    /// column 0 unless <paramref name="column"/> says otherwise.</summary>
    private int? ShellFocusedRow(int menu, int column = 0)
    {
        if (!RustShellKeys) return null;
        var (focus, open) = _shellModel!.State;
        return focus.X == 3 && open.Menu == menu && focus.Y == column ? focus.Z : null;
    }

    /// <summary>
    /// Narrator's view of the bar (ShellFocusHost), from the same data the bar and menus draw: the tabs by title (the
    /// current one selected), the avatar ("Profile"), and the open menu's rows in the focused column by their labels;
    /// then the focused one announced.
    /// </summary>
    private void AnnounceShellFocus(int kind, int index, int row)
    {
        if (_shellHost is not { } host) return;
        var items = new List<ShellFocusHost.Item>(_tabs.Count + 8);
        foreach (var tab in _tabs)
            items.Add(new(ShellFocusHost.ItemKind.Tab, tab.Title, ReferenceEquals(tab, CurrentTab)));
        items.Add(new(ShellFocusHost.ItemKind.Avatar, AvatarName, false));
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
            foreach (var shellRow in rows) items.Add(new(ShellFocusHost.ItemKind.Row, shellRow.Label, false));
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
        // A library row shows its sections after the follow delay (SiloTheme.swift:274).
        if (kind == 3 && _libraryMenuOpen && index == 0 && !_cascadeSingle && row >= 0 && row < _cascadeLibraries.Count)
        {
            _cascadeFollow.Stop();
            if (row != _cascadeAnchor) _cascadeFollow.Start();
        }
        // The Rust menus draw the model's focused row (sent by UpdateTopBarFocus after the actions).
        QueueRustPieces();
        AnnounceShellFocus(kind, index, row);
    }

    /// <summary>A page with nothing to restore keeps focus off the bar: Home's content.</summary>
    private void FocusSelectedContent() => (ContentFrame.Content as IRestoresFocus)?.RestoreFocus();

    /// <summary>The library row the model has in column 0, for the follow timer.</summary>
    private int? ShellLibraryRow() => _libraryMenuOpen && !_cascadeSingle ? ShellFocusedRow(menu: 0) : null;

    private void ActivateShellRow(int menu, int column, int row)
    {
        var rows = ShellRows(column);
        if (row < 0 || row >= rows.Length) return;
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("focus", $"shell activate {RustShellModel.MenuName(menu)} {rows[row].Label}");
#endif
        _shellProfileActivating = menu == 2;
        try { rows[row].Choose(); }
        finally { _shellProfileActivating = false; }
        // The row's action closed its menu without moving focus off the bar: the model's row goes back to its anchor.
        if (_shellModel is { } model && !_libraryMenuOpen && !_forYouMenuOpen && !_profileMenuOpen)
            model.Release(leave: false);
    }

    private bool _shellProfileActivating;

    /// <summary>OpenPersonalList: a profile row the model invoked returns to the avatar.</summary>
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
    }

    /// <summary>The avatar's name for Narrator (the profile menu's control).</summary>
    private const string AvatarName = "Profile";

#if DEBUG_SERVER
    /// <summary>Whether the profile menu is on screen, for the stats (the Rust slot may outlive a close).</summary>
    internal bool ProfileMenuVisible => _profileMenuOpen;

    /// <summary>The debug server's focus line while the host holds focus.</summary>
    internal string? RustShellFocusText()
    {
        if (!RustShellKeys) return null;
        var (focus, open) = _shellModel!.State;
        var rows = focus.X == 3 ? ShellRows(focus.Y) : [];
        var row = focus.X == 3 && focus.Z >= 0 && focus.Z < rows.Length ? $" \"{rows[focus.Z].Label}\"" : string.Empty;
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
        _shellModel.Dispose();
        _shellModel = null;
        if (_shellHost is not null) TopBar.Children.Remove(_shellHost);
        _shellHost = null;
    }
}
