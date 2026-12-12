using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>TVCascadeSelector.swift: single-library sections or libraries with an anchored section flyout.</summary>
public sealed partial class ShellPage
{
    // SiloTheme.swift:274: the flyout follows the highlighted library once focus rests.
    private readonly DispatcherTimer _cascadeFollow = new() { Interval = TimeSpan.FromMilliseconds(150) };
    private UserLibrary? _cascadeLibrary;
    private Control? _cascadeAnchor;
    private Control? _cascadeDismissTarget;
    private IReadOnlyList<LibrarySection> _cascadeSections = [];
    private HashSet<string>? _librariesWithCollections;
    private CancellationTokenSource? _collectionProbe;

    private void InitializeLibraryCascade()
    {
        LibraryPanel.PreviewKeyDown += OnLibraryCascadeKeyDown;
        LibrarySectionPanel.PreviewKeyDown += OnLibraryCascadeKeyDown;
        _cascadeFollow.Tick += (_, _) =>
        {
            _cascadeFollow.Stop();
#if DEBUG_SERVER
            if (ShellLibraryRow() is { } shellRow)
            {
                AnchorLibraryFlyout(shellRow);
                SyncShellRows();
                return;
            }
#endif
            if (FocusManager.GetFocusedElement() is Control row && IsWithin(row, LibraryRows))
                AnchorLibraryFlyout(row);
        };
        LibraryListScroller.ViewChanged += (_, _) => AlignLibraryFlyout();
    }

    private async Task ProbeLibraryCollectionsAsync()
    {
        if (Session.Client is not { } client) return;
        _collectionProbe?.Cancel();
        _collectionProbe?.Dispose();
        var probe = _collectionProbe = new CancellationTokenSource();
        var profileId = client.ProfileId;
        // Every library, a hidden Audiobooks tab's too (TvMainShell.kt probes its whole library list), so the tab shown
        // later by Settings › General › Show Audiobooks finds its answer.
        var libraries = _rootTabs.Where(tab => tab.LibraryTab is not null).SelectMany(tab => tab.LibraryTab!.Libraries)
            .DistinctBy(library => library.Id).ToList();
        if (libraries.Count == 0) return;
        var ids = new HashSet<string>(StringComparer.Ordinal);
        // shell/TvMainShell.kt librariesWithCollections probes every accessible library, then publishes
        // one complete set. Unknown stays visible; failed probes exclude that library, not the others.
        foreach (var library in libraries)
        {
            if (probe.IsCancellationRequested || !ReferenceEquals(client, Session.Client) || client.ProfileId != profileId) return;
            try
            {
                var sections = await client.LibraryBrowse.CollectionsAsync(library.Id!, probe.Token);
                if (sections.Any(section => section.Collections.Count > 0)) ids.Add(library.Id!);
            }
            catch (OperationCanceledException) when (probe.IsCancellationRequested) { return; }
            catch (Exception ex) { Log.Error("Library collections probe", ex); }
        }
        if (probe.IsCancellationRequested || !ReferenceEquals(client, Session.Client) || client.ProfileId != profileId) return;
        _librariesWithCollections = ids;
        UpdateLibrarySections();
    }

    private void UpdateLibrarySections()
    {
        if (_panelTab?.DataContext is not TabView { LibraryTab: { } tab } || _cascadeLibrary is null) return;
        // components/TvCascadeSelector.kt recomputes on BOTH anchor changes and probe completion.
        var sections = LibrarySections.For(tab.Type, _librariesWithCollections?.Contains(_cascadeLibrary.Id!));
        if (_cascadeSections.SequenceEqual(sections)) return;
        var focused = FocusManager.GetFocusedElement() as FrameworkElement;
        var list = SingleLibrarySections.Visibility == Visibility.Visible ? SingleLibrarySections : LibrarySectionRows;
        var restore = IsWithin(focused, list) ? focused?.DataContext as LibrarySectionChoiceView : null;
        _cascadeSections = sections;
        list.ItemsSource = sections.Select(section => new LibrarySectionChoiceView(section)).ToList();
#if DEBUG_SERVER
        QueueRustPieces();
#endif
        if (restore is not null)
        {
            var target = sections.Contains(restore.Section) ? restore.Section : LibrarySection.Recommended;
            var anchor = _panelTab;
            FocusRetry.Until(list, () => !_libraryMenu.IsOpen || !ReferenceEquals(_panelTab, anchor) || CascadeButtons(list)
                .FirstOrDefault(button => button.DataContext is LibrarySectionChoiceView choice && choice.Section == target)?.Focus(FocusState.Programmatic) == true);
        }
    }

    private void OpenLibraryCollections(UserLibrary library, LibraryTab tab)
    {
        var scope = LibraryMediaScope(tab);
        if (ContentFrame.Content is CatalogGridPage existing && existing.ShowsLibraryCollections(library.Id!, scope))
        {
            existing.RestoreFocus();
            return;
        }
#if DEBUG_SERVER
        if (ContentFrame.Content is RustGridPage rust && rust.ShowsLibraryCollections(library.Id!, scope))
        {
            rust.RestoreFocus();
            return;
        }
#endif
        var client = Session.Client!;
        var source = new LibraryCollectionsSource(library.Id!, library.Name ?? tab.Title, scope, client.LibraryBrowse);
        ShowContent(GridPages.For(source), new CatalogGridEntry(source, client));
    }

    private static string? LibraryMediaScope(LibraryTab tab) => tab.Type switch
    {
        LibraryTabType.Movies => "movie",
        LibraryTabType.Series => "series",
        LibraryTabType.Audiobooks => "audiobook",
        _ => null,
    };

    private void OpenLibraryCascade(Control tabButton)
    {
        if (tabButton.DataContext is not TabView { LibraryTab: { } tab }) return;
        var switchingLibraryTabs = _libraryMenu.IsOpen;
        ClosePanels();
        _panelTab = tabButton;
        var current = ScopeFor(tab);
        _cascadeLibrary = current;
        _cascadeSections = [];
        var single = tab.Libraries.Count == 1;
        LibraryListScroller.Visibility = single ? Visibility.Collapsed : Visibility.Visible;
        SingleLibrarySections.Visibility = single ? Visibility.Visible : Visibility.Collapsed;
        LibrarySectionPanel.Visibility = single ? Visibility.Collapsed : Visibility.Visible;
        if (!single)
        {
            LibraryRows.ItemsSource = tab.Libraries.Select(library => new LibraryChoiceView(
                library.Id!, library.Name ?? string.Empty, library.Id == current.Id, tab.Type,
                string.Equals(library.Type?.Trim(), "mixed", StringComparison.OrdinalIgnoreCase))).ToList();
            LibrarySectionHeader.Text = (current.Name ?? tab.Title).ToUpperInvariant();
        }

        LibraryPanelHeader.Text = single ? (current.Name ?? tab.Title).ToUpperInvariant() : tab.Type switch
        {
            LibraryTabType.Movies => "MOVIE LIBRARIES",
            LibraryTabType.Series => "SERIES LIBRARIES",
            LibraryTabType.Audiobooks => "AUDIOBOOK LIBRARIES",
            _ => "MUSIC LIBRARIES",
        };
        UpdateLibrarySections();
        var level2Left = LibraryPanel.Width + 9;
        var cascadeWidth = level2Left + LibrarySectionPanel.Width;
        LibraryMenu.Width = single ? LibraryPanel.Width : cascadeWidth;
        LibrarySectionPanel.Margin = new Thickness(level2Left, 0, 0, 0);
        var (left, centerX) = CascadePlacement(tabButton, cascadeWidth);
        LibraryMenu.Margin = new Thickness(left, 66, 0, 0);
        _libraryMenu.Open(centerX, newTab: switchingLibraryTabs);
        UpdateTopBarFocus();
        LibraryMenu.UpdateLayout();
        var target = LibraryCascadeEntryTarget();
        if (!single && target is not null)
        {
            target.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = false, VerticalAlignmentRatio = 0.5 });
            AnchorLibraryFlyout(target);
        }
        tabButton.XYFocusDown = target;
    }

    // TVMainTabView.swift:831-882 centers level 1 on the tab and clamps the whole cascade.
    // Bale uses the 48 epx Xbox title-safe side inset.
    private (double Left, double CenterX) CascadePlacement(Control tab, double width)
    {
        const double safe = 48;
        var tabCenter =
#if DEBUG_SERVER
            RustTabCenter(tab) ??
#endif
            tab.TransformToVisual(Root).TransformPoint(new Windows.Foundation.Point(tab.ActualWidth / 2, 0)).X;
        var left = Math.Clamp(tabCenter - LibraryPanel.Width / 2, safe, Math.Max(safe, Root.ActualWidth - safe - width));
        return (left, Math.Clamp(tabCenter - left, 0, LibraryPanel.Width));
    }

    private void RepositionTopBarMenu()
    {
        if (_panelTab is not { } tab) return;
        if (_libraryMenu.IsOpen)
        {
            var (left, centerX) = CascadePlacement(tab, LibraryPanel.Width + 9 + LibrarySectionPanel.Width);
            var margin = LibraryMenu.Margin;
            if (margin.Left != left) LibraryMenu.Margin = new Thickness(left, margin.Top, margin.Right, margin.Bottom);
            _libraryMenu.Open(centerX);
        }
        else if (_forYouMenu.IsOpen)
        {
            var (left, centerX) = CascadePlacement(tab, ForYouPanel.Width);
            var margin = ForYouPanel.Margin;
            if (margin.Left != left) ForYouPanel.Margin = new Thickness(left, margin.Top, margin.Right, margin.Bottom);
            _forYouMenu.Open(centerX);
        }
    }

    private Control? LibraryCascadeEntryTarget() => SingleLibrarySections.Visibility == Visibility.Visible
        ? CascadeButtons(SingleLibrarySections).FirstOrDefault()
        : CascadeButtons(LibraryRows).FirstOrDefault(button => button.DataContext is LibraryChoiceView { IsCurrent: true });

    private void FocusLibraryCascadeEntry()
    {
        var tab = _panelTab;
        FocusRetry.Until(LibraryMenu, () => !CascadeEntryPending(tab) ||
            LibraryCascadeEntryTarget()?.Focus(FocusState.Programmatic) == true);
    }

    private void OnLibraryChoiceFocus(object sender, RoutedEventArgs e)
    {
        _cascadeFollow.Stop();
        if (_libraryMenu.IsOpen && !ReferenceEquals(sender, _cascadeAnchor)) _cascadeFollow.Start();
    }

    private void AnchorLibraryFlyout(Control anchor)
    {
        if (!_libraryMenu.IsOpen || anchor.DataContext is not LibraryChoiceView choice ||
            _panelTab?.DataContext is not TabView { LibraryTab: { } tab }) return;
        _cascadeAnchor = anchor;
        _cascadeLibrary = tab.Libraries.First(library => library.Id == choice.Id);
        LibrarySectionHeader.Text = choice.Name.ToUpperInvariant();
        UpdateLibrarySections();
        LibraryMenu.UpdateLayout();
        AlignLibraryFlyout();
#if DEBUG_SERVER
        QueueRustPieces();
#endif
    }

    private void AlignLibraryFlyout()
    {
        if (_cascadeAnchor is not { } anchor || CascadeButtons(LibrarySectionRows).FirstOrDefault() is not { } section) return;

        // TVCascadeSelector.swift:203-212 aligns the first section with the anchored library.
        // Use panel-relative coordinates so the shared opening transform cancels out.
        var rowCenter = anchor.TransformToVisual(LibraryMenu)
            .TransformPoint(new Windows.Foundation.Point(0, anchor.ActualHeight / 2)).Y;
        var firstCenter = section.TransformToVisual(LibrarySectionPanel)
            .TransformPoint(new Windows.Foundation.Point(0, section.ActualHeight / 2)).Y;
        var margin = LibrarySectionPanel.Margin;
        LibrarySectionPanel.Margin = new Thickness(margin.Left, Math.Max(0, rowCenter - firstCenter), 0, 0);
    }

    private void OnLibrarySectionClick(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { DataContext: LibrarySectionChoiceView section } || _cascadeLibrary is not { } library
            || _panelTab?.DataContext is not TabView { LibraryTab: { } tab } selected || Session.Client is not { } client) return;
        var scope = LibraryMediaScope(tab);
        AppSettings.SetLibraryScope(client.ProfileId, tab.Type.ToString(), library.Id!);
        _selected = selected;
        _searchSelected = false;
        UpdateChecked();
        ClosePanels();
        if (section.Section == LibrarySection.Recommended)
        {
            ShowContent(LandingPages.Type, new LibraryRecommendedEntry(library.Id!, library.Name ?? tab.Title, scope));
            return;
        }
        if (section.Section == LibrarySection.Collections)
        {
            // shell/TvMainShell.kt maps the Collections pill to the library's Collections tab.
            OpenLibraryCollections(library, tab);
            return;
        }
        if (ContentFrame.Content is CatalogGridPage existing && existing.ShowsLibrary(library.Id!, scope))
        {
            existing.FocusLibraryContent();
            return;
        }
#if DEBUG_SERVER
        if (ContentFrame.Content is RustGridPage rust && rust.ShowsLibrary(library.Id!, scope))
        {
            rust.RestoreFocus();
            return;
        }
#endif
        var query = new LibraryBrowseQuery(library.Id!, scope, new());
        query = query with { Filter = LibraryBrowseSettings.Load(client, query) };
        var source = new LibraryCatalogSource(library.Name ?? tab.Title, query, client.LibraryBrowse);
        ShowContent(GridPages.For(source), new CatalogGridEntry(source, client));
    }

    private void OnLibraryCascadeKeyDown(object sender, KeyRoutedEventArgs e)
    {
        var key = e.Key;
        if (key is VirtualKey.GamepadMenu or VirtualKey.Application)
        {
            e.Handled = true;
            DismissCascade();
            return;
        }
        var inFlyout = IsWithin(e.OriginalSource as DependencyObject, LibrarySectionPanel);
        var single = SingleLibrarySections.Visibility == Visibility.Visible;
        if (key is VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight)
        {
            e.Handled = true;
            if (!single && !inFlyout && FocusManager.GetFocusedElement() is Control row)
            {
                EnterLibraryFlyout(row);
            }
            return;
        }
        if (key is VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft)
        {
            e.Handled = true;
            if (inFlyout) _cascadeAnchor?.Focus(FocusState.Programmatic);
            return;
        }
        var step = key switch
        {
            VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => -1,
            VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => 1,
            _ => 0,
        };
        if (step == 0) return;
        e.Handled = true;
        var list = inFlyout ? LibrarySectionRows : single ? SingleLibrarySections : LibraryRows;
        var buttons = CascadeButtons(list).ToList();
        var focused = FocusManager.GetFocusedElement();
        var index = buttons.FindIndex(button => ReferenceEquals(button, focused));
        var target = index + step;
        if (index < 0) return;
        if (target < 0) DismissCascade();
        else if (target >= buttons.Count) DismissCascade(toContent: true);
        else
        {
            buttons[target].Focus(FocusState.Programmatic);
            buttons[target].StartBringIntoView();
        }
    }

    private void EnterLibraryFlyout(Control row)
    {
        _cascadeFollow.Stop();
        AnchorLibraryFlyout(row);
        var tab = _panelTab;
        FocusRetry.Until(LibrarySectionRows, () => !_libraryMenu.IsOpen || !ReferenceEquals(tab, _panelTab) ||
            !ReferenceEquals(row, FocusManager.GetFocusedElement()) ||
            CascadeButtons(LibrarySectionRows).FirstOrDefault()?.Focus(FocusState.Programmatic) == true);
    }

    private static IEnumerable<Control> CascadeButtons(ItemsControl list) => list.ItemsPanelRoot?.Children.OfType<FrameworkElement>()
        .Select(child => child is Control control ? control : FindChild<Control>(child)).OfType<Control>() ?? [];

    private bool CascadeEntryPending(Control? tab) => tab is not null && ReferenceEquals(_panelTab, tab)
        && ReferenceEquals(FocusManager.GetFocusedElement(), tab);

    private void DismissCascade(bool toContent = false)
    {
        FocusAfterCascadeDismiss(_panelTab);
        ClosePanels();
        if (toContent) FocusShellContent();
    }

    private void FocusAfterCascadeDismiss(Control? anchor)
    {
#if DEBUG_SERVER
        if (RustShellKeys && anchor?.DataContext is TabView anchorTab && AnchorIndex(anchorTab) is >= 0 and var anchorIndex)
        {
            EnterShell(anchorIndex, quiet: true, "cascade dismiss");
            return;
        }
#endif
        // TvShellFocusState.kt closePanelOntoAnchor: callers focus the anchor *before* collapsing the
        // panel, or XAML hands focus from the collapsed panel to the first bar control (Home).
        // TvTopMenuBar.kt: the focus used to close a cascade must not immediately dwell-open it again.
        if (anchor is { FocusState: FocusState.Unfocused, DataContext: TabView { } tab }
            && (tab.LibraryTab is not null || tab.Page == "foryou")) _cascadeDismissTarget = anchor;
        if (anchor?.Focus(FocusState.Programmatic) == false && ReferenceEquals(_cascadeDismissTarget, anchor))
            _cascadeDismissTarget = null;
    }

    private void CloseLibraryCascade()
    {
        _cascadeFollow.Stop();
        _cascadeLibrary = null;
        _cascadeAnchor = null;
    }
}
