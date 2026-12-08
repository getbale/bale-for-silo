using Bale.Xbox.Controls;
using System.Collections.ObjectModel;
using Bale.Core.Browse;
using Bale.Core.People;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>TvPersonDetailScreen.kt / PersonDetailView.swift: portrait, identity/bio, and a filtered MediaGrid filmography.</summary>
public sealed partial class PersonPage : Page, IRestoresFocus
{
    private static readonly ArtworkWidths WorksArtwork = ArtworkWidths.Tv1080 with { Poster = 276 };
    private readonly ObservableCollection<CardView> _cards = [];
    private readonly MediaGrid _works;
    private readonly CardMenuHost _cardMenu;
    private readonly Rail _filterRail;
    private readonly CancellationTokenSource _lifetime = new();
    private PersonPageEntry _entry = null!;
    private List<PersonFilterView> _filters = [];
    private bool _active;
    private bool _pagingCheckQueued;
    private int _focusGeneration;
    private int _lastFocusedIndex;

    public PersonPage()
    {
        InitializeComponent();
        // PersonDetailView.swift:425-437: TVCatalogGrid's six columns of grid posters.
        _works = MediaGrid.Attach(Works, _cards, MediaGridSpec.Posters, routed: true);
        if (LayoutV2.Enabled)
        {
            ConfigureLayoutV2();
            LoadingRing.IsActive = false;
            LoadingRing.Visibility = Visibility.Collapsed;
        }
        _cardMenu = new CardMenuHost(this, Works, OpenWork, restoreGridCard: RestoreCardMenuFocus);
        _cardMenu.Changed += item => { if (item is CardView view) _entry.Works.UpdateCard(view.Card); };
        _works.CardFocused += (index, _) => _lastFocusedIndex = index;
        _works.ViewChanged += QueuePagingCheck;
        _filterRail = Rail.Attach(Filters);
        _filterRail.Pin = false;
        _filterRail.EntryItem = () => _filters.FirstOrDefault(filter => filter.Selected);
        Works.ContainerContentChanging += (_, _) => QueuePagingCheck();
        Works.SizeChanged += (_, _) => QueuePagingCheck();
        // Header focus is anchored explicitly; horizontal chip navigation cannot scroll the page.
        ((FrameworkElement)Works.Header).BringIntoViewRequested += (_, args) => args.Handled = true;
    }

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _active = true;
        _entry = e.Parameter as PersonPageEntry ?? new PersonPageEntry(e.Parameter as string ?? string.Empty);
        SetFilters();
        if (!_entry.FiltersLoaded)
        {
            // TvPersonDetailViewModel.kt: audiobook works wait for Settings › General › Show Audiobooks, before the chips load.
            _entry.ShowAudiobooks = TopMenuSettings.ShowAudiobooks(Session.Client);
            _ = LoadFiltersAsync();
        }
        if (_entry.Profile is null)
        {
            await LoadProfileAsync();
        }
        else
        {
            ShowProfile();
            SyncCards();
            UpdateWorks();
            // PageFrame restores return focus after layout, before revealing this page.
            if (!_entry.Works.HasLoaded) await LoadWorksAsync(_entry.Works.Begin(_entry.Works.Filter));
        }
    }

    private async Task LoadProfileAsync()
    {
        if (Session.Client is not { } client) return;
        LoadingRing.IsActive = !LayoutV2.Enabled;
        LoadingRing.Visibility = LayoutV2.Enabled ? Visibility.Collapsed : Visibility.Visible;
        LoadingSkeleton.Show(PersonLoadingTiles, LayoutV2.Enabled, tiles =>
        {
            var t = LayoutV2.Tokens;
            var logo = t.InfoBox.Logo;
            LoadingSkeleton.Shape(tiles, t.ContentLeft, logo.Top, logo.Height, logo.Height, logo.Height / 2);
            LoadingSkeleton.Line(tiles, t.ContentLeft + logo.Height + t.GapMedium,
                logo.Bottom - t.PageTitle.LineHeight, 60 * t.Unit, t.PageTitle);
        });
        ErrorPanel.Visibility = Visibility.Collapsed;
        try
        {
            var person = await client.People.GetAsync(_entry.PersonId, _lifetime.Token);
            if (!_active || _lifetime.IsCancellationRequested) return;
            _entry.Profile = person;
            ShowProfile();
            RestoreFilterFocus();
            await LoadWorksAsync(_entry.Works.Begin(_entry.Works.Filter));
        }
        catch (OperationCanceledException) when (_lifetime.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Person load", ex);
            if (_active)
            {
                ErrorPanel.Visibility = Visibility.Visible;
                var generation = ++_focusGeneration;
                FocusRetry.Until(ErrorPanel, () => !_active || generation != _focusGeneration || RetryButton.Focus(FocusState.Programmatic));
            }
        }
        finally
        {
            PersonLoadingTiles.Children.Clear();
            PersonLoadingTiles.Visibility = Visibility.Collapsed;
            LoadingRing.IsActive = false;
            LoadingRing.Visibility = Visibility.Collapsed;
        }
    }

    private void ShowProfile()
    {
        if (_entry.Profile is not { } person) return;
        PersonName.Text = person.Name;
        Initials.Text = person.Initials;
        Initials.Visibility = person.PhotoUrl is null ? Visibility.Visible : Visibility.Collapsed;
        if (LayoutV2.Enabled)
        {
            ShowLayoutV2Profile(person);
            return;
        }
        Portrait.Source = person.PhotoUrl is { } photo ? Artwork.Load(photo, width: 150) : null;
        var badges = person.Metadata(DateOnly.FromDateTime(DateTime.Today));
        Metadata.ItemsSource = badges.Select(text => new PersonBadgeView(text)).ToList();
        Metadata.Visibility = badges.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        Bio.Text = person.Bio ?? string.Empty;
        Bio.Visibility = person.Bio is null ? Visibility.Collapsed : Visibility.Visible;
        EmptyBio.Visibility = person.Bio is null ? Visibility.Visible : Visibility.Collapsed;
        ShowLoadedProfile();
    }

    private void ShowLoadedProfile()
    {
        Works.Visibility = Visibility.Visible;
        PersonLoadingTiles.Children.Clear();
        PersonLoadingTiles.Visibility = Visibility.Collapsed;
        LoadingRing.IsActive = false;
        LoadingRing.Visibility = ErrorPanel.Visibility = Visibility.Collapsed;
    }

    private async Task LoadFiltersAsync()
    {
        if (Session.Client is not { } client) return;
        try
        {
            var filters = await client.People.FiltersAsync(_entry.PersonId, TopMenuSettings.ShowAudiobooks(client), _lifetime.Token);
            if (!_active || _lifetime.IsCancellationRequested) return;
            var headerFocused = FilterButtons().Any(button => button.FocusState != FocusState.Unfocused);
            _entry.Filters = filters;
            _entry.FiltersLoaded = true;
            _entry.ShowAudiobooks = filters.Contains(PersonMediaFilter.Audiobooks);
            var changedFilter = !filters.Contains(_entry.Works.Filter);
            if (changedFilter)
            {
                await ApplyFilterAsync(PersonMediaFilter.All);
            }
            else
            {
                SetFilters();
                if (headerFocused) RestoreFilterFocus();
            }
        }
        catch (OperationCanceledException) when (_lifetime.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Person filters", ex);
        }
    }

    private void SetFilters()
    {
        _filters = _entry.Filters.Select(filter => new PersonFilterView(filter, filter == _entry.Works.Filter)).ToList();
        if (LayoutV2.Enabled) ShowKnownWorkCounts();
        _filterRail.Remembered = null;
        Filters.ItemsSource = _filters;
    }

    private void OnFilterLoaded(object sender, RoutedEventArgs e)
    {
        if (LayoutV2.Enabled && sender is ToggleButton filter)
            LayoutV2Pill.Attach(filter, V2PillTemplateSource.Template);
    }

    private async void OnFilterClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: PersonFilterView view })
        {
            await ApplyFilterAsync(view.Filter);
        }
    }

    private async Task ApplyFilterAsync(PersonMediaFilter filter)
    {
        if (filter == _entry.Works.Filter && _entry.Works.Error is null)
        {
            SetFilters();
            RestoreFilterFocus();
            return;
        }

        CancelRouterFocus();
        _lastFocusedIndex = _entry.ReturnItemIndex = 0;
        _entry.ReturnItemId = null;
        var request = _entry.Works.Begin(filter);
        _cards.Clear();
        SetFilters();
        RestoreFilterFocus();
        await LoadWorksAsync(request);
    }

    private async Task LoadWorksAsync(PersonWorksRequest request)
    {
        if (Session.Client is not { } client) return;
        UpdateWorks();
        try
        {
            var page = await client.People.WorksAsync(_entry.PersonId, request.Filter, WorksArtwork, request.Continuation,
                _entry.ShowAudiobooks, _lifetime.Token);
            if (_active && !_lifetime.IsCancellationRequested && _entry.Works.Apply(request, page))
            {
                SyncCards();
                UpdateWorks();
                QueuePagingCheck();
            }
        }
        catch (OperationCanceledException) when (_lifetime.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Person works", ex);
            if (_active && _entry.Works.Fail(request)) UpdateWorks();
        }
    }

    private void SyncCards()
    {
        // PersonDetailView.swift:423–441 uses TVCatalogGrid inside the content insets.
        _works.Measure(Root.ActualWidth > 0 ? Root.ActualWidth : Window.Current.Bounds.Width);
        foreach (var card in _entry.Works.Items.Skip(_cards.Count))
        {
            _cards.Add(_works.Card(card, "Filmography"));
        }
    }

    private void UpdateWorks()
    {
        var state = _entry.Works;
        if (LayoutV2.Enabled) UpdateLayoutV2Counts(state);
        else Count.Text = state.CountLabel ?? string.Empty;
        WorksLoading.IsActive = state.IsLoading && !LayoutV2.Enabled;
        WorksLoading.Visibility = WorksLoading.IsActive ? Visibility.Visible : Visibility.Collapsed;
        LoadingSkeleton.Show(WorksLoadingTiles, LayoutV2.Enabled && state.IsLoading && _cards.Count == 0, tiles =>
        {
            var t = LayoutV2.Tokens;
            LoadingSkeleton.Rows(tiles, LayoutV2.Poster, t.PersonFirstArtTop, t.GridRowPitch, t.PosterRadius);
        });
        EmptyWorks.Show(state.HasLoaded && !state.IsLoading && state.Error is null && _cards.Count == 0 ? MediaGridEmptyState.Filmography : null);
        WorksError.Text = state.Error ?? string.Empty;
        WorksError.Visibility = WorksRetryButton.Visibility = state.Error is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private void QueuePagingCheck()
    {
        if (!_active || _entry is null || _pagingCheckQueued || !_entry.Works.HasMore || _entry.Works.IsLoading || _entry.Works.Error is not null) return;
        _pagingCheckQueued = true;
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, async () =>
        {
            _pagingCheckQueued = false;
            if (!_active) return;
            if (SearchResults.IsNearEnd(_works.LastVisibleIndex(), _cards.Count) && _entry.Works.BeginMore() is { } request)
            {
                await LoadWorksAsync(request);
            }
        });
    }

    private async void OnWorksRetryClick(object sender, RoutedEventArgs e)
    {
        var request = _entry.Works.HasMore ? _entry.Works.BeginMore(retry: true) : _entry.Works.Begin(_entry.Works.Filter);
        if (request is null) return;
        if (!request.Append) _cards.Clear();
        // Hiding the footer retry cannot leave focus on a disabled/removed control.
        FocusSelectedFilter();
        await LoadWorksAsync(request);
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e) => await LoadProfileAsync();

    private IEnumerable<ToggleButton> FilterButtons() =>
        Filters.ItemsPanelRoot?.Children.OfType<DependencyObject>()
            .Select(container => FocusManager.FindFirstFocusableElement(container)).OfType<ToggleButton>() ?? [];

    private bool FocusSelectedFilter() => _filterRail.Focus();

    private void RestoreFilterFocus()
    {
        _works.CancelFocus();
        var generation = ++_focusGeneration;
        FocusRetry.Until(Filters, () => !_active || generation != _focusGeneration || FocusSelectedFilter());
    }

    private void OnHeaderFocus(object sender, RoutedEventArgs e) => _works.Scroller?.ChangeView(null, 0, null);

    private void FocusWorkAt(int index, Func<bool>? wanted = null, bool animate = false)
    {
        // A card request supersedes a pending filter restore, and falls back to the filter if the card never realizes.
        var generation = ++_focusGeneration;
        _works.FocusAt(index, () => _active && generation == _focusGeneration && wanted?.Invoke() != false, FocusSelectedFilter, animate);
    }

    private void OnWorkClick(object sender, ItemClickEventArgs e) => OpenWork(e.ClickedItem);

    private void OpenWork(object item)
    {
        if (item is not CardView view) return;
        _entry.ReturnItemId = view.Card.ContentId;
        _entry.ReturnItemIndex = _cards.IndexOf(view);
        var frame = Frame;
        if (frame.Navigate(typeof(DetailPage), new DetailLoadingEntry(view.Card.ContentId, view.Card.Type)) && frame.BackStack.Count > 0)
        {
            frame.BackStack[frame.BackStack.Count - 1] = new PageStackEntry(typeof(PersonPage), _entry, null);
        }
    }

    public void RestoreFocus()
    {
        var index = _cards.ToList().FindIndex(view => view.Card.ContentId == _entry.ReturnItemId);
        if (_entry.ReturnItemId is not null && _cards.Count > 0)
            FocusWorkAt(index >= 0 ? index : Math.Clamp(_entry.ReturnItemIndex, 0, _cards.Count - 1));
        else if (ErrorPanel.Visibility == Visibility.Visible)
        {
            var generation = ++_focusGeneration;
            FocusRetry.Until(ErrorPanel, () => !_active || generation != _focusGeneration || RetryButton.Focus(FocusState.Programmatic));
        }
        else RestoreFilterFocus();
    }

    private void OnRootSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (_entry is not null) SyncCards();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _active = false;
        _lifetime.Cancel();
        _entry.Works.StopLoading();
        BiographyReader.Hide();
        base.OnNavigatedFrom(e);
    }
}
