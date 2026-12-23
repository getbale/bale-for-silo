using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.ApplicationModel;
using Windows.Graphics.Display;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Every title's Detail page (ui-pages B.1 Detail; "Other item types", decisions #42), as far as it is the Xbox's. Rust holds
/// the page and decides what it reads, writes and shows (<see cref="TitlePage"/>, which lives in the page's
/// <see cref="RustDetailEntry"/>); native/bale-ui draws it and moves focus. This opens bale_ui, tells the title's page what
/// happens and is its view (RustDetailPage.View.cs), starts the player and opens other pages (RustDetailPage.Open.cs), and has
/// the panels over the page (RustDetailPage.More.cs). A failed open of the Rust page shows ST-6's "This page couldn't open" with
/// Retry (RustPageFailure).
/// </summary>
public sealed partial class RustDetailPage : Page, IBackHandler, IRestoresFocus, IRustSurface, ITitlePageView
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private RustDetailEntry _entry = new(string.Empty);
    // The entry's page while this is its view: null once the viewer has left, though this one may still be fading out.
    private TitlePage? _page;
    // Back builds another view: this one never comes back.
    private bool _wasLeft;
    private ContainerVisual? _container;

    private RustPageLayer? _layer;
    private readonly RustPageFailure _failure;
    // The Rust page opens only once the page has a size (its first Root.SizeChanged).
    private bool _waitingForSize;

    RustPageLayer? IRustSurface.RustLayer => _layer;
    private RustUi? _rust;
    private CancellationTokenSource? _life;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;

    private readonly RustCardMenuHost _cardMenu;
    private RustDetailSubject _focused = RustDetailSubject.None;
    private readonly SeasonTabDwell _dwell = new();
    private readonly DispatcherTimer _dwellTimer = new() { Interval = TimeSpan.FromMilliseconds(SeasonTabDwell.Milliseconds) };
    private readonly TitleReadAhead _ahead;

    public RustDetailPage()
    {
        InitializeComponent();
        _failure = new RustPageFailure(Root, Host, () => OnLoaded(this, new RoutedEventArgs()));
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
        _dwellTimer.Tick += OnSeasonDwell;
        _ahead = new TitleReadAhead(_ => ReadAhead());
        InitPanels();
        _cardMenu = new RustCardMenuHost(this, Root, Host, () => _rust, FocusedCardTarget);
    }

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    public void RestoreFocus()
    {
        if (_failure.Focus()) return;
        Host.Focus(FocusState.Programmatic);
    }

    public bool OnBack() => PanelBack() || Environment.TickCount64 - _usedBackAt < SamePressMs;

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
#if DEBUG_SERVER
        DebugDetailOpenTiming.Shared.At("navigatedTo");
#endif
        // The TV may have changed since launch: refresh before any selector or readout picks a version.
        PlaybackClaims.RefreshVersionMatch();
        // The frame keeps the entry: Back brings this page's own one.
        if (e.Parameter is RustDetailEntry entry) _entry = entry;
        _entry.TakeReturn();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        _wasLeft = true;
        Leave();
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null || _waitingForSize || _wasLeft) return;
        if (Root.ActualWidth < 1 || Root.ActualHeight < 1)
        {
            // Never open the Rust page before the page has a size: it would lay out at 0 x 0.
            _waitingForSize = true;
            Root.SizeChanged += OnFirstSize;
            return;
        }
        var compositor = Window.Current.Compositor;
        _container = compositor.CreateContainerVisual();
        var container = _container;
        _rust = RustPageFailure.Open(() => RustUi.OpenDetail(compositor, container, (float)Host.ActualWidth,
            (float)Host.ActualHeight, PixelScale, OnDetailEvent));
        if (_rust is null)
        {
            // behavior-spec ST-6: "This page couldn't open" with Retry, which opens the Rust page again in place.
            _container?.Dispose();
            _container = null;
            _failure.Show();
            return;
        }
        _failure.Hide();
        _layer = RustPageLayer.Attach(Host, _container);
        Host.Title = "Detail";
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        _rust.SetFocused(false);
        Host.Focus(FocusState.Programmatic);
        _life = new CancellationTokenSource();
        if (Session.Client is not { } client || _entry.ContentId.Length == 0) return;
#if DEBUG_SERVER
        _ = DebugTimeReadAsync(client);
#endif
        _page = _entry.Show(client, this);
        _ = LoadAudioPolicyAsync(client, _life.Token);
    }

    private void OnFirstSize(object sender, SizeChangedEventArgs e)
    {
        if (e.NewSize.Width < 1 || e.NewSize.Height < 1) return;
        Root.SizeChanged -= OnFirstSize;
        _waitingForSize = false;
        if (!IsLoaded) return;
        OnLoaded(this, new RoutedEventArgs());
    }

    /// <summary>
    /// The title's page stays as it is, for Back. Nothing this view still waits for (a title to play, a person) opens anything now.
    /// </summary>
    private void Leave()
    {
        _page?.Detach();
        _page = null;
        StopDwell();
        _ahead.Focus(-1);
    }

    private void Close()
    {
        if (_waitingForSize)
        {
            Root.SizeChanged -= OnFirstSize;
            _waitingForSize = false;
        }
        Leave();
        _failure.Hide();
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        _life?.Cancel();
        _life?.Dispose();
        _life = null;
        _layer?.Detach();
        _layer = null;
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        Host.Clear();
    }

    private void OnDetailEvent(RustUi.DetailEventKind kind, int first, int second, string text, RustDetailSubject subject)
    {
        if (_page is not { } page) return;
        switch (kind)
        {
            case RustUi.DetailEventKind.Card:
                if (subject is { Row: { } row, Item: { } item }) OpenCard(page, row, item);
                break;
            case RustUi.DetailEventKind.WantPictures:
                DeliverPictures(page, RustGridCards.PictureKeys(text));
                break;
            case RustUi.DetailEventKind.Focus:
                Host.FocusChanged(first < -1 ? -1 : 0, subject.Name);
                OnFocusMoved(page, subject);
                break;
            case RustUi.DetailEventKind.Action:
                RunAction(page, text);
                break;
            case RustUi.DetailEventKind.Synopsis:
                OpenReader(page);
                break;
            case RustUi.DetailEventKind.Button:
                page.Retry();
                break;
            case RustUi.DetailEventKind.Tab:
                StopDwell();
                if (subject.Tab is { } season) page.Tell(new TitlePageEvent.Chosen(season));
                break;
            case RustUi.DetailEventKind.Edge:
                page.Tell(new TitlePageEvent.Edge(first < 0 ? "left" : "right"));
                break;
        }
    }

    private void OnFocusMoved(TitlePage page, RustDetailSubject subject)
    {
        _focused = subject;
        page.Tell(new TitlePageEvent.Focus(subject.Row, subject.Item, subject.Column ?? 0, subject.Slot ?? 0, subject.Action,
            subject.Tab, subject.Synopsis));
        StopDwell();
        _ahead.Focus(subject.Item is null ? -1 : subject.Column ?? 0);
        if (subject.Tab is not { } season) return;
        // PM-Series-2: a season's tab shows its season once focus has rested on it.
        _dwell.Begin(season, Environment.TickCount64);
        _dwellTimer.Interval = TimeSpan.FromMilliseconds(SeasonTabDwell.Milliseconds);
        _dwellTimer.Start();
    }

    private void OnSeasonDwell(object? sender, object e)
    {
        _dwellTimer.Stop();
        if (_page is not { } page || _focused.Tab is not { } season) return;
        var now = Environment.TickCount64;
        if (_dwell.Take(season, now) is not null)
        {
            page.Tell(new TitlePageEvent.Rested(season));
        }
        else if (_dwell.Remaining(now) is > 0 and var remaining)
        {
            _dwellTimer.Interval = TimeSpan.FromMilliseconds(remaining);
            _dwellTimer.Start();
        }
    }

    private void StopDwell()
    {
        _dwell.Cancel();
        _dwellTimer.Stop();
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyDown(e)) return;
        _leaving = false;
        // FR-10: the viewer moves, so the focus a return still waits to put back is dropped.
        if (XamlFocusRouter.Direction(e.OriginalKey) is not null) _page?.Tell(new TitlePageEvent.Key());
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveUp:
                // TB-9: Up from the first zone goes to the back bar; Down from it comes back (BackBar.TryDirection).
                BackBar.FocusFor(this);
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack: back to the page Detail was opened from).
                _leaving = true;
                break;
        }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyUp(e)) return;
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();
}
