using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>
/// TVCascadeSelector.swift: single-library sections or libraries with an anchored section flyout. The menu is data: the
/// libraries, sections and headers here, drawn by native/bale-ui (ShellPage.RustPieces.cs) and keyed by the shell model.
/// </summary>
public sealed partial class ShellPage
{
    // SiloTheme.swift:274: the flyout follows the highlighted library once focus rests.
    private readonly DispatcherTimer _cascadeFollow = new() { Interval = TimeSpan.FromMilliseconds(150) };
    private UserLibrary? _cascadeLibrary;
    /// <summary>The library row the sections column hangs from (−1: none, or a single library).</summary>
    private int _cascadeAnchor = -1;
    private IReadOnlyList<LibrarySection> _cascadeSections = [];
    private IReadOnlyList<LibraryChoiceView> _cascadeLibraries = [];
    private bool _cascadeSingle;
    private string _cascadeHeader = string.Empty;
    private string _cascadeSectionHeader = string.Empty;
    private HashSet<string>? _librariesWithCollections;
    private CancellationTokenSource? _collectionProbe;

    // The menus' columns and where they hang under the bar, as native/bale-ui's cascade.rs lays them out (LIBRARY_WIDTH,
    // SECTION_WIDTH, COLUMN_GAP; the top 66 under the bar): CascadePlacement clamps the whole cascade with them.
    private const double CascadeLibraryWidth = 230;
    private const double CascadeSectionWidth = 150;
    private const double CascadeColumnGap = 9;
    private const double CascadeTop = 66;
    private const double ForYouMenuWidth = 230;

    private void InitializeLibraryCascade()
    {
        _cascadeFollow.Tick += (_, _) =>
        {
            _cascadeFollow.Stop();
            if (ShellLibraryRow() is { } row)
            {
                AnchorLibraryFlyout(row);
                SyncShellRows();
            }
        };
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
        if (_panelTab is not { LibraryTab: { } tab } || _cascadeLibrary is null) return;
        // components/TvCascadeSelector.kt recomputes on BOTH anchor changes and probe completion.
        var sections = LibrarySections.For(tab.Type, _librariesWithCollections?.Contains(_cascadeLibrary.Id!));
        if (_cascadeSections.SequenceEqual(sections)) return;
        _cascadeSections = sections;
        QueueRustPieces();
    }

    private void OpenLibraryCollections(UserLibrary library, LibraryTab tab)
    {
        var scope = LibraryMediaScope(tab);
        if (ContentFrame.Content is CatalogGridPage existing && existing.ShowsLibraryCollections(library.Id!, scope))
        {
            existing.RestoreFocus();
            return;
        }
        if (ContentFrame.Content is RustGridPage rust && rust.ShowsLibraryCollections(library.Id!, scope))
        {
            rust.RestoreFocus();
            return;
        }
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

    private void OpenLibraryCascade(TabView view)
    {
        if (view.LibraryTab is not { } tab) return;
        ClosePanels();
        _panelTab = view;
        var current = ScopeFor(tab);
        _cascadeLibrary = current;
        _cascadeSections = [];
        _cascadeSingle = tab.Libraries.Count == 1;
        _cascadeLibraries = _cascadeSingle ? [] : tab.Libraries.Select(library => new LibraryChoiceView(
            library.Id!, library.Name ?? string.Empty, library.Id == current.Id, tab.Type,
            string.Equals(library.Type?.Trim(), "mixed", StringComparison.OrdinalIgnoreCase))).ToList();
        _cascadeSectionHeader = _cascadeSingle ? string.Empty : (current.Name ?? tab.Title).ToUpperInvariant();
        _cascadeHeader = _cascadeSingle ? (current.Name ?? tab.Title).ToUpperInvariant() : tab.Type switch
        {
            LibraryTabType.Movies => "MOVIE LIBRARIES",
            LibraryTabType.Series => "SERIES LIBRARIES",
            LibraryTabType.Audiobooks => "AUDIOBOOK LIBRARIES",
            _ => "MUSIC LIBRARIES",
        };
        UpdateLibrarySections();
        _libraryMenuOpen = true;
        UpdateTopBarFocus();
        // The sections column hangs from the current library (the row the menu enters on).
        if (!_cascadeSingle && LibraryCascadeEntryRow() is >= 0 and var entry) AnchorLibraryFlyout(entry);
    }

    // TVMainTabView.swift:831-882 centers level 1 on the tab and clamps the whole cascade.
    // Bale uses the 48 epx Xbox title-safe side inset. The tab's centre is the Rust bar's (its tabs' widths follow focus).
    private (double Left, double CenterX) CascadePlacement(TabView tab, double width)
    {
        const double safe = 48;
        var tabCenter = RustTabCenter(tab) ?? Root.ActualWidth / 2;
        var left = Math.Clamp(tabCenter - CascadeLibraryWidth / 2, safe, Math.Max(safe, Root.ActualWidth - safe - width));
        return (left, Math.Clamp(tabCenter - left, 0, CascadeLibraryWidth));
    }

    /// <summary>The whole Library menu's width: one column, or both and the gap.</summary>
    private double CascadeWidth => _cascadeSingle ? CascadeLibraryWidth : CascadeLibraryWidth + CascadeColumnGap + CascadeSectionWidth;

    /// <summary>The menu's first column: the sections of a single library, else the libraries.</summary>
    private int CascadeFirstColumnCount => _cascadeSingle ? _cascadeSections.Count : _cascadeLibraries.Count;

    /// <summary>The row the Library menu enters on: the single library's first section, else the current library.</summary>
    private int LibraryCascadeEntryRow() => _cascadeSingle ? 0 : _cascadeLibraries.ToList().FindIndex(library => library.IsCurrent);

    /// <summary>The sections column follows library row <paramref name="row"/>: its sections and header.</summary>
    private void AnchorLibraryFlyout(int row)
    {
        if (!_libraryMenuOpen || _cascadeSingle || row < 0 || row >= _cascadeLibraries.Count
            || _panelTab is not { LibraryTab: { } tab }) return;
        var choice = _cascadeLibraries[row];
        _cascadeAnchor = row;
        _cascadeLibrary = tab.Libraries.First(library => library.Id == choice.Id);
        _cascadeSectionHeader = choice.Name.ToUpperInvariant();
        UpdateLibrarySections();
        QueueRustPieces();
    }

    /// <summary>A section row of the Library menu: the anchored library's Recommended, Browse or Collections.</summary>
    private void ChooseLibrarySection(LibrarySection section)
    {
        if (_cascadeLibrary is not { } library || _panelTab is not { LibraryTab: { } tab } selected
            || Session.Client is not { } client) return;
        var scope = LibraryMediaScope(tab);
        AppSettings.SetLibraryScope(client.ProfileId, tab.Type.ToString(), library.Id!);
        _selected = selected;
        _searchSelected = false;
        UpdateChecked();
        ClosePanels();
        if (section == LibrarySection.Recommended)
        {
            ShowContent(LandingPages.Type, new LibraryRecommendedEntry(library.Id!, library.Name ?? tab.Title, scope));
            return;
        }
        if (section == LibrarySection.Collections)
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
        if (ContentFrame.Content is RustGridPage rust && rust.ShowsLibrary(library.Id!, scope))
        {
            rust.RestoreFocus();
            return;
        }
        var query = new LibraryBrowseQuery(library.Id!, scope, new());
        query = query with { Filter = LibraryBrowseSettings.Load(client, query) };
        var source = new LibraryCatalogSource(library.Name ?? tab.Title, query, client.LibraryBrowse);
        ShowContent(GridPages.For(source), new CatalogGridEntry(source, client));
    }

    private void DismissCascade(bool toContent = false)
    {
        FocusAfterCascadeDismiss(_panelTab);
        ClosePanels();
        if (toContent) FocusShellContent();
    }

    /// <summary>TvShellFocusState.kt closePanelOntoAnchor: focus back on the menu's tab, quietly (the focus used to close
    /// a cascade must not dwell it open again, TvTopMenuBar.kt).</summary>
    private void FocusAfterCascadeDismiss(TabView? anchor)
    {
        if (AnchorIndex(anchor) is >= 0 and var index) EnterShell(index, quiet: true, "cascade dismiss");
    }

    private void CloseLibraryCascade()
    {
        _cascadeFollow.Stop();
        _cascadeLibrary = null;
        _cascadeAnchor = -1;
    }
}
