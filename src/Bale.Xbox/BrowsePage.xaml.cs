using System.Collections.ObjectModel;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI;
using Windows.UI.Core;
using Windows.UI.Xaml;
using Windows.System;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// A root screen: Home, or a library tab's Browse landing, drawn like Silo's Android TV app
/// (TvSkylineSectionFeed): a passive marquee previews the focused card above the server's rows, over
/// a wash tinted from that card's art.
/// </summary>
public sealed partial class BrowsePage : Page, IRestoresFocus, IPlaybackMenuTree
{
    public const string HomeParameter = "home";

    /// <summary>The For You tab: recommendation rows, laid out like Home (TvRecommendationsScreen).</summary>
    public const string ForYouParameter = "foryou";

    private bool _forYou;
    private bool _savedListFallbackPending;

    /// <summary>Marquee updates wait for focus to rest this long, so scrubbing a row doesn't thrash backdrops (guide §4.2).</summary>
    private static readonly TimeSpan MarqueeSettle = TimeSpan.FromMilliseconds(150);

    /// <summary>The logo slot's fixed height, so the block doesn't jump as art loads (TvFocusMarquee).</summary>
    private const double DefaultLogoSlotHeight = 84;

    private readonly DispatcherTimer _marqueeTimer = new() { Interval = MarqueeSettle };

    /// <summary>How long a marquee waits for its logo before showing the text title instead
    /// (TvFocusMarquee.kt MarqueeLogoGraceMs).</summary>
    private readonly DispatcherTimer _logoGrace = new() { Interval = TimeSpan.FromMilliseconds(700) };
    private CardView? _pendingMarquee;
    private CardView? _shownMarquee;
    private string? _libraryId;
    private string? _libraryMediaScope;
    private string? _libraryTitle;
    private bool _focusFirstRow;
    private bool _loading;
    private bool _isLoaded;
    private bool _updatingRows;
    private bool _returning;

    /// <summary>What Back returns to, fixed when the page started leaving (FixDepartFocus); null while the page is on screen.</summary>
    private BrowseFocusSnapshot? _departFocus;

    /// <summary>The remembered card a return is putting focus back on (RestoreCardFocus).</summary>
    private readonly ReturnFocusGuard _returnFocus = new();
    private bool _playingCard;
    private int _focusVersion;
    private readonly ObservableCollection<RowView> _rows = new();
    private readonly CardMenuHost _cardMenu;
    private MaskedArt? _art;
    private AmbientTint.WashAnimation? _wash;
    private Color? _tint;

    /// <summary>The last card focused anywhere on the page: where Down from the top bar returns.</summary>
    private (int Row, BrowseTileView Card)? _lastCard;

    private readonly TitleBlock? _defaultEditorial;
    private readonly VideoDetailsStrip? _defaultVideoDetails;
    private TitleBlock Editorial => _defaultEditorial!;
    private Image? MarqueeLogo => _defaultEditorial?.Logo;

    private DetailPreviewLayout? CompactDetail { get; } =
#if DEBUG_SERVER
        DebugLayoutPreview.CompactDetail;
#else
        null;
#endif

    private DetailFirstScreenLayout? CompactMarqueeLayout => CompactDetail?.Screen;

    private bool CompactMarquee => LayoutV2.Enabled || CompactMarqueeLayout is not null;

    public BrowsePage()
    {
        InitializeComponent();
        LoadingRing.RegisterPropertyChangedCallback(VisibilityProperty, (_, _) =>
        {
            bool loading = LoadingRing.Visibility == Visibility.Visible;
            LoadingRing.IsActive = loading && !LayoutV2.Enabled;
            LoadingSkeleton.Show(LoadingTiles, loading && LayoutV2.Enabled, tiles =>
            {
                LoadingSkeleton.Info(tiles, actions: false);
                if (_rows.FirstOrDefault() is not { } row) return;
                var tokens = LayoutV2.Tokens;
                LoadingSkeleton.Heading(tiles, tokens.FirstRowLine);
                var slots = LayoutV2.LandingSlots(row.Row.Shape);
                LoadingSkeleton.Row(tiles, slots, tokens.PersonFirstArtTop,
                    row.Row.Shape == CardShape.Landscape ? tokens.CardRadius : tokens.PosterRadius);
            });
        });
        if (LayoutV2.Enabled) LoadingRing.Opacity = 0;
        if (LayoutV2.Enabled)
        {
            UseLayoutRounding = false;
            LegacyEmptyMessage.Children.Clear();
            EmptyPanel.Children.Clear();
            EmptyPanel.Children.Add(LayoutV2.ScreenCentredMessage(EmptyTitle, EmptyMessage, RefreshButton, out _));
            LandingContent.Margin = new Thickness(0);
            RowsScroller.Margin = LayoutV2.TopGap(LayoutV2.Tokens.FirstRowLine);
            Rows.Padding = new Thickness(0, 0, 0, LayoutV2.Tokens.LandingViewportHeight);
        }
        if (CompactMarquee)
        {
            Background = null;
            Marquee.Visibility = Visibility.Collapsed;
            HeaderScrim.Visibility = Visibility.Collapsed;
        }
        else
        {
            _defaultEditorial = new TitleBlock();
            _defaultVideoDetails = new VideoDetailsStrip { Margin = new Thickness(0, -6, 0, 0) };
            Marquee.Children.Add(_defaultEditorial);
            Marquee.Children.Add(_defaultVideoDetails);
            _defaultEditorial.UseDefaultLandingLayout();
            InitializeDefaultMarqueeLogo(_defaultEditorial.Logo);
            DitheredGradient.Attach(HeaderScrim);
        }
        _cardMenu = new CardMenuHost(this, RowsScroller, OpenCard,
            view => IsHome ? _rows.FirstOrDefault(row => row.Cards.Contains(view))?.Row : null,
            landingReader: () => _forYou ? null : ShellPage.Current?.GetLandingReader(this));
        _cardMenu.Changed += OnCardChanged;
        _cardMenu.DismissedFromHome += OnHomeCardDismissed;
        _cardMenu.PlayRequested += OnCardPlayRequested;

        PlaybackMenus.Register(this);
        Rows.ItemsSource = _rows;
        // Home builds rows waiting off screen as scrolling reaches them (docs/ui-memory.md, "Virtualized Home return").
        RowsScroller.ViewChanging += OnRowsViewChanging;
        RowsScroller.ViewChanged += OnRowsViewChanged;
        Rows.LayoutUpdated += (_, _) => QueueHomeArtwork();
        // The tunnelling pass runs before the ListView can make its own geometric (sideways) move.
        RowsScroller.PreviewKeyDown += OnRowsKeyDown;
        RowsScroller.GettingFocus += OnRowsGettingFocus;
        RowsScroller.LostFocus += (_, _) =>
        {
            if (!IsHome && !_updatingRows && !_returning && !IsInRows(FocusManager.GetFocusedElement() as DependencyObject))
            {
                _focusVersion++;
            }
        };
        EmptyPanel.PreviewKeyDown += OnStateKeyDown;
        ErrorPanel.PreviewKeyDown += OnStateKeyDown;
        Loaded += OnLoaded;
        Unloaded += OnUnloaded;
        _marqueeTimer.Tick += (_, _) =>
        {
            _marqueeTimer.Stop();
            ShowMarquee(_pendingMarquee);
        };
    }

    private void InitializeDefaultMarqueeLogo(Image logo)
    {
        logo.ImageOpened += (_, _) =>
        {
            _logoGrace.Stop();
            logo.Opacity = 1;
            Editorial.HeadingGroup.Opacity = 0;
        };
        logo.ImageFailed += (_, _) => Editorial.HeadingGroup.Opacity = 1;
        _logoGrace.Tick += (_, _) =>
        {
            _logoGrace.Stop();
            if (logo.Opacity == 0)
            {
                Editorial.HeadingGroup.Opacity = 1;
            }
        };
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
#if DEBUG_SERVER
        DebugNoteLoaded();
#endif
        PlaybackMenus.Restore(ReattachTree);
        _isLoaded = true;
        // On screen again: what Back returns to follows focus from here.
        _departFocus = null;
        QueueSavedListFallback();
        if (CompactMarquee)
        {
            EnsureLandingHero();
            ResumeLibraryRecommendedLoad();
            AttachHomeLifecycle();
            return;
        }
        try
        {
#if DEBUG_SERVER
            // Re-entry ablation "tint" (docs/ui-memory.md): a returning Home recreates no wash and samples no tint.
            if (!DebugReentryOff("tint"))
#endif
            {
                _wash = new AmbientTint.WashAnimation(Wash);
                _wash.Show(_tint);
            }
#if DEBUG_SERVER
            // Re-entry ablation "backdrop": no Composition art graph, mask or backdrop decode on a returning Home.
            if (!DebugReentryOff("backdrop"))
#endif
            {
                _art = new MaskedArt(ArtBox);
                if (_shownMarquee?.Card.BackdropUrl is { } pending)
                {
                    _art.Show(pending);
                }
            }
        }
        catch (Exception ex)
        {
            // The marquee remains usable even if the optional Composition backdrop cannot load.
            Log.Error("Marquee backdrop", ex);
        }
        ResumeLibraryRecommendedLoad();
        AttachHomeLifecycle();
    }

    private void OnUnloaded(object sender, RoutedEventArgs e)
    {
        _ = ReleaseAfterFadeAsync();
    }

    private async Task ReleaseAfterFadeAsync()
    {
        // The frame keeps the outgoing XAML alive during the crossfade. A native Unloaded
        // notification during navigation must not empty the card sources in that presentation.
        await PageFrame.WhenPageTransitionsSettleAsync(Frame as PageFrame);
        if (IsLoaded) return;
        AttachLandingSynopsis(null);
#if DEBUG_SERVER
        ClearBottomHint();
#endif
        ReleaseBrowsePresentation();
        // Deliberate Bale memory measure (owner trial 2026-12-01); retain data and exact return state.
        DetachHomeTree();
    }

    private void ReleaseBrowsePresentation()
    {
        if (!_isLoaded) return;
        // Leaving without a card press (Back, the top bar's screens) fixes the return focus here.
        FixDepartFocus();
        SuspendLibraryRecommendedLoad();
        DetachHomeLifecycle();
        _isLoaded = false;
        _returning = _lastCard is not null;
        _focusVersion++;
        _marqueeTimer.Stop();
        _logoGrace.Stop();
        _art?.Dispose();
        _art = null;
        _wash?.Dispose();
        _wash = null;
    }

    public static string LibraryParameter(string libraryId, string libraryName) => $"library:{libraryId}:{libraryName}";

    protected override async void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        Log.Info("Browse: navigated to " + (e.Parameter as string ?? ""));
        var parameter = e.Parameter as string ?? HomeParameter;
        _forYou = parameter == ForYouParameter;
        _libraryId = null;
        _libraryMediaScope = null;
        _libraryTitle = null;
        if (e.Parameter is LibraryRecommendedEntry library)
        {
            _libraryId = library.LibraryId;
            _libraryMediaScope = library.MediaScope;
            _libraryTitle = library.Title;
        }
        else if (parameter.StartsWith("library:", StringComparison.Ordinal))
        {
            var parts = parameter.Split(new[] { ':' }, 3);
            _libraryId = parts[1];
            _libraryTitle = parts.Length > 2 ? parts[2] : "This library";
        }

        VisualStateManager.GoToState(this, _forYou ? "ForYou" : _libraryId is null ? "Home" : "Library", false);
        if (IsHome && ShellPage.Current is { } shell) _homeFocusMemory = shell.HomeFocusMemory;
#if DEBUG_SERVER
        // Re-entry experiment "shell-cache" (docs/ui-memory.md): a fresh shell's Home starts from the dropped Home's rows.
        if (DebugSeedHome()) return;
#endif
        await LoadAsync();
    }

    private async Task LoadAsync(bool refresh = false)
    {
        if (_libraryId is not null)
        {
            await LoadLibraryRecommendedAsync(refresh);
            return;
        }
        if (IsHome)
        {
            var request = refresh ? _homeState.RequestRefresh() : _homeState.BeginLoad();
            if (request is not null) await LoadHomeAsync(request);
            return;
        }
        if (_loading || Session.Client is not { } client)
        {
            return;
        }

        _loading = true;
        if (_rows.Count == 0)
        {
            VisualStateManager.GoToState(this, "LoadingState", false);
        }

        try
        {
            var rows = await client.Browse.LoadForYouAsync(LayoutV2.LandingArtwork);
            if (!ReferenceEquals(client, Session.Client) || (refresh && !_isLoaded))
            {
                return;
            }

            if (StoreDetachedRows(rows)) return;
            var restoreFocus = UpdateRows(rows, refresh);
            _savedListFallbackPending = _forYou && _rows.Count == 0;
            if (_savedListFallbackPending)
            {
                // TvRecommendationsScreen.kt chooses inline Watchlist only after a successful
                // load has no visible sections; neither loading nor an error is a fallback.
                ClearMarquee();
                QueueSavedListFallback();
                return;
            }
            if (_rows.Count == 0)
            {
                ShowEmpty(!refresh || restoreFocus);
                return;
            }

            VisualStateManager.GoToState(this, "ContentState", false);
            ShowMarquee((_lastCard?.Card as CardView) ?? _shownMarquee ?? _rows[0].Cards.OfType<CardView>().First(), refresh);
            if (refresh)
            {
                if (restoreFocus)
                {
                    RestoreCardFocus();
                }
            }
            else
            {
                // Entry focus: the first card of the first row, never replayed by a quiet refresh.
                _focusFirstRow = true;
                Rows.LayoutUpdated += OnRowsLayoutUpdated;
            }
        }
        catch (Exception ex)
        {
            Log.Error(_libraryId is null ? "Home load" : $"Library {_libraryId} load", ex);
            // TvHomeScreen.kt keeps the existing feed usable when a quiet refresh fails.
            if (_rows.Count == 0)
            {
                ShowError($"Couldn't load this page. {ex.Message}", focus: !refresh || IsInPage(FocusManager.GetFocusedElement() as DependencyObject));
            }
        }
        finally
        {
            _loading = false;
        }
    }

    private void QueueSavedListFallback()
    {
        if (!_savedListFallbackPending) return;
        // TvRecommendationsScreen.kt applies its fallback after entry. Defer out of Frame.Navigate
        // (a cached API response can finish synchronously), then let the shell fence stale pages.
        // A load completing under a profile route is retried on Loaded/RestoreFocus instead.
        _ = Dispatcher.RunAsync(CoreDispatcherPriority.Low, () =>
        {
            if (_savedListFallbackPending) ShellPage.Current?.ShowForYouWatchlistFallback(this);
        });
    }

    /// <summary>
    /// TvHomeScreen.kt refreshes on resume, after return focus lands. TvSkylineSectionFeed.kt resolves
    /// by section/card identity first, then the nearest surviving index, not the first card on Home.
    /// </summary>
    private bool UpdateRows(IReadOnlyList<MediaRow> rows, bool preserveFocus)
    {
        var focused = FocusManager.GetFocusedElement() as DependencyObject;
        var restoreFocus = preserveFocus && IsInPage(focused);
        var last = _lastCard;
        var remembered = IsHome ? null : RememberedTarget();
        // While Home has rows waiting to be built, a new row waits too; what the viewport shows is built below.
        var deferNew = IsHome && !AllRowsBuilt();
        if (IsHome) CancelStoredHomeFocus();
        _updatingRows = true;
        try
        {
            var index = 0;
            foreach (var row in rows.Where(row => row.Cards.Count > 0))
            {
                var existing = _rows.Skip(index).FirstOrDefault(view => view.Row.Id == row.Id);
                if (existing is null)
                {
                    // The compact preview puts For You's rows on the landing pages' 58 epx slot frame too.
                    _rows.Insert(index, new RowView(row, realize: !deferNew, useSlotLayout: !_forYou || CompactMarquee,
                        layout: LayoutV2.Enabled ? LayoutV2.Tokens : null, deferArtwork: IsHome));
                }
                else
                {
                    var oldIndex = _rows.IndexOf(existing);
                    if (oldIndex != index)
                    {
                        _rows.Move(oldIndex, index);
                    }

#if DEBUG_SERVER
                    // Re-entry ablation "notify": row and card models take the new data, bindings are not told.
                    DebugReentry.SilentBindings = DebugReentryOff("notify");
                    try { existing.Update(row); }
                    finally { DebugReentry.SilentBindings = false; }
#else
                    existing.Update(row);
#endif
                }

                index++;
            }

            while (_rows.Count > index)
            {
                _rows.RemoveAt(_rows.Count - 1);
            }

            if (IsHome || _rows.Count == 0)
            {
                _lastCard = null;
            }
            else if ((last is not null || restoreFocus)
                && BrowseFocus.Resolve(_rows.Select(row => row.Row).ToList(), remembered) is { } position)
            {
                var row = _rows[position.SectionIndex];
                RealizeRow(position.SectionIndex, "focus");
                var target = row.Cards[position.ItemIndex];
                row.LastFocused = target;
                _lastCard = (position.SectionIndex, target);
            }

            // This collection is the visible projection. Never write it back over Home's raw
            // populated sections: Settings still needs the rows that are locally hidden.

            // Existing rails outlive a refresh too; don't let their entry targets retain deleted cards.
            for (var i = 0; i < _rows.Count; i++)
            {
                // The rail view follows its cards itself (RailView.ItemsChanged); only the entry target is the page's.
                if (TreeModelView(i) is { } modelView) modelView.Remembered = _rows[i].LastFocused;
            }
        }
        finally
        {
            _updatingRows = false;
        }

        if (IsHome) _homeFocusMemory.ObserveRows(VisibleFocusRows());
        UpdateCompactLandingPadding();
        if (deferNew)
        {
            RealizeVisibleRows();
            QueueRowsAhead();
        }
        QueueHomeArtwork();
        return restoreFocus;
    }

    private BrowseReturnTarget? RememberedTarget() => _lastCard is { } last && last.Row < _rows.Count
        ? new(_rows[last.Row].Row.Id, last.Card.Key, last.Row, _rows[last.Row].Cards.IndexOf(last.Card)) : null;

    /// <summary>
    /// Entry focus: the first card of the first row (Skyline §6.1). Windows hands focus to the first
    /// focusable control (the top bar) before the rows exist, so keep trying on each layout pass until
    /// the card is in the tree and accepts focus.
    /// </summary>
    private void OnRowsLayoutUpdated(object? sender, object e)
    {
        if (!_focusFirstRow)
        {
            Rows.LayoutUpdated -= OnRowsLayoutUpdated;
            return;
        }

        if (!_isLoaded)
        {
            return;
        }

        if (TreeModelView(0) is { } view && view.FocusItem(view.Remembered, FocusState.Programmatic))
        {
            _focusFirstRow = false;
            Rows.LayoutUpdated -= OnRowsLayoutUpdated;
        }
    }

    private static T? FindChild<T>(DependencyObject parent) where T : DependencyObject
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            if (child is T match)
            {
                return match;
            }

            if (FindChild<T>(child) is { } nested)
            {
                return nested;
            }
        }

        return null;
    }

    private void OnCardFocus(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is ContentControl { Content: BrowseTileView view } item)
        {
            if (IsHome)
            {
                if (Rail.HasFocusWithin(item)) ApplyTileFocus(item, sender, focused: true);
                return;
            }
            ApplyTileFocus(item, sender, focused: true);
            if (!_returnFocus.Accepts(view))
            {
#if DEBUG_SERVER
                DebugNavigationHistory.Shared.Add("home", $"stray focus ignored row{(sender is FrameworkElement stray ? RowIndexOf(stray) + 1 : null)} card{((sender as FrameworkElement)?.DataContext as RowView)?.Cards.IndexOf(view)}");
#endif
                return;
            }
            // Focus positions this rail itself: an offset still waiting for the row's first layout must not pull it away.
            if (sender is FrameworkElement { DataContext: RowView focusedRow } && !_updatingRows && !_returning)
            {
                _pendingRowOffsets?.Remove(focusedRow.Row.Id);
            }
            if (_updatingRows || _returning)
            {
                return;
            }

            _focusVersion++;
            if (IsHome && !ReferenceEquals(_lastCard?.Card, view)) CancelHomePrefetch();
            QueueHomeArtwork();
            if (_rowsAheadHeld) ReleaseRowsAhead();
            if (sender is FrameworkElement row)
            {
                PinRow(row);
                if (RowIndexOf(row) is { } index)
                {
                    _lastCard = (index, view);
                }
            }

            // TvSkylineSectionFeed.kt: the end card moves return focus, but keeps the last media preview.
            if (view is CardView media)
            {
                _pendingMarquee = media;
                _marqueeTimer.Stop();
                _marqueeTimer.Start();
            }
        }
    }

    /// <summary>
    /// Up/Down move between rows the way Silo's TV rails do (TvMediaRow's focusRestorer): into the
    /// neighbouring row's last-focused card, or its first card on a first visit, instead of whichever
    /// card happens to sit nearest on screen.
    /// Up from the first row falls through to the top bar.
    /// </summary>
    private void OnRowsKeyDown(object sender, KeyRoutedEventArgs e)
    {
        // Focus/layout callbacks must not let an exception escape through the native input path.
        try
        {
            MoveBetweenRows(e);
        }
        catch (Exception ex)
        {
            Log.Error("Row navigation", ex);
        }
    }

    private void MoveBetweenRows(KeyRoutedEventArgs e)
    {
        var step = e.Key switch
        {
            VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => 1,
            VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => -1,
            _ => 0,
        };
        if (step == 0 || RowIndexOf(e.OriginalSource as DependencyObject) is not { } index)
        {
            return;
        }

        // TvSkylineSectionFeed.kt owns vertical handoffs. Consume even failed/edge moves so the
        // focus engine cannot turn Up/Down into a sideways move within this row (keyboard or pad).
        e.Handled = true;
        var targetIndex = index + step;
        if (targetIndex < 0)
        {
            // Landings have no focusable info box above the rows (ui-spec B.1): Up from the first row goes to the bar.
            ShellPage.Current?.FocusSelectedTab();
            return;
        }

        // TvLibraryDetailScreen.kt.RecommendedTab exposes a bottom Retry action for incomplete scoped shelves.
        if (step > 0 && targetIndex >= _rows.Count && LibraryRefillWarning.Visibility == Visibility.Visible)
        {
            LibraryRefillRetryButton.Focus(FocusState.Keyboard);
            return;
        }
        FocusRow(targetIndex);
    }

    private void FocusRow(int index, Func<bool>? stillCurrent = null)
    {
        if (IsHome || index < 0 || index >= _rows.Count) return;
        // Home moves through its focus memory (MoveStoredHomeFocus); other landings build a waiting row now and enter it once laid out.
        RealizeRow(index, "focus");
        QueueRowsAhead();
        bool TryFocus() => TryFocusRow(index);
        if (TryFocus()) return;
        var version = _focusVersion;
        FocusRetry.Until(Rows, () => stillCurrent?.Invoke() == false || version != _focusVersion || index >= _rows.Count || TryFocus());
    }

    private bool TryFocusRow(int index)
    {
        // A row not attached yet has no rail view: the caller retries on the next layout pass.
        if (TreeModelView(index) is not { } modelView) return false;
        // The rail view's extent is exact: a saved offset is placed at once and its card bound before it takes focus.
        RestoreModelOffset(_rows[index], modelView);
        return modelView.FocusItem(modelView.Remembered, FocusState.Keyboard, animate: true);
    }

    /// <summary>The index of the row holding <paramref name="element"/>.</summary>
    private int? RowIndexOf(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (VisualTreeHelper.GetParent(node) is Panel panel && panel == Rows.ItemsPanelRoot)
            {
                var index = Rows.IndexFromContainer(node);
                return index >= 0 ? index : null;
            }
        }

        return null;
    }

    /// <summary>
    /// Focus entering the rows from outside (Down from the top bar, Back to content) returns to the
    /// user's last-focused card, as Silo's Android TV shell does with its content focusRestorer
    /// ("card 7 of row 3"), instead of whichever card happens to sit under the tab.
    /// </summary>
    private void OnRowsGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            if (IsHome || _updatingRows || _lastCard is not { } last || IsInRows(args.OldFocusedElement) || !IsInRows(args.NewFocusedElement))
            {
                return;
            }

            if (TreeModelView(last.Row)?.ContainerFor(last.Card) is { } bound && !ReferenceEquals(bound, args.NewFocusedElement))
                args.TrySetNewFocusedElement(bound);
        }
        catch (Exception ex)
        {
            Log.Error("Restoring focus", ex);
        }
    }

    private bool IsInRows(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (node == Rows)
            {
                return true;
            }
        }

        return false;
    }

    private bool IsInPage(DependencyObject? element)
    {
        for (var node = element; node is not null; node = VisualTreeHelper.GetParent(node))
        {
            if (ReferenceEquals(node, this))
            {
                return true;
            }
        }

        return false;
    }

    private void OnRailLoading(FrameworkElement sender, object args)
    {
        // Set the shape's slot style before the first layout of its card containers.
        if (sender is MediaRail { DataContext: RowView row } shelf) ConfigureBrowseRail(shelf, row);
    }

    private void ConfigureBrowseRail(MediaRail shelf, RowView row)
    {
        // ui-spec §2.3 rule 7: every row draws from the Rust rail model (decided once, before the rail's first layout). For
        // You's v1 feed keeps its card sizes on a slot layout derived from them (HomeRowVirtualization.ForYouSlotLayout).
        shelf.UseModelView(LayoutV2.Enabled ? LayoutV2.LandingSlots(row.Row.Shape) : row.SlotLayout);
        if (LayoutV2.Enabled)
        {
            shelf.Margin = new Thickness(0, 0, 0, CompactRowBottomMargin);
            shelf.UseLayoutV2(LayoutV2.LandingSlots(row.Row.Shape));
        }
        else if (!row.FixedCards && shelf.SlotListStyle is { } slotStyle)
        {
            shelf.ListStyle = slotStyle;
        }
    }

    /// <summary>
    /// Each row is a <see cref="RailView"/> on the Rust rail model: Left/Right stop at its ends and the row remembers its
    /// last card (kept on the RowView, which outlives its recycled rail).
    /// </summary>
    private void OnRailLoaded(object sender, RoutedEventArgs e)
    {
        // A Home row still waiting to be built gets its rail when RealizeRow builds it.
        if (sender is not MediaRail { DataContext: RowView row } shelf) return;
        if (!shelf.IsAttached && row.IsRealized)
            AttachRail(shelf, row);
    }

    private void AttachRail(MediaRail shelf, RowView row)
    {
#if DEBUG_SERVER
        var started = DebugHomeReturnTiming.Shared.Now();
        // A Browse row's rail is attached once per built row: more on a return means the rows were rebuilt.
        DebugUiMemory.State.Count(DebugUiCounter.RailAttach);
#endif
        ConfigureBrowseRail(shelf, row);
        // Every Browse row draws in a rail view (ConfigureBrowseRail decided it before the first layout).
        if (shelf.AttachModel() is { } modelView) AttachModelRail(shelf, modelView, row);
#if DEBUG_SERVER
        DebugHomeReturnTiming.Shared.RecordRailAttach(started);
#endif
    }

    /// <summary>The focused row moves up to sit right under the marquee (heading-aligned in the compact preview).</summary>
    private void PinRow(FrameworkElement row)
    {
        if (RowIndexOf(row) is { } index && RowPinOffset(index) is { } top)
            RowsScroller.ChangeView(null, top, null);
    }

    private void OnCardBlur(object sender, RoutedEventArgs e)
    {
        if (e.OriginalSource is ContentControl { Content: BrowseTileView } item)
        {
            if (!IsHome || !Rail.HasFocusWithin(item)) ApplyTileFocus(item, sender, focused: false);
        }
    }

    private static void ApplyTileFocus(ContentControl item, object rail, bool focused)
    {
        // For You's v1 feed keeps the default glow it had on the stock list.
        double? glowOutset = rail is FrameworkElement { DataContext: RowView { FixedCards: false, SlotLayout: var layout } }
            ? layout == RailSlotLayout.HomeLandscape ? CardRailMetrics.HomeLandscapeGlowOutset : CardRailMetrics.GlowOutset
            : null;
        if (LayoutV2.Enabled) CardFocus.ApplyRingOnly(item, focused);
        else CardFocus.Apply(item, focused, horizontalGlowOutset: glowOutset);
        if (item.ContentTemplateRoot is FrameworkElement root && root.FindName("ExploreAll") is Control surface)
        {
            VisualStateManager.GoToState(surface, focused ? "Focused" : "Resting", false);
        }
    }

    /// <summary>TvHomeScreen.kt preserves episode selection; DetailPage resolves the episode to its series.</summary>
    private void OnCardClick(object sender, ItemClickEventArgs e) => OpenCard(e.ClickedItem);

    private void OpenCard(object item)
    {
        if (item is ExploreAllView explore && Session.Client is { } client)
        {
            PauseHomeForNavigation();
            ShellPage.Current?.Frame.Navigate(typeof(CatalogGridPage), new CatalogGridEntry(explore.Source, client));
        }
        else if (item is CardView { Card.Collection: { } collection, Card: var collectionCard } && Session.Client is { } owner)
        {
            // TvMainShell.openHomeCollection: on Home a server collection opens in its library and a personal one
            // on its own; TvLibraryDetailScreen opens both as its Collections tab does, in the page's scope.
            PauseHomeForNavigation();
            var source = _libraryId is { } libraryId
                ? LibraryCatalogSource.Collection(libraryId, _libraryMediaScope, collection.ToLibraryCollection(collectionCard.Title, collectionCard.ImageUrl), owner.LibraryBrowse)
                : LibraryCatalogSource.Collection(collection.LibraryId ?? string.Empty, null, collection.ToLibraryCollection(collectionCard.Title, collectionCard.ImageUrl), owner.LibraryBrowse);
            ShellPage.Current?.Frame.Navigate(typeof(CatalogGridPage), new CatalogGridEntry(source, owner));
        }
        else if (item is CardView { Card: var card })
        {
            PauseHomeForNavigation();
            if (CompactMarquee) ShellPage.Current?.OpenLandingDetail(card.ContentId, card.Type);
            else ShellPage.Current?.OpenDetail(card.ContentId);
        }
    }

    /// <summary>
    /// Continue Watching's Play/Resume (CardMenu.ForCard): the card's target starts on Auto tracks from its saved position.
    /// It is pushed over the shell the way Detail is, so Back from the player returns here with focus on the card.
    /// </summary>
    private async void OnCardPlayRequested(object item)
    {
        if (item is not CardView { Card: var card } || Session.Client is not { } client || _playingCard) return;
        _playingCard = true;
        var profile = client.ProfileId;
        try
        {
            var request = await CardPlayback.RequestAsync(client, card);
            // Detail, Back or a profile change while the target loaded owns the next screen: never push over it.
            if (!_isLoaded || !IsHome || !_homeActive || !ReferenceEquals(client, Session.Client) || client.ProfileId != profile) return;
            if (request is null)
            {
                ExitNotice.ShowShort(CardPlayback.LoadFailed);
                return;
            }

            PauseHomeForNavigation();
            ShellPage.Current?.OpenPlayer(request);
        }
        catch (Exception ex)
        {
            Log.Info($"Home play handoff type={ex.GetType().Name} hr=0x{unchecked((uint)ex.HResult):X8}");
            ExitNotice.ShowShort(CardPlayback.LoadFailed);
        }
        finally
        {
            _playingCard = false;
        }
    }

    private void OnCardChanged(object item)
    {
        if (item is not CardView view) return;
        // Keep duplicate appearances and the row snapshots in sync without replacing card containers.
        foreach (var row in _rows.Where(row => row.Row.Cards.Any(card => card.ContentId == view.Card.ContentId)))
        {
            row.Update(row.Row with { Cards = row.Row.Cards.Select(card => card.ContentId == view.Card.ContentId ? view.Card : card).ToList() });
        }

        if (IsHome)
        {
            _homeState.SetRows(_homeState.AvailableRows.Select(row => row with
            {
                Cards = row.Cards.Select(card => card.ContentId == view.Card.ContentId ? view.Card : card).ToList(),
            }).ToList());
            RememberHomeRows();
        }
        if (_shownMarquee?.Card.ContentId == view.Card.ContentId)
        {
            ShowFacts(view.Card);
            if (!CompactMarquee) ShowMarqueeBackdrop(view);
        }
    }

    private void OnHomeCardDismissed(MediaCard card)
    {
        var restore = IsInPage(FocusManager.GetFocusedElement() as DependencyObject);
        _homeState.SetRows(HomeCardDismissal.Remove(_homeState.AvailableRows, card));
        RememberHomeRows();
        UpdateRows(_homeState.Rows, preserveFocus: true);
        if (_rows.Count == 0)
        {
            ShowEmpty(restore);
            return;
        }

        ShowMarquee((_lastCard?.Card as CardView) ?? _shownMarquee ?? FirstCard(), refresh: true);
        if (!restore) return;
        if (IsHome) RestoreStoredHomeFocus();
        else RestoreCardFocus();
    }

    /// <summary>TvHomeScreen.kt defers its resume refresh until the shell has restored return focus.</summary>
    public void RestoreFocus()
    {
        if (CompactMarquee) EnsureLandingHero();
        if (IsHome)
        {
            _ = RestoreHomeFocusAsync();
            return;
        }
        RestoreTreeOffsets();
        // The shell has finished its initial focus pass; explicit restoration now owns the target.
        _returning = false;
        if (_savedListFallbackPending)
        {
            QueueSavedListFallback();
            return;
        }
        if (_lastCard is not null) RestoreCardFocus();
    }

    /// <summary>TvTopMenuBar.kt hands Down to the remembered content, never a geometric neighbour.</summary>
    internal void FocusContent()
    {
#if DEBUG_SERVER
        // The Home return breakdown's "focus" starts here (the return's first FocusContent; a no-op unless one is timed).
        DebugHomeReturnTiming.Shared.MarkFocusStart();
#endif
        _returning = false;
        if (_savedListFallbackPending)
        {
            QueueSavedListFallback();
            return;
        }
        if (EmptyPanel.Visibility == Visibility.Visible)
        {
            if (_libraryId is null) FocusStateButton(RefreshButton, EmptyPanel);
            else ShellPage.Current?.FocusSelectedTab();
        }
        else if (ErrorPanel.Visibility == Visibility.Visible)
        {
            FocusStateButton(RetryButton, ErrorPanel);
        }
        else if (_rows.Count > 0)
        {
            if (IsHome)
            {
#if DEBUG_SERVER
                if (_debugSkipCardFocus) return;
#endif
                RestoreStoredHomeFocus();
                return;
            }
            if (_lastCard is null)
            {
                RealizeRow(0, "focus");
                _lastCard = (0, _rows[0].Cards[0]);
            }
            RestoreCardFocus();
        }
    }

    /// <summary>The first row's first card, building that row if it is still waiting.</summary>
    private CardView? FirstCard()
    {
        if (_rows.Count == 0) return null;
        RealizeRow(0, "focus");
        return _rows[0].Cards.OfType<CardView>().FirstOrDefault();
    }

    private void RestoreCardFocus(bool preserveScroll = false)
    {
        if (IsHome) return;
#if DEBUG_SERVER
        if (_debugSkipCardFocus) return;
        // Re-entry ablation "rail" (docs/ui-memory.md): restore the card without re-pinning its rail or the page.
        preserveScroll |= DebugReentryOff("rail");
#endif
        if (_lastCard is { } target) RealizeRow(target.Row, "focus");
        var version = _focusVersion;
        // Until this card has focus, focus landing elsewhere in the rows (Windows' first-focus pick while the remembered
        // row has no containers yet) is neither remembered nor taken for the viewer moving on.
        var guard = _lastCard is { } wanted ? _returnFocus.Begin(wanted.Card) : 0;
        FocusRetry.Until(Rows, () =>
        {
            var done = TryRestore();
            if (done) _returnFocus.End(guard);
            return done;
        }, stopped: () => _returnFocus.End(guard));

        bool TryRestore()
        {
            // Don't steal focus if the user has moved again while containers were being laid out.
            if (version != _focusVersion || _lastCard is not { } last)
            {
                return true;
            }

            if (_isLoaded && TreeModelView(last.Row) is { } modelView)
            {
                return RestoreModelCardFocus(modelView, last.Row, last.Card, preserveScroll);
            }

            return false;
        }
    }

    /// <summary>Focus has settled on <paramref name="view"/>: fetch the marquee art and details of the two cards either side (HeroFocusPrefetchRadius).</summary>
    private void PrefetchAround(CardView view)
    {
        if (Rows.ItemsSource is not IEnumerable<RowView> rows || rows.FirstOrDefault(row => row.Cards.Contains(view)) is not { } row)
        {
            return;
        }

        var index = row.Cards.ToList().IndexOf(view);
        var detail = Session.Client?.Detail;
        for (var i = Math.Max(0, index - 2); i <= Math.Min(row.Cards.Count - 1, index + 2); i++)
        {
            // Details too: the marquee's cast line, and the page a press opens (an episode opens its series).
            if (row.Cards[i] is not CardView neighbour) continue;
            var card = neighbour.Card;
            // A collection card's id names no title (TvSkylineSectionFeed.kt fetchDetail); only its backdrop warms.
            if (!card.IsCollection) detail?.Preload(card.ContentId);
            if (card.Type == "episode" && card.SeriesId is { } series)
            {
                detail?.Preload(series);
            }

            if (i != index)
            {
                Artwork.Warm(card.BackdropUrl);
                Artwork.Warm(card.LogoUrl);
            }
        }
    }

    private void ShowMarquee(CardView? view, bool refresh = false)
    {
#if DEBUG_SERVER
        // Re-entry ablation "marquee": a returning Home keeps its marquee as it was (text, badges, logo, art, tint).
        if (DebugReentryOff("marquee")) return;
#endif
        if (view is null || (!refresh && ReferenceEquals(view, _shownMarquee)))
        {
            return;
        }

        _shownMarquee = view;
        PrefetchAround(view);
        var card = view.Card;
        if (CompactMarquee)
        {
            if (LandingHero(create: true) is { } hero)
            {
                hero.ShowLanding(card);
                AttachLandingSynopsis(hero);
            }
            _ = ShowDetailLineAsync(view.Key, card);
            return;
        }
        Editorial.Heading.Text = card.Title;
        ShowFacts(card);
        Editorial.SetOverview(card.Overview);
        Editorial.SetCredit(null);
        _ = ShowDetailLineAsync(view.Key, card);
        _defaultVideoDetails!.ShowBadges(card.SpecBadges);

        // A title with logo art waits briefly for it (decoded logos are kept in memory, and the
        // neighbours' are prefetched) before falling back to the text title, so moving along a row
        // doesn't flash text for a frame or two before every logo. A slow or broken logo still never
        // leaves the slot blank: the text appears after the grace period and the logo replaces it
        // whenever it lands.
        _logoGrace.Stop();
        var logoImage = Editorial.Logo;
        logoImage.Opacity = 0;
        logoImage.Source = null;
        Editorial.HeadingGroup.Opacity = card.LogoUrl is null ? 1 : 0;
        const double logoHeight = DefaultLogoSlotHeight;
        Editorial.TitleContainer.Height = card.LogoUrl is null ? double.NaN : logoHeight;
        if (card.LogoUrl is { } logo)
        {
            logoImage.Height = logoHeight;
            var image = Artwork.LoadKept(logo, (int)Math.Ceiling(logoHeight), out var ready);
            logoImage.Source = image;
            if (ready)
            {
                logoImage.Opacity = 1;
            }
            else
            {
                _logoGrace.Start();
            }
        }

        ShowMarqueeBackdrop(view);
    }

    private void ShowMarqueeBackdrop(CardView view)
    {
        if (view.Card.BackdropUrl is { } backdrop)
        {
            // TvRootHeroBackdrop.kt crossfades the old art into its replacement, never via black.
            _art?.Show(backdrop);
#if DEBUG_SERVER
            if (!DebugReentryOff("tint"))
#endif
            _ = TintFromAsync(view, backdrop);
        }
        else
        {
            _art?.Hide();
            _tint = null;
            _wash?.Show(null);
        }
    }

    private void ShowFacts(MediaCard card)
    {
        if (CompactMarquee)
            LandingHero()?.ShowLanding(card);
        else
            Editorial.SetMetadata(card.ContentRating, card.MarqueeFacts,
                card.Rating is { } score ? (DisplayRating[])[score] : [], card.Genre is { } genre ? (string[])[genre] : []);
    }

    /// <summary>The credit arrives with the title's detail, which the card's neighbours already preloaded.</summary>
    private async Task ShowDetailLineAsync(string key, MediaCard card)
    {
        if (Session.Client is not { } client || card.IsCollection)
        {
            return;
        }

        try
        {
            var detail = await client.Detail.GetAsync(card.ContentId);
            if (_shownMarquee?.Key != key || !ReferenceEquals(client, Session.Client)) return;
            if (!CompactMarquee)
            {
                Editorial.SetCredit(detail.MarqueeLine);
                return;
            }

            var episode = detail.Type == "episode";
            LandingHero()?.EnrichLanding(card.ContentId, episode ? HeroMetadata.FromEpisode(detail, null) : null, detail.CreditLine);
            if (detail.SeriesEntry is { } entry)
            {
                var parent = await client.Detail.GetAsync(entry.SeriesId);
                if (_shownMarquee?.Key == key && ReferenceEquals(client, Session.Client) && parent.IsSeries)
                    LandingHero()?.EnrichLanding(card.ContentId, episode ? HeroMetadata.FromEpisode(detail, parent) : null, parent.CreditLine);
            }
        }
        catch (Exception)
        {
            // Keep any credit already shown when enrichment is unavailable.
        }
    }

    /// <summary>Outlined badges built in code: resources can't be looked up from code under AOT, so colours are literal here.</summary>
    private Task TintFromAsync(CardView view, Uri backdrop)
    {
        // The host's tint recipe outlives dropped card models during playback; capture identity only.
        var key = view.Key;
        AmbientTint.Apply(Wash, backdrop, tint =>
        {
            if (_shownMarquee is not { } current || current.Key != key || current.Card.BackdropUrl != backdrop) return;
            _tint = tint;
            _wash?.Show(tint);
        });
        return Task.CompletedTask;
    }

    private CompactHeroLayer? LandingHero(bool create = false) =>
        (ShellPage.Current?.Frame as PageFrame)?.GetLandingHero(this, create);

    private void EnsureLandingHero()
    {
        if (_shownMarquee is not { } shown) return;
        if (LandingHero() is { } existing)
        {
            AttachLandingSynopsis(existing);
            return;
        }
        if (LandingHero(create: true) is not { } hero) return;
        hero.ShowLanding(shown.Card);
        AttachLandingSynopsis(hero);
        _ = ShowDetailLineAsync(shown.Key, shown.Card);
    }

    private void ClearMarquee()
    {
        AttachLandingSynopsis(null);
        if (CompactMarquee) (ShellPage.Current?.Frame as PageFrame)?.ClearLandingHero(this);
        _focusFirstRow = false;
        Rows.LayoutUpdated -= OnRowsLayoutUpdated;
        _marqueeTimer.Stop();
        _logoGrace.Stop();
        _shownMarquee = _pendingMarquee = null;
        _art?.Hide();
        _tint = null;
        _wash?.Show(null);
    }

    private void ShowEmpty(bool focus)
    {
        ClearMarquee();
        // TvHomeScreen.kt: an empty feed is not an error, and has its own Refresh action.
        EmptyTitle.Text = _forYou ? "No recommendations yet" : _libraryId is null ? HomeFeedback.EmptyTitle : $"{_libraryTitle} is empty.";
        EmptyMessage.Text = _forYou ? "Watch a few titles and check back."
            : _libraryId is null ? HomeFeedback.EmptyMessage : string.Empty;
        RefreshButton.Content = HomeFeedback.RefreshLabel;
        if (IsHome && _homeState.SectionsHiddenByPreference)
        {
            EmptyTitle.Text = HomeFeedback.HiddenTitle;
            EmptyMessage.Text = HomeFeedback.HiddenMessage;
            RefreshButton.Content = HomeFeedback.OpenSettingsLabel;
        }
        EmptyMessage.Visibility = RefreshButton.Visibility = _libraryId is null ? Visibility.Visible : Visibility.Collapsed;
        VisualStateManager.GoToState(this, "Empty", false);
        if (focus && _libraryId is null)
        {
            FocusStateButton(RefreshButton, EmptyPanel);
        }
    }

    private void ShowError(string message, bool focus)
    {
        ClearMarquee();
        ErrorText.Text = message;
        RetryButton.Content = HomeFeedback.RetryLabel;
        VisualStateManager.GoToState(this, "Error", false);
        if (focus)
        {
            FocusStateButton(RetryButton, ErrorPanel);
        }
    }

    private void FocusStateButton(Control button, FrameworkElement panel)
    {
        var version = _focusVersion;
        FocusRetry.Until(this, () => version != _focusVersion || panel.Visibility != Visibility.Visible
            || (IsHome && _isLoaded && !CanFocusHome) || (_isLoaded && button.Focus(FocusState.Programmatic)));
    }

    private void OnStateKeyDown(object sender, KeyRoutedEventArgs e)
    {
        switch (e.Key)
        {
            case VirtualKey.Up:
            case VirtualKey.GamepadDPadUp:
            case VirtualKey.GamepadLeftThumbstickUp:
                // TvHomeEmptyState's focus claim must not pull the viewer back after Up to the bar.
                _focusVersion++;
                ShellPage.Current?.FocusSelectedTab();
                e.Handled = true;
                break;
            case VirtualKey.Down:
            case VirtualKey.Left:
            case VirtualKey.Right:
            case VirtualKey.GamepadDPadDown:
            case VirtualKey.GamepadDPadLeft:
            case VirtualKey.GamepadDPadRight:
            case VirtualKey.GamepadLeftThumbstickDown:
            case VirtualKey.GamepadLeftThumbstickLeft:
            case VirtualKey.GamepadLeftThumbstickRight:
                e.Handled = true;
                break;
        }
    }

    private async void OnRetryClick(object sender, RoutedEventArgs e)
    {
        if (IsHome && _homeState.SectionsHiddenByPreference && ReferenceEquals(sender, RefreshButton))
        {
            ShellPage.Current?.OpenSettings();
            return;
        }
        await LoadAsync();
    }
}
