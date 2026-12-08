using Bale.Core.Browse;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>TvLibraryDetailScreen.kt's LibraryTab, hosted on the shared section catalog renderer.</summary>
public sealed partial class CatalogGridPage : IBackHandler
{
    private LibraryCatalogSource? _librarySource;
    private LibraryBrowseToolbar? _libraryToolbar;
    private LibraryBrowseOverlay? _libraryOverlay;
    private Control? _libraryReloadFocus;
    private int? _libraryAlphabetReturnIndex;
    private bool _libraryInitialFocus;
    private bool _libraryFilterOpening;

    partial void ConfigureSource()
    {
        ConfigurePersonalSource();
        if (_entry.Source is not LibraryCatalogSource source) return;
        _librarySource = source;
        EmptyState.ClearFiltersRequested += () => _ = ClearLibraryFiltersFromEmptyAsync();
        _libraryInitialFocus = !_entry.Results.HasLoaded;
        _libraryToolbar = new LibraryBrowseToolbar();
        if (source.IsCollection) _libraryToolbar.UseCollectionHeader();
        _libraryOverlay = new LibraryBrowseOverlay();
        ToolbarSlot.Child = _libraryToolbar;
        SourceOverlay.Child = _libraryOverlay;
        SourceOverlay.Visibility = Visibility.Visible;
        _libraryOverlay.Configure(source, !source.IsPersonal && !source.IsCollection && LibraryBrowseSettings.Preserve(_entry.Client, source.Query));
        _libraryToolbar.UseAlignedHeader(_alignedCount, _libraryOverlay.CanChooseLetter);
        _libraryToolbar.JumpRequested += () => OpenAlignedAlphabet(null);
        if (_libraryOverlay.CanChooseLetter)
        {
            // The scrim covers the page canvas. Keep the header above it and the sort/facet modal above both.
            ContentArea.Children.Remove(_alignedHeader);
            ContentArea.Children.Add(_libraryOverlay.CreateAzSurface());
            ContentArea.Children.Add(_alignedHeader);
        }
        _libraryOverlay.AlphabetClosed += () =>
        {
            var opener = _libraryAlphabetReturnIndex;
            _libraryAlphabetReturnIndex = null;
            if (opener is { } index && index < _cards.Count) FocusAt(index);
            else _libraryToolbar.FocusJump();
        };
        _libraryOverlay.AlphabetPicked += filter =>
            _ = ChangeLibraryFilterAsync(filter, alphabetFromCard: _libraryAlphabetReturnIndex.HasValue);
        _libraryToolbar.Update(source.Query.Filter);
        _libraryToolbar.SortRequested += () => _libraryOverlay.OpenSort();
        _libraryToolbar.FilterRequested += () => _ = OpenLibraryFiltersAsync();
        _libraryToolbar.ClearRequested += () =>
        {
            _libraryToolbar.FocusFilter();
            _ = ChangeLibraryFilterAsync(source.Query.Filter.ApplyFacets(new()));
        };
        _libraryOverlay.FilterChanged += filter => _ = ChangeLibraryFilterAsync(filter);
        _libraryOverlay.PreserveChanged += preserve =>
        {
            if (!source.IsPersonal && !source.IsCollection) LibraryBrowseSettings.SetPreserve(_entry.Client, source.Query, preserve);
        };
        _libraryOverlay.PanelClosed += filter => { if (filter) _libraryToolbar.FocusFilter(); else _libraryToolbar.FocusSort(); };
        _libraryOverlay.OpenChanged += open =>
        {
            // A disabled GridView draws its cards at reduced opacity. The A–Z column has its own scrim (ui-spec B.2 item 3)
            // and the focus router keeps focus in the column, so the cards stay enabled under it.
            Cards.IsEnabled = !open || _libraryOverlay.IsAlphabetOpen;
            _libraryToolbar.IsEnabled = !open;
            _libraryToolbar.SetJumpSelected(_libraryOverlay.IsAlphabetOpen);
            MoreRetryButton.IsEnabled = RetryButton.IsEnabled = ErrorClearFiltersButton.IsEnabled = !open;
            PersonalMediaKinds.IsEnabled = !open;
            EmptyState.IsEnabled = !open;
        };
        SyncCards();
    }

    private async Task OpenLibraryFiltersAsync()
    {
        if (_librarySource is null || _libraryOverlay is null || _libraryFilterOpening) return;
        _libraryFilterOpening = true;
        try
        {
            var options = await _librarySource.FiltersAsync(_lifetime.Token);
            if (_active && _entry.IsCurrent(Session.Client)) _libraryOverlay.OpenFilter(options);
        }
        catch (OperationCanceledException) when (_lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Library facets", ex);
            // The fixed Decade / Watch Status / Dynamic Range facets remain available offline.
            if (_active && _entry.IsCurrent(Session.Client)) _libraryOverlay.OpenFilter(null);
        }
        finally { _libraryFilterOpening = false; }
    }

    private async Task ChangeLibraryFilterAsync(LibraryBrowseFilter filter, bool restoreFilterFocus = false, Control? focusTarget = null,
        bool? alphabetFromCard = null)
    {
        if (_librarySource is null || !_active || !_entry.IsCurrent(Session.Client)) return;
        var previous = _librarySource.Query.Filter;
        if (alphabetFromCard is null && previous.NamePrefix == filter.NamePrefix
            && LibraryBrowsePreferences.Serialize(previous) == LibraryBrowsePreferences.Serialize(filter))
        {
            _libraryOverlay?.Update();
            return;
        }
        if (alphabetFromCard is not null)
        {
            // Jump holds focus while the old cards are replaced. A card opener enters the new grid at its first result.
            _libraryToolbar?.FocusJump();
            _libraryReloadFocus = alphabetFromCard == true ? null : _libraryToolbar?.JumpFocusTarget;
        }
        else
            _libraryReloadFocus = focusTarget ?? (restoreFilterFocus ? _libraryToolbar?.FilterFocusTarget : FocusManager.GetFocusedElement() as Control);
        _libraryAlphabetReturnIndex = null; // A new query no longer contains the card the rail was entered from.
        _librarySource.SetFilter(filter);
        if (!_librarySource.IsPersonal) LibraryBrowseSettings.Save(_entry.Client, _librarySource.Query);
        _libraryToolbar?.Update(filter);
        _libraryOverlay?.Update();
        SyncCards();
        _grid.Scroller?.ChangeView(null, 0, null, true);
        var reload = ReloadAsync();
        // Resetting the GridView's items moves focus out of its header; put it straight back on the
        // pill the change came from (TvLibraryBrowseControls.kt claims Filter before clearing).
        if (_libraryReloadFocus is { } target) FocusReloadTarget(target);
        await reload;
    }

    private bool FocusReloadTarget(Control target) => _libraryToolbar?.FocusPill(target) ?? target.Focus(FocusState.Programmatic);

    private async void OnErrorClearFiltersClick(object sender, RoutedEventArgs e)
    {
        if (_entry.Results.Error is null || _librarySource?.CanClearErrorFilters != true) return;
        // screens/library/TvLibraryDetailScreen.kt LibraryTab applies the empty facet selection,
        // including resetting Match Any and the per-visit prefix, then overwrites preserved filters.
        // The error action disappears on reload, so claim Filter rather than retaining a hidden button.
        await ChangeLibraryFilterAsync(_librarySource.Query.Filter.ApplyFacets(new()), restoreFilterFocus: true);
    }

    private async Task ClearLibraryFiltersFromEmptyAsync()
    {
        if (_librarySource is null || _libraryToolbar is not { } toolbar || !_active || !_entry.IsCurrent(Session.Client)) return;
        // TVLibraryGridView.swift:293-299 / TVLibraryGridViewModel.swift:160-165: clear the facets and the letter, keep
        // the sort, and hand focus to the control row's first pill, since the reload removes this button.
        var cleared = _librarySource.Query.Filter.ApplyFacets(new());
        if (cleared.NamePrefix == _librarySource.Query.Filter.NamePrefix
            && LibraryBrowsePreferences.Serialize(cleared) == LibraryBrowsePreferences.Serialize(_librarySource.Query.Filter))
        {
            // Nothing to clear (the empty-library probe failed): run the same query again, as tvOS's Clear does.
            toolbar.FocusSort();
            await ReloadAsync();
            return;
        }
        await ChangeLibraryFilterAsync(cleared, focusTarget: toolbar.SortFocusTarget);
    }

    partial void UpdateSourceState()
    {
        UpdatePersonalState();
        ErrorClearFiltersButton.Visibility = _entry.Results.Error is not null && _librarySource?.CanClearErrorFilters == true
            ? Visibility.Visible : Visibility.Collapsed;
        if (_librarySource is null) return;
        // TvPersonalScreens.kt keeps saved-list controls reachable even when a query fails, so the
        // viewer can undo a filter rather than being stranded with Retry for the same failed query.
        var collectionError = _librarySource.IsCollection && _entry.Results.LoadMoreError is not null;
        var available = !_entry.Results.Unavailable && !collectionError && (_librarySource.IsPersonal || _entry.Results.Error is null);
        if (available) Cards.Visibility = Visibility.Visible;
        if (collectionError)
        {
            // screens/library/TvLibraryCollectionDetailScreen.kt replaces the collection surface
            // with Retry for paging failures too, rather than leaving an unreachable footer error.
            Cards.Visibility = MoreErrorPanel.Visibility = Visibility.Collapsed;
            ErrorPanel.Visibility = Visibility.Visible;
        }
        _libraryOverlay?.Update(available);
        _libraryToolbar?.ShowJump(_libraryOverlay?.CanChooseLetter == true);
        if (!_librarySource.IsPersonal && !_librarySource.IsCollection)
            _libraryToolbar?.UpdateCount(_entry.Results.HasLoaded ? _librarySource.Total : null);
        if (!_librarySource.IsPersonal)
        {
            ErrorMessage.Text = _librarySource.IsCollection
                ? "Failed to load collection" : _entry.Results.Error ?? "Failed to load library";
        }
        if (_librarySource.IsCollection)
        {
            // screens/library/TvLibraryCollectionDetailScreen.kt itemCountLabel: the server total
            // includes TV-hidden books. Only report the visible count once all pages are exhausted.
            var state = _entry.Results;
            _libraryToolbar?.UpdateCount(state.HasLoaded && !state.IsLoading && !state.HasMore && state.Error is null
                && state.LoadMoreError is null ? _cards.Count : null);
        }
    }

    private bool OpenAlignedAlphabet(int? fromCard)
    {
        _libraryAlphabetReturnIndex = fromCard;
        _grid.CancelFocus();
        if (_libraryOverlay?.OpenAlphabet() == true) return true;
        _libraryAlphabetReturnIndex = null;
        return false;
    }

    partial void RestoreSourceFocus(ref bool handled)
    {
        if (_libraryOverlay?.IsOpen == true)
        {
            handled = true;
            return;
        }
        if (IsPersonalGrid && !IsInlinePersonalGrid && _entry.Results.Error is not null)
        {
            RestoreWhenReady(ErrorPanel, () => RetryButton.Focus(FocusState.Programmatic));
            handled = true;
            return;
        }
        if (_librarySource is null || _libraryToolbar is null) return;
        if (_librarySource.IsCollection && (_entry.Results.Error is not null || _entry.Results.LoadMoreError is not null))
        {
            RestoreWhenReady(ErrorPanel, () => RetryButton.Focus(FocusState.Programmatic));
            handled = true;
            return;
        }
        if (EmptyState.OffersClearFilters && _libraryReloadFocus != _libraryToolbar.JumpFocusTarget)
        {
            _libraryReloadFocus = null;
            RestoreWhenReady(EmptyState, EmptyState.FocusClearFilters);
            handled = true;
        }
        else if (_libraryReloadFocus is { } target)
        {
            _libraryReloadFocus = null;
            RestoreWhenReady(this, () => FocusReloadTarget(target));
            handled = true;
        }
        else if ((!_librarySource.IsPersonal && !_librarySource.IsCollection && _libraryInitialFocus) || _cards.Count == 0)
        {
            _libraryInitialFocus = false;
            RestoreWhenReady(this, () => (!IsInlinePersonalGrid && _entry.Results.Error is not null)
                || _entry.Results.Unavailable || FocusLibraryToolbar());
            handled = true;
        }
        else _libraryInitialFocus = false; // TvPersonalScreens.kt / TvLibraryCollectionDetailScreen.kt enter on the first card.
    }

    private bool FocusLibraryToolbar() => _libraryToolbar?.FocusSort() == true;

    internal bool ShowsLibrary(string libraryId, string? mediaScope) => _entry.IsCurrent(Session.Client)
        && _librarySource?.Query is { CollectionId: null } query && query.LibraryId == libraryId && query.MediaType == mediaScope;

    internal void FocusLibraryContent()
    {
        if (_entry is null) return;
        if (_entry.Source is LibraryCollectionsSource)
        {
            RestoreFocus();
            return;
        }

        // TvRecommendationsScreen.kt claimSavedListFocus waits for cards, then falls back to Sort
        // only after the initial request has finished (TvPersonalScreens.kt PersonalInlineGrid).
        if (IsInlinePersonalGrid && _cards.Count == 0)
        {
            if (!_entry.Results.IsLoading) _libraryToolbar?.FocusSort();
        }
        else if (_entry.Results.Error is not null) RetryButton.Focus(FocusState.Programmatic);
        else if (EmptyState.OffersClearFilters)
            RestoreWhenReady(EmptyState, EmptyState.FocusClearFilters);
        else if (_cards.Count > 0) FocusAt(Math.Clamp(_lastFocusedIndex, 0, _cards.Count - 1));
        else FocusLibraryToolbar();
    }

    internal bool IsAlphabetOpen => _libraryOverlay?.IsAlphabetOpen == true;

    public bool OnBack() => _libraryOverlay?.OnBack() == true;

    partial void CleanupSource()
    {
        _libraryOverlay?.Close(restore: false);
    }
}
