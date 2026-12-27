using System.Globalization;
using System.Text.Json;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Core.Native;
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
/// Collection, a library's Collections and Browse), a person's page, Requests and the page of a title that can be requested. What
/// they load, remember and do is native/bale-app's, and native/bale-ui draws them; this page gives them a place, keys, focus
/// and Narrator, and does what they ask for (host.rs's <c>Request</c>). A failed open shows the error state (RustPageFailure, behavior-spec ST-6).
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
    // Sort and Filter, made when first opened.
    private OverlayMenuPanel? _menu;
    private bool _menuLeadsBack;
    // A long text over the page, and a question before something that can't be undone; made when first opened.
    private SkylineModalDialog? _reader;
    private SkylineModalDialog? _question;
    private long _usedBackAt = -SamePressMs;
    private bool _leaving;

    public RustAppPage()
    {
        InitializeComponent();
        _failure = new RustPageFailure(Root, Host, () => OnLoaded(this, new RoutedEventArgs()));
        AccentGradient.Attach(Root);
        Loaded += OnLoaded;
        Unloaded += (_, _) => Close();
        PreviewKeyDown += OnFailureKey;
        Host.SizeChanged += (_, e) => _rust?.Resize((float)e.NewSize.Width, (float)e.NewSize.Height, PixelScale);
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
    }

    RustPageLayer? IRustSurface.RustLayer => _layer;

    private static float PixelScale => (float)DisplayInformation.GetForCurrentView().RawPixelsPerViewPixel;

    /// <summary>In the shell's own frame (For You's saved lists, a library's Collections, Requests), under its top bar.</summary>
    private bool Inline => ShellPage.Current is { } shell && !ReferenceEquals(Frame, shell.Frame);

    // ---- On and off the screen

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _entry = e.Parameter as RustAppEntry;
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _menu?.Hide();
        _reader?.Hide();
        _question?.Hide();
        base.OnNavigatedFrom(e);
    }

    private void OnLoaded(object sender, RoutedEventArgs e)
    {
        if (_rust is { IsOpen: false }) Close();
        if (_rust is not null || _entry is not { } entry) return;
        var compositor = Window.Current.Compositor;
        var container = _container = compositor.CreateContainerVisual();
        var attach = AppPage.Attach(entry.IsCurrent(Session.Client), MenuCardOverlays.Current,
            entry.Client.LibraryBrowse.RatingSources.Shown, NumberFormatInfo.CurrentInfo, DateOnly.FromDateTime(DateTime.Today),
            TopMenuSettings.ShowAudiobooks(entry.Client));
        _rust = RustPageFailure.Open(() => RustUi.OpenApp(() => entry.Page, attach, compositor, container, (float)Host.ActualWidth,
            (float)Host.ActualHeight, PixelScale, OnRequest));
        if (_rust is null)
        {
            _container.Dispose();
            _container = null;
            _failure.Show();
            return;
        }
        _failure.Hide();
        _layer = RustPageLayer.Attach(Host, container);
        Application.Current.Suspending += OnSuspending;
        Application.Current.Resuming += OnResuming;
        RestoreFocus();
    }

    private void Close()
    {
        Application.Current.Suspending -= OnSuspending;
        Application.Current.Resuming -= OnResuming;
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
                break;
            case "title" when entry.IsCurrent(Session.Client):
                DetailRoute.Navigate(OuterFrame, Text(request, "content_id")!, Text(request, "kind"), Text(request, "library"));
                break;
            case "grid" when entry.IsCurrent(Session.Client):
                OuterFrame.Navigate(typeof(RustAppPage), RustAppEntry.Grid(new GridSource(request.GetProperty("source").GetRawText()), entry.Client));
                break;
            case "preload" when entry.IsCurrent(Session.Client):
                entry.Client.Detail.PreloadPage(Text(request, "content_id")!, Text(request, "library"));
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
            case "save_filter":
                entry.Settings?.Save(request.GetProperty("filter").GetRawText());
                break;
            case "preserve":
                entry.Settings?.SetPreserve(request.GetProperty("on").GetBoolean(), request.GetProperty("filter").GetRawText());
                break;
            case "wait_for_writes":
                _ = TellWritesSettledAsync(entry, request.GetProperty("ticket").GetUInt64());
                break;
            case "reader":
                ShowReader(new SynopsisReaderContent(Text(request, "title")!, Text(request, "facts"), Tagline: null, Synopsis: Text(request, "text")!));
                break;
            case "request_title" when entry.IsCurrent(Session.Client):
                OuterFrame.Navigate(typeof(RustAppPage), RustAppEntry.RequestTitle(Text(request, "type")!, request.GetProperty("tmdb_id").GetInt64(), entry.Client));
                break;
            case "toast":
                Toasts.Show(Text(request, "text")!, kind: Text(request, "kind") == "done" ? ToastKind.Done : ToastKind.Info);
                break;
            case "question":
                ShowQuestion(request);
                break;
            case "take_focus":
                RestoreFocus();
                break;
            case "focus_above":
                FocusAbove();
                break;
            case "day":
                entry.Page.TellDay(Text(request, "time")!);
                break;
            case "logo":
                _ = TellLogoAsync(entry, Text(request, "content_id")!);
                break;
        }
    }

    private static string? Text(JsonElement request, string name) => request.GetProperty(name).GetString();

    /// <summary>A Library tab's pages live in the shell's frame; Detail and a Collection still cover the shell.</summary>
    private Frame OuterFrame => ShellPage.Current?.Frame ?? Frame;

    private static async Task TellWritesSettledAsync(RustAppEntry entry, ulong ticket)
    {
        await entry.Client.Detail.WhenWritesSettledAsync();
        entry.Page.Tell("writes_settled", json => json.WriteNumber("ticket", ticket));
    }

    private static async Task TellLogoAsync(RustAppEntry entry, string contentId)
    {
        Uri? logo = null;
        try
        {
            logo = (await entry.Client.Detail.GetAsync(contentId)).LogoUrl;
        }
        catch (Exception ex) { Log.Error("Rust page logo", ex); }
        entry.Page.TellLogo(contentId, logo);
    }

    /// <summary>The badges or the rating sources were read again: a page on screen gets them.</summary>
    internal static void TellLook()
    {
        if (RustUi.Current?.App is { } page && Session.Client is { } client)
            page.TellLook(MenuCardOverlays.Current, client.LibraryBrowse.RatingSources.Shown);
    }

    // ---- Sort and Filter (ui-components.md B.3 item 3)

    private void ShowMenu(JsonElement request)
    {
        _menuLeadsBack = request.GetProperty("drill_in").GetBoolean();
        var menu = _menu ??= CreateMenu();
        // One S under the title line's pills, with its right edge on the content edge (ui-spec decision 31).
        // ST-6a: when the panel can't open, the toast shows and focus stays on the pill that opened it.
        if (!menu.Show(Text(request, "title"), MenuRows(request), () => new Rect(0, LayoutV2.Tokens.InfoBox.Logo.Bottom, 0, 0),
                initialRow: request.GetProperty("focus").GetInt32(), drillIn: _menuLeadsBack, belowAnchor: true))
            _entry?.Page.Tell("menu_failed");
    }

    private OverlayMenuPanel CreateMenu()
    {
        var menu = new OverlayMenuPanel { UseRust = true, Visibility = Visibility.Collapsed };
        // Back, on the key's release.
        menu.Dismissed += () =>
        {
            if (menu.IsOpen) _entry?.Page.Tell("menu_back");
        };
        menu.RustKeyDown = (key, repeat) =>
        {
            if (!_menuLeadsBack || key is not (VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft)) return false;
            if (!repeat) _entry?.Page.Tell("menu_left");
            return true;
        };
        Root.Children.Add(menu);
        return menu;
    }

    private OverlayMenuRow[] MenuRows(JsonElement request) => request.GetProperty("rows").EnumerateArray().Select((row, index) =>
        new OverlayMenuRow(Text(row, "title")!, () => _entry?.Page.Tell("menu_chosen", json => json.WriteNumber("row", index)),
            Value: Text(row, "value"), DrillIn: row.GetProperty("drill_in").GetBoolean(), Selected: row.GetProperty("selected").GetBoolean(),
            Muted: row.GetProperty("muted").GetBoolean())).ToArray();

    private void HideMenu()
    {
        _menu?.Hide(Host);
        if (!ReferenceEquals(FocusManager.GetFocusedElement(), Host)) RestoreFocus();
        _rust?.SetFocused(ReferenceEquals(FocusManager.GetFocusedElement(), Host));
    }

    // ---- The reader

    private void ShowReader(SynopsisReaderContent content)
    {
        if (_reader is null)
        {
            _reader = new SkylineModalDialog();
            _reader.Dismissed += RestoreFocus;
            Root.Children.Add(_reader);
        }
        if (!_reader.IsOpen) _reader.ShowReader(content);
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
            _question.Dismissed += () => Answer("dismissed");
            Root.Children.Add(_question);
        }
        var confirmFirst = Text(request, "first") == "confirm";
        _question.ShowModal(Text(request, "title")!, Text(request, "text"), primaryLabel: Text(request, "other")!,
            destructiveLabel: Text(request, "confirm"),
            initialFocus: confirmFirst ? SkylineModalDialogAction.Destructive : SkylineModalDialogAction.Primary, cancelLast: confirmFirst);
    }

    // ---- The card menu

    private RustCardTarget? FocusedCard()
    {
        if (_rust is not { } rust || _entry?.Page is not { } page) return null;
        return RustGridCards.MenuTarget(page.MenuCard(), page.TellFlags, page.TellRestored, rust.FocusedArt());
    }

    // ---- Keys and focus

    public void RestoreFocus()
    {
        if (_failure.Focus() || _menu?.IsOpen == true || _reader?.IsOpen == true || _question?.IsOpen == true) return;
        Host.Focus(FocusState.Programmatic);
    }

    public bool OnBack()
    {
        if (_reader?.Dismiss() == true || _question?.Dismiss() == true) return true;
        if (_menu?.IsOpen == true)
        {
            _entry?.Page.Tell("menu_back");
            return true;
        }
        if (Environment.TickCount64 - _usedBackAt < SamePressMs) return true;
        if (_leaving || _rust is null) return false;
        // A Back that came without a key, such as a TV remote's.
        return _rust.Key(VirtualKey.Escape, down: true, repeat: false) == RustUi.KeyReply.Handled;
    }

    private void OnHostKey(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyDown(e)) return;
        _leaving = false;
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

    /// <summary>Up from the failure state's Retry goes to the avatar, as Up from Requests itself does.</summary>
    private void OnFailureKey(object sender, KeyRoutedEventArgs e)
    {
        if (!ShowsRequests || !_failure.IsShown || XamlFocusRouter.Direction(e.Key) != GridDirection.Up) return;
        e.Handled = true;
        try
        {
            ShellPage.Current?.FocusRequestsAvatar();
        }
        catch (Exception ex) { Log.Error("Requests keys", ex); }
    }

    private void OnHostKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_cardMenu.KeyUp(e)) return;
        // A press that leaves belongs to Bale to its end.
        if (!_leaving && _rust?.Key(e.OriginalKey, down: false, repeat: false) == RustUi.KeyReply.Handled) e.Handled = true;
    }

    // ---- The shell's questions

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
