using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Layout;
using Bale.Core.Native;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.ApplicationModel;
using Windows.Foundation;
using Windows.Graphics.Display;
using Windows.System;
using Windows.UI.Composition;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// The XAML side of every page whose logic is Rust: the grid pages (History, Watchlist, Favorites, a row's Explore all, a
/// Collection, a library's Collections and Browse), the page of every title, a person's page, Search, the Calendar, Home, a
/// library's Recommended, For You, Requests, the page of a title that can be requested, Who's watching with a profile's form and
/// its pictures, Settings, Customize Home, Accounts, Change account and sign-in. What they load, remember and do is
/// native/bale-app's, and native/bale-ui draws them; this page gives them a place, keys, focus and Narrator, and does what they
/// ask for (host.rs's <c>Request</c>). A failed open shows the error state (RustPageFailure, behavior-spec ST-6).
/// </summary>
public sealed partial class RustAppPage : Page, IBackHandler, IRestoresFocus, IRustSurface
{
    /// <summary>A system Back this soon after the page used a Back key is the same press.</summary>
    private const long SamePressMs = 500;

    private readonly RustPageFailure _failure;
    private readonly RustCardMenuHost _cardMenu;
    private RustAppEntry? _entry;
    private RustUi? _rust;
    private ContainerVisual? _container;
    private RustPageLayer? _layer;
    // Made when first opened.
    private OverlayMenuPanel? _menu;
    // Left is the page's while the menu is open.
    private bool _menuTakesLeft;
    // A long text over the page (the shell's reader for a page under its bar), and a question before something that can't
    // be undone; made when first opened.
    private SkylineModalDialog? _reader;
    private SkylineModalDialog? _question;
    /// <summary>Whose settings the page was given as the known ones (PlaybackSettingsFeed.KnownArtwork).</summary>
    private int _artworkGeneration;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;
    // Back builds another view: this one never comes back, though it may still be fading out.
    private bool _wasLeft;

    public RustAppPage()
    {
        InitializeComponent();
        _failure = new RustPageFailure(Root, Host, () =>
        {
            OnLoaded(this, new RoutedEventArgs());
            Enter();
        });
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        Host.SizeChanged += (_, e) =>
        {
            _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
            // A page that had no size when it was loaded.
            if (WaitsForSize && _rust is null && IsLoaded && !_failure.IsShown) OnLoaded(this, new RoutedEventArgs());
        };
        Host.KeyDown += OnHostKey;
        Host.KeyUp += OnHostKeyUp;
        Host.GotFocus += (_, _) => _rust?.SetFocused(true);
        Host.LostFocus += (_, _) => _rust?.SetFocused(false);
#if DEBUG_SERVER
        Host.LosingFocus += (_, e) =>
        {
            if (e.NewFocusedElement is FrameworkElement { Name: "RustShellFocus" })
                DebugNavigationHistory.Shared.Add("focus", $"grid host losing focus to RustShellFocus state={e.FocusState} dir={e.Direction} input={e.InputDevice}");
        };
#endif
        _cardMenu = new RustCardMenuHost(this, Root, Host, () => _rust, FocusedCard);
        InitWarning();
    }

    RustPageLayer? IRustSurface.RustLayer => _layer;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>In the shell's own frame (For You's saved lists, a library's Collections, Requests), under its top bar.</summary>
    private bool Inline => _bar is null && ShellPage.Current is { } shell && !ReferenceEquals(Frame, shell.Frame);

    // ---- On and off the screen

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _entry = e.Parameter as RustAppEntry;
        if (_entry?.Title is { } title) OnNavigatedToTitle(title);
        // A title's own backdrop is all there is behind it.
        else AccentGradient.Attach(Root);
        if (_entry is not { HasOwnBar: true } own) return;
        AddBar(hasBack: own.Kind is RustAppEntry.ProfileEditorKind or RustAppEntry.ProfilePictureKind);
        // Until the page says that it has something to draw.
        if (ShowsProfiles && own.Made is null) SetCover("start");
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _menu?.Hide();
        _reader?.Hide();
        _question?.Hide();
        _consent?.Hide();
        _signOut?.Hide();
        _link?.Hide();
        _countsRead?.Cancel();
        OnNavigatedFromProfiles(e);
        _wasLeft = true;
        _headStart = null;
        base.OnNavigatedFrom(e);
    }

    /// <summary>A title's page and those of the profiles never open before they have a size.</summary>
    private bool WaitsForSize => _entry is { Title: not null } or { HasOwnBar: true };

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null || _entry is null) return;
        // Such a page never opens once it was left either; Host.SizeChanged comes back here.
        if (WaitsForSize && (_wasLeft || Host.ActualWidth < 1 || Host.ActualHeight < 1)) return;
        var entry = _entry = _entry.For(Session.Client);
#if DEBUG_SERVER
        if (entry.Title is { } timed) _ = DebugTimeReadAsync(entry.Client, timed);
#endif
        // First: another thread can change the list while the page opens.
        FollowSaved(entry);
        var compositor = Window.Current.Compositor;
        var container = _container = compositor.CreateContainerVisual();
        _rust = RustPageFailure.Open(() => RustUi.OpenApp(() => entry.Page, Attach(entry), compositor, container, (float)Host.ActualWidth,
            (float)Host.ActualHeight, PixelScale, OnRequest));
        if (_rust is null)
        {
            _container.Dispose();
            _container = null;
            LeaveSaved();
            SetCover("none");
            // The page can't say it. What Back does without it: OnBack.
            if (_bar is { } bar && entry.IsNobodys) bar.ShowBack = Frame.CanGoBack;
            _failure.Show();
            return;
        }
        _failure.Hide();
        entry.Title?.GaveReturn();
        _layer = RustPageLayer.Attach(Host, container);
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        if (entry.Kind == RustAppEntry.SettingsKind) FollowConnection();
        if (!entry.PlacesFocus) RestoreFocus();
        else _rust.SetFocused(Host.FocusState != FocusState.Unfocused);
    }

    private byte[] Attach(RustAppEntry entry)
    {
        if (entry.IsNobodys) return AttachSaved(entry, Frame.CanGoBack);
        KnownArtwork? artwork = null;
        var time = entry.ShowsTimes ? LocalTime.Of(TimeZoneInfo.Local, CultureInfo.CurrentUICulture.DateTimeFormat) : null;
        var xbox = entry.Kind == RustAppEntry.SettingsKind ? OnThisXboxOf(entry.Client) : null;
        if (entry.ReadsArt)
        {
            artwork = entry.Client.Settings.KnownArtwork();
            _artworkGeneration = artwork.Generation;
        }
        return AppPage.Attach(entry.IsCurrent(Session.Client), MenuCardOverlays.Current, entry.Client.LibraryBrowse.RatingSources.Shown,
            RustUi.AccentTextArgb(), ProfileAccent.Mark, NumberFormatInfo.CurrentInfo, DateOnly.FromDateTime(DateTime.Today),
            TopMenuSettings.ShowAudiobooks(entry.Client), time, artwork,
            entry.Title is { } title ? Playback(entry.Client, title) : null,
            entry.Title is null ? null : new DateTimeOffset(DateTime.Today.AddDays(1)).ToUnixTimeSeconds(), LastViewerOf(entry), xbox);
    }

    private void Close()
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
        LeaveSettings();
        LeaveSaved();
        LeaveSignIn();
        HideOverShell();
        LeaveMenu();
        _rest?.Stop();
        _reader?.Hide();
        ShowWarning(null, canReach: false);
        LeaveCoverError();
        LeaveNotice();
        _accountRead?.Cancel();
        _layer?.Detach();
        _layer = null;
        _rust?.Dispose();
        _rust = null;
        _container?.Dispose();
        _container = null;
        Host.Clear();
    }

    private void OnSuspending(object sender, SuspendingEventArgs e) => _rust?.Suspend();

    private void OnResuming(object? sender, object e) => _rust?.Resume();

    // ---- What the page asks for

    private void OnRequest(JsonElement request)
    {
        if (_entry is not { } entry) return;
        switch (request.GetProperty("request").GetString())
        {
            case "page":
                Host.Title = Text(request, "title")!;
                break;
            case "names":
                Host.SetItems(request.GetProperty("names").EnumerateArray().Select(name => name.GetString()!), request.GetProperty("append").GetBoolean());
                break;
            case "focused":
                Host.FocusChanged(request.GetProperty("index") is { ValueKind: JsonValueKind.Number } index ? index.GetInt32() : -1, Text(request, "name")!);
#if DEBUG_SERVER
                if (entry.Kind is RustAppEntry.SettingsKind or RustAppEntry.HomeSectionsKind or RustAppEntry.AccountsKind) DebugServer.RecordFocus(RustUi.DescribeApp());
#endif
                break;
            case "title" when CanOpen(entry):
                DetailRoute.Navigate(OuterFrame, entry.Client, Text(request, "content_id")!, Text(request, "kind"), Text(request, "library"));
                break;
            case "similar_title" when CanOpen(entry) && entry.Title is { } title:
                DetailRoute.NavigateSimilar(OuterFrame, entry.Client, title, Text(request, "content_id")!, Text(request, "kind"));
                break;
            case "person" when CanOpen(entry):
                OuterFrame.Navigate(typeof(RustAppPage), RustAppEntry.Person(Text(request, "person_id")!, entry.Client));
                break;
            case "episode" when CanOpen(entry):
                DetailRoute.Navigate(OuterFrame, entry.Client, new SeriesDetailEntry(Text(request, "series_id")!,
                    request.GetProperty("season").GetInt64(), Text(request, "episode_id")), Text(request, "library"));
                break;
            case "grid" when CanOpen(entry):
                OuterFrame.Navigate(typeof(RustAppPage), RustAppEntry.Grid(new GridSource(request.GetProperty("source").GetRawText()), entry.Client));
                break;
            case "show_menu":
                ShowMenu(request);
                break;
            case "update_menu":
                _menu?.UpdateRust(MenuRows(request));
                break;
            case "close_menu":
                HideMenu();
                break;
            case "save_setting" when Text(request, "setting") == "calendar_filter":
                StoredSettings.CalendarFilter = Text(request, "value");
                break;
            case "keep_artwork":
                entry.Client.Settings.KeepArtwork(_artworkGeneration, request.GetProperty("artwork"));
                break;
            case "over_shell":
                SetOverShell(request.GetProperty("shown").GetBoolean());
                break;
            case "save_filter":
                entry.Browse?.Save(request.GetProperty("filter").GetRawText());
                break;
            case "preserve":
                entry.Browse?.SetPreserve(request.GetProperty("on").GetBoolean(), request.GetProperty("filter").GetRawText());
                break;
            case "focused_field":
                Host.FieldFocused(Text(request, "name")!, Text(request, "text")!, request.GetProperty("is_password").GetBoolean(),
                    request.GetProperty("takes_text").GetBoolean() ? value => entry.Page.Tell("field_text", json => json.WriteString("text", value)) : null);
                break;
            case "focus_page":
                FocusPage();
                break;
            case "reader":
                ShowReader(ReaderContent(request));
                break;
            case "update_reader":
                if (_reader?.IsOpen == true) _reader.SetReaderContent(ReaderContent(request));
                break;
            case "menu_status":
                _cardMenu.ShowStatus(Text(request, "text")!);
                break;
            case "play" when entry.IsCurrent(Session.Client):
                _ = PlayAsync(entry.Client, Text(request, "content_id")!, Text(request, "library"));
                break;
            case "warning":
                ShowWarning(Text(request, "text"), request.GetProperty("can_reach").GetBoolean());
                break;
            case "prepare_at_rest":
                PrepareAtRest(request);
                break;
            case "offer_watchlist":
                OfferWatchlist();
                break;
            case "request_title" when CanOpen(entry):
                OuterFrame.Navigate(typeof(RustAppPage), RustAppEntry.RequestTitle(Text(request, "type")!, request.GetProperty("tmdb_id").GetInt64(), entry.Client));
                break;
            // Nothing more is said of a title that the viewer has left.
            case "toast" when !(_wasLeft && ShowsTitle):
                Toasts.Show(Text(request, "text")!, kind: Text(request, "kind") == "done" ? ToastKind.Done : ToastKind.Info);
                break;
            case "question":
                ShowQuestion(request);
                break;
            case "focus_above":
                FocusAbove();
                break;
            case "day":
                entry.Page.TellDay(Text(request, "time")!);
                break;
            case "shows" when entry.Title is { } title:
                Shows(title, Text(request, "content_id")!);
                break;
            case "prepare_player" when CanOpen(entry):
                _headStart = PlayerRequest.BeginStart(entry.Client);
                break;
            case "open_player" when CanOpen(entry):
                OpenPlayer(entry, request);
                break;
            case "warm_decoder":
                WarmDecoder(entry, Text(request, "content_id")!, Text(request, "file"));
                break;
            case "link" when CanOpen(entry):
                _ = OpenLinkAsync(entry, Text(request, "url")!);
                break;
            case "go_back":
                GoBack(entry);
                break;
            case "back_button" when CanOpen(entry) && _bar is { } bar:
                bar.ShowBack = request.GetProperty("shown").GetBoolean();
                break;
            default:
                if (entry.SignsIn is not null) OnSignInRequest(entry, request);
                else if (entry.IsNobodys) OnAccountsRequest(entry, request);
                else if (entry.HasOwnBar) OnProfileRequest(entry, request);
                else OnSettingsRequest(entry, request);
                break;
        }
    }

    /// <summary>The page is on screen, for the viewer it was opened for: only then does it open others.</summary>
    private bool CanOpen(RustAppEntry entry) => !_wasLeft && entry.IsCurrent(Session.Client);

    private static string? Text(JsonElement request, string name) => request.GetProperty(name).GetString();

    /// <summary>A Library tab's pages live in the shell's frame; Detail and a Collection still cover the shell.</summary>
    private Frame OuterFrame => ShellPage.Current?.Frame ?? Frame;

    /// <summary>The badges or the rating sources were read again: a page on screen gets them.</summary>
    internal static void TellLook()
    {
        if (RustUi.Current?.App is { } page && Session.Client is { } client)
            page.TellLook(MenuCardOverlays.Current, client.LibraryBrowse.RatingSources.Shown, RustUi.AccentTextArgb(), ProfileAccent.Mark);
    }

    // ---- The page's menus (ui-components.md B.3 item 3)

    private void ShowMenu(JsonElement request)
    {
        var leadsBack = request.GetProperty("drill_in").GetBoolean();
        _menuTakesLeft = leadsBack || request.GetProperty("closes_on_left").GetBoolean();
        if (request.GetProperty("button") is { ValueKind: JsonValueKind.Number } button)
        {
            ShowMenuAt(button.GetInt32(), request);
            return;
        }
        // Under one of the page's own buttons, over the whole screen; beside Customize Home's rows; else one S under the title
        // line's pills, with its right edge on the content edge (ui-spec decision 31).
        var pill = request.GetProperty("anchor") is { ValueKind: JsonValueKind.Array } anchor ? Place(anchor) : (Rect?)null;
        var menu = _menu ??= CreateMenu(pill is null ? Root : OverShellPlace);
        var rowTop = request.GetProperty("beside_rows") is { ValueKind: JsonValueKind.Number } top ? top.GetDouble() : (double?)null;
        var home = menu.HomeLayout = rowTop is null ? null : HomeSectionsLayout.Xbox;
        var under = () => home is not null ? new Rect(home.Tokens.ContentRight - home.OptionsWidth, rowTop!.Value, home.OptionsWidth, 0)
            : pill is { } place ? Host.TransformToVisual(menu).TransformBounds(place)
            : new Rect(0, LayoutV2.Tokens.InfoBox.Logo.Bottom, 0, 0);
        // ST-6a: when the panel can't open, the toast shows and focus stays on the button that opened it.
        if (!menu.Show(Text(request, "title"), MenuRows(request), under, initialRow: request.GetProperty("focus").GetInt32(), drillIn: leadsBack, belowAnchor: true))
            _entry?.Page.Tell("menu_failed");
    }

    private static Rect Place(JsonElement place)
    {
        var edges = place.EnumerateArray().Select(edge => edge.GetDouble()).ToArray();
        return new Rect(edges[0], edges[1], edges[2], edges[3]);
    }

    private OverlayMenuPanel CreateMenu(Panel place)
    {
        var menu = new OverlayMenuPanel { UseRust = true, Visibility = Visibility.Collapsed };
        // Back, on the key's release.
        menu.Dismissed += () =>
        {
            if (menu.IsOpen) _entry?.Page.Tell("menu_back");
        };
        menu.RustKeyDown = (key, repeat) =>
        {
            if (!_menuTakesLeft || key is not (VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft)) return false;
            if (!repeat) _entry?.Page.Tell("menu_left");
            return true;
        };
        place.Children.Add(menu);
        return menu;
    }

    /// <summary>The page goes: a menu of its own in the shell goes with it.</summary>
    private void LeaveMenu()
    {
        if (_menu is not { Parent: Panel place } menu || ReferenceEquals(place, Root)) return;
        menu.Hide();
        place.Children.Remove(menu);
        _menu = null;
    }

    private OverlayMenuRow[] MenuRows(JsonElement request) => request.GetProperty("rows").EnumerateArray().Select((row, index) =>
        new OverlayMenuRow(Text(row, "title")!, () => _entry?.Page.Tell("menu_chosen", json => json.WriteNumber("row", index)),
            Value: Text(row, "value"), DrillIn: row.GetProperty("drill_in").GetBoolean(), Selected: row.GetProperty("selected").GetBoolean(),
            Enabled: !row.GetProperty("disabled").GetBoolean(), Muted: row.GetProperty("muted").GetBoolean(),
            Heading: row.GetProperty("heading").GetBoolean(), Destructive: row.GetProperty("destructive").GetBoolean())).ToArray();

    private void HideMenu()
    {
        _menu?.Hide(Host);
        if (!ReferenceEquals(FocusManager.GetFocusedElement(), Host)) FocusHost();
        _rust?.SetFocused(ReferenceEquals(FocusManager.GetFocusedElement(), Host));
    }

    // ---- The reader

    private static SynopsisReaderContent ReaderContent(JsonElement request) => new(Text(request, "title")!, Text(request, "facts"),
        Text(request, "tagline"), Text(request, "text") is { Length: > 0 } text ? text : null);

    private void ShowReader(SynopsisReaderContent content)
    {
        if (_reader is null && ShellPage.Current?.GetReader(this) is { } shells) _reader = shells;
        if (_reader is null)
        {
            _reader = new SkylineModalDialog();
            Root.Children.Add(_reader);
        }
        // Host takes the focus while the reader still has it: it never falls to the shell's bar.
        if (!_reader.IsOpen) _reader.ShowReader(content, () => Host.Focus(FocusState.Programmatic));
    }

    // ---- A question

    private void ShowQuestion(JsonElement request)
    {
        // Host has focus again before the page hears the answer, which may bring the next question.
        void Answer(string answer)
        {
            RestoreFocus();
            _entry?.Page.Tell(answer);
        }

        if (_question is null)
        {
            _question = new SkylineModalDialog();
            _question.Confirmed += () => Answer("confirmed");
            _question.SecondaryClicked += () => Answer("alternative");
            _question.Dismissed += () => Answer("dismissed");
            Root.Children.Add(_question);
        }
        var first = Text(request, "first") switch
        {
            "confirm" => SkylineModalDialogAction.Destructive,
            "alternative" => SkylineModalDialogAction.Secondary,
            _ => SkylineModalDialogAction.Primary,
        };
        _question.ShowModal(Text(request, "title")!, Text(request, "text"), primaryLabel: Text(request, "other")!,
            secondaryLabel: Text(request, "alternative"), destructiveLabel: Text(request, "confirm"), initialFocus: first,
            cancelLast: first is not SkylineModalDialogAction.Primary, scrollMessageWithDirections: request.GetProperty("scrolls").GetBoolean());
    }

    // ---- Keys and focus

    /// <summary>Focus into what Rust draws, which chooses the place.</summary>
    private void FocusPage()
    {
        if (HoldsFocusElsewhere()) return;
        FocusRetry.Until(Host, () => _rust is null || (Host.Focus(FocusState.Programmatic) && Host.FocusState != FocusState.Unfocused));
    }

    public void RestoreFocus()
    {
        if (_entry is not { PlacesFocus: true } entry) FocusHost();
        else if (!HoldsFocusElsewhere()) entry.Page.Tell("restore_focus");
    }

    /// <summary>The viewer comes down from the shell's bar, or tries the page again.</summary>
    internal void Enter()
    {
        if (_entry is not { PlacesFocus: true } entry) FocusHost();
        else if (!HoldsFocusElsewhere()) entry.Page.Tell("entered");
    }

    private void FocusHost()
    {
        if (!HoldsFocusElsewhere()) Host.Focus(FocusState.Programmatic);
    }

    /// <summary>Something over the page has the focus and keeps it.</summary>
    private bool HoldsFocusElsewhere() => _failure.Focus() || _menu?.IsOpen == true || _reader?.IsOpen == true || _question?.IsOpen == true
        || _consent?.IsOpen == true || _signOut?.IsOpen == true || _link?.IsOpen == true || ProfilePromptIsOpen || FocusCoverRetry();

    /// <summary>
    /// The failure state in the shell's frame: Up leaves for the shell's bar, the other directions stay on Retry. False:
    /// the key is not its. Host's own keys go to <see cref="OnHostKey"/>.
    /// </summary>
    internal bool RouteFocus(DependencyObject? source, GridDirection direction)
    {
        if (!_failure.IsShown || !XamlFocusRouter.Within(source, Root)) return false;
        if (direction == GridDirection.Up) FocusAbove();
        return true;
    }

    /// <summary>LB and RB are the page's own keys; elsewhere they do nothing.</summary>
    internal static bool TakesShoulders(object source) => source is RustGridHost && RustUi.Current?.App is not null;

    public bool OnBack()
    {
        if (_reader?.Dismiss() == true || _question?.Dismiss() == true || _consent?.Dismiss() == true || _signOut?.Dismiss() == true
            || _link?.Dismiss() == true || DismissProfilePrompt() || LeaveWarning()) return true;
        if (_menu?.IsOpen == true)
        {
            _entry?.Page.Tell("menu_back");
            return true;
        }
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        // There is no page behind Who's watching: also when it couldn't open, Bale asks before it goes.
        if (_rust is null && ShowsProfiles && _entry is { } entry)
        {
            LeaveProfiles(entry);
            return true;
        }
        if (_rust is null && _entry is { IsNobodys: true } unsigned)
        {
            GoBack(unsigned);
            return true;
        }
        if (_leaving || _rust is null) return false;
        // A Back that came without a key, such as a TV remote's.
        return _rust.Key(VirtualKey.Escape, down: true, repeat: false) == RustUi.KeyReply.Handled;
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyDown(e)) return;
        _leaving = false;
        if (EnterWarning(e)) return;
        // Handled also when the page has no use for them: they never page a list.
        if (e.OriginalKey is VirtualKey.GamepadLeftShoulder or VirtualKey.GamepadRightShoulder) e.Handled = true;
        // The key itself: XAML reads a controller's A as Space and its D-pad as arrows.
        switch (_rust?.Key(e.OriginalKey, down: true, e.KeyStatus.WasKeyDown))
        {
            case RustUi.KeyReply.Handled:
                e.Handled = true;
                if (e.OriginalKey is VirtualKey.Escape or VirtualKey.GamepadB) _usedBackAt = Environment.TickCount64;
                break;
            case RustUi.KeyReply.LeaveUp:
                FocusAbove();
                e.Handled = true;
                break;
            case RustUi.KeyReply.LeaveBack:
                // Unhandled: Bale's own Back takes it (App.GoBack), by way of OnBack.
                _leaving = true;
                break;
        }
    }

    /// <summary>
    /// Up from the first row, the pills or a person's bio, or nothing on the page takes focus: the top bar. A pushed page's Back,
    /// whose Down comes back to Host (BackBar remembers it), where Rust still has its card; inline, the shell's selected tab, or
    /// the avatar whose menu has Requests.
    /// </summary>
    private void FocusAbove()
    {
        if (ShowsRequests) ShellPage.Current?.FocusRequestsAvatar();
        else if (Inline) ShellPage.Current?.FocusSelectedTab();
        else BackBar.FocusFrom(Host);
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyUp(e)) return;
        // A press that leaves belongs to Bale to its end.
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    // ---- The shell's questions

    /// <summary>Home, a library's Recommended or For You.</summary>
    internal bool ShowsLanding => _entry?.IsLanding == true;

#if DEBUG_SERVER
    /// <summary>The debug server's home command is done (ShellPage.DebugHomeReady): Home is shown and read.</summary>
    internal bool DebugHomeLoaded => _entry?.Kind == RustAppEntry.HomeKind && _rust is not null
        && RustUi.DescribeApp() is { Length: > 0 } shown && !shown.Contains("state=loading", StringComparison.Ordinal);
#endif

    /// <summary>Focus is in what Rust draws, not in the shell's bar.</summary>
    internal bool HasFocus => Host.FocusState != FocusState.Unfocused;

    /// <summary>Requests, the debug server's sample of it as well.</summary>
    internal bool ShowsRequests => _entry?.Kind.StartsWith(RustAppEntry.RequestsKind, StringComparison.Ordinal) == true;

    /// <summary>Requests as the server has them.</summary>
    internal bool ShowsOwnRequests => _entry?.Kind == RustAppEntry.RequestsKind;

    /// <summary>The page was picked again while it is on screen: it starts again.</summary>
    internal void EnterAgain()
    {
        _entry?.Page.Tell("reenter");
        RestoreFocus();
    }

    /// <summary>This page already shows it, to the acting viewer.</summary>
    internal bool Shows(GridSource source) => _entry is { } entry && entry.IsCurrent(Session.Client) && entry.Source == source;

    /// <summary>
    /// For You picked this saved list again: the caption follows the pick, and focus starts on the first card again.
    /// </summary>
    internal bool EnterInlinePersonal(string list, bool fallback)
    {
        if (!Shows(GridSource.Personal(list, inline: true)) && !Shows(GridSource.Personal(list, inline: true, fallback: true))) return false;
        _entry!.Page.Tell("reenter", json => json.WriteBoolean("fallback", fallback));
        RestoreFocus();
        return true;
    }
}
