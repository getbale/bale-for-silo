using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// bale-ui (native/bale-native): a page drawn in Rust inside a XAML element. Search, Person, the grids and the
/// landings, Settings, Accounts and Change account are Rust only (a failed open shows RustPageFailure); `rust-detail`
/// still switches, and `rust-home` is the debug preview.
/// UI thread only, except the DLL's own threads. A handle is a number the DLL checks, so a late or second call is safe.
/// </summary>
internal sealed unsafe partial class RustUi : IDisposable
{
    internal const uint ExpectedAbi = 63;
    private const string Library = "bale_native";

    /// <summary>What became of a key (the DLL's Reply).</summary>
    internal enum KeyReply { NotHandled = 0, Handled = 1, LeaveUp = 2, LeaveBack = 3 }

    [DllImport(Library, ExactSpelling = true)] private static extern uint bale_ui_abi_version();
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, ulong* handle);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_key(ulong handle, int key, int isDown, int isRepeat);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_field_events(delegate* unmanaged<int, byte*, nuint, byte*, nuint, void> events);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_field_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_field_text(ulong handle, byte* id, nuint idLength, byte* text, nuint textLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_field_focus(ulong handle, byte* id, nuint idLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_field_keyboard(ulong handle, int show);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_focus(ulong handle, int focused);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_set_accent(ulong handle, uint argb);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resize(ulong handle, float width, float height, float scale);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_suspend(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_resume(ulong handle);
#if DEBUG_SERVER
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_stats(ulong handle, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_ui_free(byte* text, nuint length);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_describe(ulong app, byte** text, nuint* length);
    [DllImport(Library, ExactSpelling = true)] private static extern void bale_app_fail_next_read();
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_trueline(ulong handle, byte** text, nuint* length);
#endif
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_close(ulong handle, int transition);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, byte* title, nuint titleLength, int cardKind, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_items(ulong handle, byte* json, nuint jsonLength, int append, int focus, int line);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_card(ulong handle, int index, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_state(ulong handle, int state, byte* heading, nuint headingLength, byte* hint, nuint hintLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_more(ulong handle, int more);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength, int cached);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_focus_item(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_header(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_focus_control(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_person(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_people(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_focus_person(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_grid_set_action(ulong handle, byte* label, nuint labelLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_landing_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_landing_set_rows(ulong handle, byte* json, nuint jsonLength, int row, int column);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_landing_set_state(ulong handle, int state, byte* heading, nuint headingLength, byte* hint, nuint hintLength, byte* label, nuint labelLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_landing_set_hero(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_landing_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength, int cached);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_landing_focus_card(ulong handle, int row, int column);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_landing_focused_art(ulong handle, float* rect);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_set(ulong handle, byte* json, nuint jsonLength, int section, int column);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_set_top(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_set_state(ulong handle, int state, byte* heading, nuint headingLength, byte* label, nuint labelLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength, int cached);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_action_rect(ulong handle, uint index, float* rect);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_detail_focus_action(ulong handle, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_settings_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_settings_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_profiles_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_profiles_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_profiles_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_profiles_focus(ulong handle, int tile, int button);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_show(ulong handle, int visible);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_progress(ulong handle, float fraction, int flags, byte* elapsed, nuint elapsedLength, byte* remaining, nuint remainingLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_focus(ulong handle, int button);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_overlay(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_shelf(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_player_shelf_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pictures_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pictures_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pictures_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_pictures_focus(ulong handle, int pill, int picture, int remember);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_app_open(ulong app, nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, byte* json, nuint length, delegate* unmanaged<byte*, nuint, void> requests, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_calendar_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_calendar_set(ulong handle, byte* json, nuint jsonLength, int slide, uint slideMs);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_calendar_focus(ulong handle, int at, int card);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_calendar_day(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_calendar_picker(ulong handle, nint container, float width, float height, float scale, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_calendar_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_home_sections_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_home_sections_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_home_sections_focus(ulong handle, int row, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_home_sections_picture(ulong handle, byte* key, nuint keyLength, byte* path, nuint pathLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_signin_open(nint compositor, nint container, float width, float height, float scale, byte* assets, nuint assetsLength, delegate* unmanaged<int, int, int, byte*, nuint, void> events, ulong* handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_signin_set(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_signin_focus(ulong handle, int item, int index);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_signin_keyboard(ulong handle, float occluded);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_settings_focus(ulong handle, int category, int row);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_signin_choice(ulong handle, nint overlay, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_signin_choice_close(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_settings_choice(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_settings_choice_close(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_settings_accent(ulong handle, byte* json, nuint jsonLength);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_settings_accent_back(ulong handle);

    /// <summary>A grid page's event (the DLL's grid event kinds), on the UI thread; 11 and 12 are a person's bio.</summary>
    internal enum GridEventKind { Activate = 1, WantPictures = 2, Focus = 3, NearEnd = 4, Retry = 5, RetryMore = 6, Control = 7, ControlFocus = 8, Action = 9, Letter = 10, Bio = 11, BioFocus = 12, Person = 13, PersonFocus = 14 }

    /// <summary>What the grid shows (bale_ui_grid_set_state).</summary>
    internal enum GridState { Content = 0, Loading = 1, Empty = 2, Error = 3 }

    /// <summary>The next page's state (bale_ui_grid_set_more).</summary>
    internal enum GridMore { Idle = 0, Loading = 1, Failed = 2 }

    /// <summary>A landing page's event (the DLL's landing event kinds), on the UI thread.</summary>
    internal enum LandingEventKind { Activate = 1, WantPictures = 2, Focus = 3, Hero = 4, Button = 5 }

    /// <summary>What a landing shows (bale_ui_landing_set_state).</summary>
    internal enum LandingState { Content = 0, Loading = 1, Empty = 2, Error = 3 }

    /// <summary>The Detail page's event (the DLL's Detail event kinds), on the UI thread. Tab: Select on a season tab. Edge: a
    /// new press Left (-1) or Right (1) at that end of the episodes. A request's page has neither.</summary>
    internal enum DetailEventKind { Card = 1, WantPictures = 2, Focus = 3, Action = 4, Synopsis = 5, Button = 6, Tab = 7, Edge = 8 }

    /// <summary>What the Detail page shows (bale_ui_detail_set_state). Loading's heading is what its skeleton expects under the
    /// buttons: "series", "movie" or "none"; without one, a movie.</summary>
    internal enum DetailState { Content = 0, Loading = 1, Error = 3 }

    /// <summary>The Settings page's event (the DLL's Settings event kinds), on the UI thread.</summary>
    internal enum SettingsEventKind { Select = 1, CategoryFocus = 2, RowFocus = 3, Chosen = 4, ChoiceFocus = 5, ChoiceClosed = 6, AccentFocus = 7, AccentChosen = 8, AccentCustom = 9, AccentClosed = 10 }
    // Select (1) with second = -1: a category with no rows was chosen (Change account's "Add a server").

    private enum PageKind { Home, Grid, Landing, Detail, Settings, Profiles, SignIn, Pictures, Player, Calendar, HomeSections }

    /// <summary>Who's watching's events (ABI 16): a tile or button chosen, the pictures wanted, focus.</summary>
    internal enum ProfilesEventKind { Chosen = 1, WantPictures = 2, Focus = 3 }

    /// <summary>The sign-in pages' events (ABI 17): a control chosen, focus, a field's place.</summary>
    internal enum SignInEventKind { Chosen = 1, Focus = 3, Field = 4, Picture = 5, ChoiceChosen = 6, ChoiceFocus = 7 }

    /// <summary>Choose a picture's events (ABI 18): a pill (Shuffle last) or picture chosen, the pictures wanted, focus.</summary>
    internal enum PicturesEventKind { Chosen = 1, WantPictures = 2, Focus = 3 }

    /// <summary>The player controls' events (ABI 19): a button or the bar (-1) chosen, focus, the scrub preview moved.</summary>
    /// <summary>The Calendar's events (ABI 22): the month button (0) or filter (1) chosen, a day step (-1 or 1), focus (0 month, 1 filter, 2 strip, 3 the day with its card), the grid entered, a release opened, Retry, the pictures wanted.</summary>
    internal enum CalendarEventKind { Chosen = 1, Step = 2, Focus = 3, Enter = 4, Open = 5, Retry = 6, WantPictures = 7 }
    /// <summary>Customize Home's events (ABI 24): focus (0 a pill, 1 a row; its index), a pill chosen, Select or Right on a row, a grabbed row's step, the thumbnails wanted.</summary>
    internal enum SectionsEventKind { Focus = 1, Pill = 2, Select = 3, Options = 4, Step = 5, WantPictures = 6 }

    internal enum PlayerEventKind { Chosen = 1, Focus = 3, Nudge = 4 }

    private ulong _handle;
    private Action<GridEventKind, int, int, string>? _events;
    private Action<JsonElement>? _requests;
    private Action<LandingEventKind, int, int, string>? _landingEvents;
    private Action<DetailEventKind, int, int, string, RustDetailSubject>? _detailEvents;
    private Action<SettingsEventKind, int, int, string>? _settingsEvents;
    private Action<ProfilesEventKind, int, int, string>? _profilesEvents;
    private Action<SignInEventKind, int, int, string>? _signInEvents;
    private Action<PicturesEventKind, int, int, string>? _picturesEvents;
    private Action<PlayerEventKind, int, int, string>? _playerEvents;
    private Action<CalendarEventKind, int, int, string>? _calendarEvents;
    private Action<SectionsEventKind, int, int, string>? _sectionsEvents;

    private RustUi(ulong handle) => _handle = handle;

    /// <summary>The page that is open, if any: there is one at a time.</summary>
    internal static RustUi? Current { get; private set; }

    /// <summary>False once closed, also when a newer page took the DLL's one page (OpenPage).</summary>
    internal bool IsOpen => _handle != 0;

    internal int ReturnSlot => Math.Max(0, bale_ui_return_slot(_handle));
    internal bool ArtworkPending => IsOpen && bale_ui_artwork_pending(_handle) == 1;

    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_return_slot(ulong handle);
    [DllImport(Library, ExactSpelling = true)] private static extern int bale_ui_artwork_pending(ulong handle);

#if DEBUG_SERVER
    /// <summary>Opens the Home page in <paramref name="container"/>; null (and logged) when it can't.</summary>
    internal static RustUi? Open(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale) => OpenPage(PageKind.Home, compositor, container, width, height, scale, null);
#endif

    /// <summary>
    /// Opens a grid page titled <paramref name="title"/> (in its skeleton); <paramref name="events"/> gets its events on
    /// the UI thread, never inside a call to the DLL. Null (and logged) when it can't.
    /// </summary>
    internal static RustUi? OpenGrid(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, string title, Action<GridEventKind, int, int, string> events) =>
        OpenPage(PageKind.Grid, compositor, container, width, height, scale, title) is { } page ? page.With(events) : null;

    /// <summary>
    /// Opens a page whose logic is Rust (native/bale-native/src/app_abi.rs); <paramref name="requests"/> gets what it wants
    /// done (step.rs's <c>Request</c>) on the UI thread, never inside a call to the DLL. Null (and logged) when it can't.
    /// </summary>
    /// <param name="attach"><see cref="AppPage.Attach"/>.</param>
    internal static RustUi? OpenApp(Func<AppPage> app, byte[] attach, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale, Action<JsonElement> requests)
    {
        var page = OpenPage(PageKind.Grid, compositor, container, width, height, scale, null, app, attach);
        if (page is not null) page._requests = requests;
        return page;
    }

    // The DLL posts requests to this thread's queue; the open page is the only one that makes them.
    [UnmanagedCallersOnly]
    private static void OnAppRequest(byte* text, nuint length)
    {
        try
        {
            var reader = new Utf8JsonReader(new ReadOnlySpan<byte>(text, checked((int)length)));
            Current?._requests?.Invoke(JsonElement.ParseValue(ref reader));
        }
        catch (Exception ex)
        {
            // An exception must not cross into Rust.
            Log.Error("Rust page request", ex);
        }
    }

    /// <summary>The open page's own logic, when that is Rust.</summary>
    internal AppPage? App { get; private init; }

    /// <summary>
    /// Opens a landing page (in its skeleton); <paramref name="events"/> gets its events on the UI thread, never inside a
    /// call to the DLL. Null (and logged) when it can't.
    /// </summary>
    internal static RustUi? OpenLanding(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<LandingEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.Landing, compositor, container, width, height, scale, null);
        if (page is not null) page._landingEvents = events;
        return page;
    }

    /// <summary>
    /// Opens the Detail page (in its skeleton); <paramref name="events"/> gets its events on the UI thread, never inside
    /// a call to the DLL. Null (and logged) when it can't.
    /// </summary>
    internal static RustUi? OpenDetail(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<DetailEventKind, int, int, string, RustDetailSubject> events)
    {
        var page = OpenPage(PageKind.Detail, compositor, container, width, height, scale, null);
        if (page is not null) page._detailEvents = events;
        return page;
    }

    /// <summary>
    /// Opens Settings (empty until <see cref="SetSettings"/>); <paramref name="events"/> gets its events on the UI
    /// thread, never inside a call to the DLL. Null (and logged) when it can't.
    /// </summary>
    internal static RustUi? OpenSettings(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<SettingsEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.Settings, compositor, container, width, height, scale, null);
        if (page is not null) page._settingsEvents = events;
        return page;
    }

    /// <summary>Opens Who's watching (empty until <see cref="SetProfiles"/>); null (and logged) when it can't.</summary>
    internal static RustUi? OpenProfiles(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<ProfilesEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.Profiles, compositor, container, width, height, scale, null);
        if (page is not null) page._profilesEvents = events;
        return page;
    }

    internal void SetProfiles(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("profiles", bale_ui_profiles_set(_handle, text, (nuint)bytes.Length));
    }

    internal void ProfilesPicture(string key, string? path)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("profiles picture", bale_ui_profiles_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0)));
    }

    /// <summary>Focus on button <paramref name="button"/> (0 or more) with tile <paramref name="tile"/> as the picture Up returns to, else on tile <paramref name="tile"/>.</summary>
    internal void FocusProfiles(int tile, int button) => Check("profiles focus", bale_ui_profiles_focus(_handle, tile, button));

    [UnmanagedCallersOnly]
    private static void OnProfilesEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._profilesEvents?.Invoke((ProfilesEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust profiles event", ex);
        }
    }

    /// <summary>Opens the player controls (hidden until <see cref="ShowPlayer"/>); null (and logged) when it can't.</summary>
    internal static RustUi? OpenPlayer(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<PlayerEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.Player, compositor, container, width, height, scale, null);
        if (page is not null) page._playerEvents = events;
        return page;
    }

    internal void SetPlayer(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("player", bale_ui_player_set(_handle, text, (nuint)bytes.Length));
    }

    internal void ShowPlayer(bool visible) => Check("player show", bale_ui_player_show(_handle, visible ? 1 : 0));

    internal void PlayerProgress(double fraction, bool playing, bool scrubbing, string elapsed, string remaining)
    {
        var e = Encoding.UTF8.GetBytes(elapsed);
        var r = Encoding.UTF8.GetBytes(remaining);
        fixed (byte* pe = e)
        fixed (byte* pr = r)
            Check("player progress", bale_ui_player_progress(_handle, (float)fraction, (playing ? 1 : 0) | (scrubbing ? 2 : 0),
                pe, (nuint)e.Length, pr, (nuint)r.Length));
    }

    [DllImport(Library, ExactSpelling = true)]
    private static extern int bale_ui_player_measure(ulong handle, byte* text, nuint length, float size, uint weight, float width, float line, float* result);

    internal double MeasurePlayer(string label, double size, uint weight, double width = 0, double line = 0)
    {
        if (label.Length == 0) return 0;
        var bytes = Encoding.UTF8.GetBytes(label);
        float result = 0;
        fixed (byte* text = bytes)
            Check("player measure", bale_ui_player_measure(_handle, text, (nuint)bytes.Length, (float)size, weight,
                (float)width, (float)(line > 0 ? line : size * 1.21), &result));
        return result;
    }

    /// <summary>The player's overlay parts (skip pill, buffering pill, Up Next card) as pieces in epx.</summary>
    internal void PlayerOverlay(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("player overlay", bale_ui_player_overlay(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>The Options shelf's model (bale_ui_player_shelf's JSON) over the controls; null closes it.</summary>
    internal void PlayerShelf(string? json)
    {
        byte[] bytes = json is null ? [] : Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("player shelf", bale_ui_player_shelf(_handle, json is null ? null : text, (nuint)bytes.Length));
    }

    /// <summary>The cached file of chapter thumbnail <paramref name="key"/>; null: none can be had (a plain tile).</summary>
    internal void PlayerShelfPicture(string key, string? path)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("player shelf picture", bale_ui_player_shelf_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0)));
    }

    internal void FocusPlayer(int button) => Check("player focus", bale_ui_player_focus(_handle, button));

    [UnmanagedCallersOnly]
    private static void OnPlayerEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._playerEvents?.Invoke((PlayerEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust player event", ex);
        }
    }

    /// <summary>Opens the Calendar's header (empty until <see cref="SetCalendar"/>); null (and logged) when it can't.</summary>
    internal static RustUi? OpenCalendar(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<CalendarEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.Calendar, compositor, container, width, height, scale, null);
        if (page is not null) page._calendarEvents = events;
        return page;
    }

    /// <summary>The header as it is now; the strip slides <paramref name="slide"/> days over <paramref name="slideMs"/>.</summary>
    internal void SetCalendar(string json, int slide, uint slideMs)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("calendar", bale_ui_calendar_set(_handle, text, (nuint)bytes.Length, slide, slideMs));
    }

    /// <summary>Focus on the month button (0), the filter (1), the strip (2) or the day's card <paramref name="card"/> (3).</summary>
    internal void FocusCalendar(int at, int card = 0) => Check("calendar focus", bale_ui_calendar_focus(_handle, at, card));

    /// <summary>The selected day under the strip (bale_ui_calendar_day's JSON).</summary>
    internal void SetCalendarDay(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("calendar day", bale_ui_calendar_day(_handle, text, (nuint)bytes.Length));
    }

    internal bool SetCalendarPicker(Windows.UI.Composition.ContainerVisual? container,
        float width, float height, float scale, byte[] json)
    {
        nint native = 0;
        try
        {
            if (container is not null) native = WinRT.MarshalInspectable<object>.FromManaged(container);
            fixed (byte* text = json)
            {
                var hr = bale_ui_calendar_picker(_handle, native, width, height, scale, text, (nuint)json.Length);
                Check("calendar picker", hr);
                return hr >= 0;
            }
        }
        finally
        {
            if (native != 0) Marshal.Release(native);
        }
    }

    internal void CalendarPicture(string key, string? path)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("calendar picture", bale_ui_calendar_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0)));
    }

    /// <summary>Opens Customize Home (empty until <see cref="SetSections"/>); null (and logged) when it can't.</summary>
    internal static RustUi? OpenSections(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<SectionsEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.HomeSections, compositor, container, width, height, scale, null);
        if (page is not null) page._sectionsEvents = events;
        return page;
    }

    /// <summary>Customize Home as it is now (bale_ui_home_sections_set's JSON).</summary>
    internal void SetSections(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("home sections", bale_ui_home_sections_set(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>Focus on pill <paramref name="index"/> or (<paramref name="row"/>) row <paramref name="index"/>.</summary>
    internal void FocusSections(bool row, int index) => Check("home sections focus", bale_ui_home_sections_focus(_handle, row ? 1 : 0, index));

    internal void SectionsPicture(string key, string? path)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("home sections picture", bale_ui_home_sections_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0)));
    }

    [UnmanagedCallersOnly]
    private static void OnSectionsEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._sectionsEvents?.Invoke((SectionsEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust home sections event", ex);
        }
    }

    [UnmanagedCallersOnly]
    private static void OnCalendarEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._calendarEvents?.Invoke((CalendarEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust calendar event", ex);
        }
    }

    /// <summary>Opens Choose a picture (empty until <see cref="SetPictures"/>); null (and logged) when it can't.</summary>
    internal static RustUi? OpenPictures(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<PicturesEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.Pictures, compositor, container, width, height, scale, null);
        if (page is not null) page._picturesEvents = events;
        return page;
    }

    internal void SetPictures(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("pictures", bale_ui_pictures_set(_handle, text, (nuint)bytes.Length));
    }

    internal void PicturesPicture(string key, string? path)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("pictures picture", bale_ui_pictures_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0)));
    }

    /// <summary>Focus on picture <paramref name="picture"/> (0 or more), else on pill <paramref name="pill"/>; <paramref name="remember"/> is where Down from the pills lands.</summary>
    internal void FocusPictures(int pill, int picture, int remember) => Check("pictures focus", bale_ui_pictures_focus(_handle, pill, picture, remember));

    [UnmanagedCallersOnly]
    private static void OnPicturesEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._picturesEvents?.Invoke((PicturesEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust pictures event", ex);
        }
    }

    /// <summary>Opens the sign-in page (empty until <see cref="SetSignIn"/>); null (and logged) when it can't.</summary>
    internal static RustUi? OpenSignIn(Windows.UI.Composition.Compositor compositor, Windows.UI.Composition.ContainerVisual container,
        float width, float height, float scale, Action<SignInEventKind, int, int, string> events)
    {
        var page = OpenPage(PageKind.SignIn, compositor, container, width, height, scale, null);
        if (page is not null) page._signInEvents = events;
        return page;
    }

    internal void SetSignIn(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("signin", bale_ui_signin_set(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>Focus on item <paramref name="item"/>'s control <paramref name="index"/>.</summary>
    internal void FocusSignIn(int item, int index) => Check("signin focus", bale_ui_signin_focus(_handle, item, index));

    /// <summary>The on-screen keyboard covers <paramref name="occluded"/> of the bottom (0: it is down); the column moves above it.</summary>
    internal void SignInKeyboard(double occluded) => Check("signin keyboard", bale_ui_signin_keyboard(_handle, (float)occluded));

    [UnmanagedCallersOnly]
    private static void OnSignInEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._signInEvents?.Invoke((SignInEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust sign-in event", ex);
        }
    }

    private RustUi With(Action<GridEventKind, int, int, string> events)
    {
        _events = events;
        return this;
    }

    /// <summary>Why the last open returned null (shown by the debug server's stats), or null after one that worked.</summary>
#if DEBUG_SERVER
    internal static string? LastOpenFailure { get; private set; }
#endif

#if DEBUG_SERVER
    /// <summary>A page open that a debug switch made fail: logged and kept as the last open failure, as a real one.</summary>
    internal static RustUi? ForcedOpenFailure(string why) => Failed(why);
#endif

    private static RustUi? Failed(string why)
    {
#if DEBUG_SERVER
        LastOpenFailure = why;
#endif
        Log.Info("Rust UI: " + why);
        return null;
    }

    private static RustUi? OpenPage(PageKind kind, Windows.UI.Composition.Compositor compositor,
        Windows.UI.Composition.ContainerVisual container, float width, float height, float scale, string? title,
        Func<AppPage>? app = null, byte[]? attach = null)
    {
        nint nativeCompositor = 0, nativeContainer = 0;
        try
        {
            if (!(width >= 1 && height >= 1)) return Failed($"{kind} not opened: host size {width}x{height}");
            var abi = bale_ui_abi_version();
            if (abi != ExpectedAbi)
            {
                return Failed($"bale_ui ABI {abi}, expected {ExpectedAbi}");
            }
            // bale-ui holds one page per thread and refuses a second: a page pushed over another (a Collection
            // from the Collections list) opens before the old page's Unloaded. The newest page wins; the old one
            // sees IsOpen false and opens again when it is shown again.
            Current?.Close(PageFrame.IsTransitioning && kind is PageKind.Landing or PageKind.Grid or PageKind.Detail);
            // References for this call only: Rust adds its own for what it keeps.
            nativeCompositor = WinRT.MarshalInspectable<object>.FromManaged(compositor);
            nativeContainer = WinRT.MarshalInspectable<object>.FromManaged(container);
            var assets = Encoding.UTF8.GetBytes(Path.Combine(Windows.ApplicationModel.Package.Current.InstalledLocation.Path, "Assets"));
            ulong handle = 0;
            int hr;
            var appPage = app?.Invoke();
#if DEBUG_SERVER
            if (kind == PageKind.Home)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length, &handle);
            }
            else
#endif
            if (appPage is not null)
            {
                fixed (byte* path = assets)
                fixed (byte* json = attach)
                    hr = bale_app_open(appPage.Id, nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        json, (nuint)attach!.Length, &OnAppRequest, &handle);
            }
            else if (kind == PageKind.Landing)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_landing_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnLandingEvent, &handle);
            }
            else if (kind == PageKind.Settings)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_settings_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnSettingsEvent, &handle);
            }
            else if (kind == PageKind.Profiles)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_profiles_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnProfilesEvent, &handle);
            }
            else if (kind == PageKind.Player)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_player_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnPlayerEvent, &handle);
            }
            else if (kind == PageKind.Calendar)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_calendar_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnCalendarEvent, &handle);
            }
            else if (kind == PageKind.HomeSections)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_home_sections_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnSectionsEvent, &handle);
            }
            else if (kind == PageKind.Pictures)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_pictures_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnPicturesEvent, &handle);
            }
            else if (kind == PageKind.SignIn)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_signin_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnSignInEvent, &handle);
            }
            else if (kind == PageKind.Detail)
            {
                fixed (byte* path = assets)
                    hr = bale_ui_detail_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        &OnDetailEvent, &handle);
            }
            else
            {
                var name = Encoding.UTF8.GetBytes(title ?? string.Empty);
                fixed (byte* path = assets)
                fixed (byte* text = name)
                    hr = bale_ui_grid_open(nativeCompositor, nativeContainer, width, height, scale, path, (nuint)assets.Length,
                        text, (nuint)name.Length, 0, &OnGridEvent, &handle);
            }
            if (hr < 0)
            {
                return Failed($"{kind} open failed 0x{unchecked((uint)hr):X8}");
            }
#if DEBUG_SERVER
            LastOpenFailure = null;
#endif
            Current = new RustUi(handle) { App = appPage };
            if (!_fieldEventsSet)
            {
                _fieldEventsSet = true;
                Check("field events", bale_ui_field_events(&OnFieldEvent));
            }
            HookAccent();
            Current.SendAccent();
            return Current;
        }
        catch (Exception ex)
        {
            // Includes a missing DLL: not every debug build packages it.
            return Failed($"{kind} open failed ({ex.GetType().Name} 0x{unchecked((uint)ex.HResult):X8})");
        }
        finally
        {
            if (nativeContainer != 0) Marshal.Release(nativeContainer);
            if (nativeCompositor != 0) Marshal.Release(nativeCompositor);
        }
    }

    private static Windows.UI.ViewManagement.AccessibilitySettings? _accessibility;

    /// <summary>
    /// Once: the open page follows the viewer's accent (ProfileAccent: Settings › Appearance › Accent colour) and high
    /// contrast's system colour (ui-tokens "Xbox high contrast on"), as ShellPage's top-bar mark does.
    /// </summary>
    private static void HookAccent()
    {
        if (_accessibility is not null) return;
        _accessibility = new Windows.UI.ViewManagement.AccessibilitySettings();
        var dispatcher = Windows.UI.Core.CoreWindow.GetForCurrentThread()?.Dispatcher;
        _accessibility.HighContrastChanged += (_, _) =>
            _ = dispatcher?.RunAsync(Windows.UI.Core.CoreDispatcherPriority.Normal, () => Current?.SendAccent());
        ProfileAccent.Changed += () => Current?.SendAccent();
    }

    /// <summary>The accent ARGB the XAML pages draw with now.</summary>
    internal static uint AccentArgb()
    {
        if (_accessibility?.HighContrast == true)
        {
            var c = new Windows.UI.ViewManagement.UISettings().UIElementColor(Windows.UI.ViewManagement.UIElementType.WindowText);
            return (uint)c.A << 24 | (uint)c.R << 16 | (uint)c.G << 8 | c.B;
        }
        return ProfileAccent.Mark;
    }

    private void SendAccent() => Check("accent", bale_ui_set_accent(_handle, AccentArgb()));

    private readonly HashSet<Windows.System.VirtualKey> _pressed = new();

    /// <summary>What the page's text fields (bale_ui_field_events) say.</summary>
    internal enum FieldEventKind { Text = 1, Submit = 2, KeyboardShown = 3, KeyboardHidden = 4 }

    private static bool _fieldEventsSet;
    private Action<FieldEventKind, string, string>? _fieldEvents;

    /// <summary>Where this page's text fields' events go (RustTextFields).</summary>
    internal void OnFields(Action<FieldEventKind, string, string>? events) => _fieldEvents = events;

    /// <summary>The page's text fields from now on (bale_ui_field_set's JSON): Rust draws and edits them.</summary>
    internal bool SetFields(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        int hr;
        fixed (byte* text = bytes) hr = bale_ui_field_set(_handle, text, (nuint)bytes.Length);
        Check("fields", hr);
        return hr >= 0;
    }

    /// <summary>The host's text for field <paramref name="id"/>; Rust says nothing back.</summary>
    internal void SetFieldText(string id, string text)
    {
        var name = Encoding.UTF8.GetBytes(id);
        var value = Encoding.UTF8.GetBytes(text);
        fixed (byte* n = name)
        fixed (byte* v = value)
            Check("field text", bale_ui_field_text(_handle, n, (nuint)name.Length, v, (nuint)value.Length));
    }

    /// <summary>Typing goes to field <paramref name="id"/>, or nowhere (null: the keyboard closes).</summary>
    internal void FocusField(string? id)
    {
        var name = Encoding.UTF8.GetBytes(id ?? string.Empty);
        fixed (byte* n = name) Check("field focus", bale_ui_field_focus(_handle, n, (nuint)name.Length));
    }

    /// <summary>Opens or closes the on-screen keyboard for the focused field.</summary>
    internal void FieldKeyboard(bool show) => Check("field keyboard", bale_ui_field_keyboard(_handle, show ? 1 : 0));

    [UnmanagedCallersOnly]
    private static void OnFieldEvent(int kind, byte* id, nuint idLength, byte* text, nuint length)
    {
        try
        {
            var name = idLength == 0 ? string.Empty : Encoding.UTF8.GetString(id, checked((int)idLength));
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._fieldEvents?.Invoke((FieldEventKind)kind, name, value);
        }
        catch (Exception ex)
        {
            // Never the text: it can be a password.
            Log.Error("Rust field event", ex);
        }
    }

    /// <summary>A failure (the page is gone) reads as <see cref="KeyReply.NotHandled"/>, so that Back still leaves.</summary>
    internal KeyReply Key(Windows.System.VirtualKey key, bool down, bool repeat)
    {
        // A release whose press this page never got (the press closed a menu or panel above it, or moved focus
        // here) is not the page's: Back's release would leave the page a second time.
        if (down) _pressed.Add(key);
        else if (!_pressed.Remove(key))
        {
#if DEBUG_SERVER
            DebugNavigationHistory.Shared.Add("key", $"rust page {key} up dropped (press went elsewhere)");
#endif
            return KeyReply.NotHandled;
        }
        var reply = bale_ui_key(_handle, (int)key, down ? 1 : 0, repeat ? 1 : 0);
        // navlog "key": what reached the Rust page and what it did (a release from the page before shows here).
#if DEBUG_SERVER
        if (!repeat) DebugNavigationHistory.Shared.Add("key", $"rust page {key} {(down ? "down" : "up")} reply={reply}");
#endif
        return reply >= 0 ? (KeyReply)reply : KeyReply.NotHandled;
    }

    internal void SetFocused(bool focused) => Check("focus", bale_ui_focus(_handle, focused ? 1 : 0));

    internal void Resize(float width, float height, float scale) => Check("resize", bale_ui_resize(_handle, width, height, scale));

    internal void Suspend() => Check("suspend", bale_ui_suspend(_handle));

    internal void Resume() => Check("resume", bale_ui_resume(_handle));

    /// <summary>
    /// Gives the grid the UTF-8 JSON of <see cref="Bale.Core.Browse.GridCards.Grid"/>, read before this returns: replacing its
    /// items, or after them.
    /// </summary>
    internal void SetItems(ReadOnlySpan<byte> json, bool append, int focus = -1, int line = 0)
    {
        fixed (byte* text = json) Check("items", bale_ui_grid_set_items(_handle, text, (nuint)json.Length, append ? 1 : 0, focus, line));
    }

    /// <summary>One item anew in its place: the same JSON with that item alone. Focus and the page's place stay.</summary>
    internal void SetCard(int index, ReadOnlySpan<byte> json)
    {
        fixed (byte* text = json) Check("card", bale_ui_grid_set_card(_handle, index, text, (nuint)json.Length));
    }

    internal void SetState(GridState state, string? heading = null, string? hint = null)
    {
        var first = Encoding.UTF8.GetBytes(heading ?? string.Empty);
        var second = Encoding.UTF8.GetBytes(hint ?? string.Empty);
        fixed (byte* a = first)
        fixed (byte* b = second)
            Check("state", bale_ui_grid_set_state(_handle, (int)state, a, (nuint)first.Length, b, (nuint)second.Length));
    }

    internal void SetMore(GridMore more) => Check("more", bale_ui_grid_set_more(_handle, (int)more));

    /// <summary>The picture of <paramref name="key"/> is the file at <paramref name="path"/>, or null when it can't be had.</summary>
    internal void Picture(string key, string? path, bool cached = false)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("picture", bale_ui_grid_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0), cached ? 1 : 0));
    }

    internal void FocusItem(int index) => Check("focus item", bale_ui_grid_focus_item(_handle, index));

    /// <summary>The title line's count, caption and pills: <see cref="Bale.Core.Browse.RustGridPages.HeaderJson"/>.</summary>
    internal void SetHeader(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("header", bale_ui_grid_set_header(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>
    /// Makes the grid a person's page, or updates its info box: <see cref="Bale.Core.Browse.RustPersonItems.PersonJson"/>.
    /// </summary>
    internal void SetPerson(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("person", bale_ui_grid_set_person(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>Search's People rail: <see cref="Bale.Core.Browse.RustSearchItems.PeopleJson"/>; an empty list takes it away.</summary>
    internal void SetPeople(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("people", bale_ui_grid_set_people(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>Puts focus on person <paramref name="index"/> of Search's People rail, without a slide.</summary>
    internal void FocusPerson(int index) => Check("focus person", bale_ui_grid_focus_person(_handle, index));

    /// <summary>Puts focus on the header's pill <paramref name="index"/>.</summary>
    internal void FocusControl(int index) => Check("focus control", bale_ui_grid_focus_control(_handle, index));

    /// <summary>The button under an empty page's message or an error's Retry (Clear filters); null removes it.</summary>
    internal void SetAction(string? label)
    {
        var bytes = Encoding.UTF8.GetBytes(label ?? string.Empty);
        fixed (byte* text = bytes) Check("action", bale_ui_grid_set_action(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>
    /// The landing's rows as UTF-8 JSON, read before this returns: <see cref="Bale.Core.Browse.LandingRows.Landing"/>,
    /// <see cref="Bale.Core.Requests.RequestRows.Draw"/>; focus on (row, column) when there is such a card (-1: the first
    /// row, on its own column).
    /// </summary>
    internal void SetRows(ReadOnlySpan<byte> json, int row, int column)
    {
        fixed (byte* text = json) Check("rows", bale_ui_landing_set_rows(_handle, text, (nuint)json.Length, row, column));
    }

    internal void SetLandingState(LandingState state, string? heading = null, string? hint = null, string? button = null)
    {
        var first = Encoding.UTF8.GetBytes(heading ?? string.Empty);
        var second = Encoding.UTF8.GetBytes(hint ?? string.Empty);
        var third = Encoding.UTF8.GetBytes(button ?? string.Empty);
        fixed (byte* a = first)
        fixed (byte* b = second)
        fixed (byte* c = third)
            Check("landing state", bale_ui_landing_set_state(_handle, (int)state, a, (nuint)first.Length, b, (nuint)second.Length,
                c, (nuint)third.Length));
    }

    /// <summary>What was learned of a card later (ratings, the credit): <see cref="Bale.Core.Browse.RustLandingItems.HeroJson"/>.</summary>
    internal void SetHero(string json) => SetHero(Encoding.UTF8.GetBytes(json));

    /// <summary>The same from UTF-8 bytes, read before this returns: <see cref="Bale.Core.Requests.RequestRows.SetTitle"/>.</summary>
    internal void SetHero(ReadOnlySpan<byte> json)
    {
        fixed (byte* text = json) Check("hero", bale_ui_landing_set_hero(_handle, text, (nuint)json.Length));
    }

    internal void LandingPicture(string key, string? path, bool cached = false)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("landing picture", bale_ui_landing_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0), cached ? 1 : 0));
    }

    /// <summary>The focused card's art at rest, in view pixels from the page's top left; null when no card has focus.</summary>
    internal Windows.Foundation.Rect? FocusedArt()
    {
        float* rect = stackalloc float[4];
        var hr = bale_ui_landing_focused_art(_handle, rect);
        Check("focused art", hr);
        return hr == 0 ? new Windows.Foundation.Rect(rect[0], rect[1], rect[2], rect[3]) : null;
    }

    internal void FocusCard(int row, int column) => Check("focus card", bale_ui_landing_focus_card(_handle, row, column));

    /// <summary>The hero and the actions alone (ABI 9), from the same JSON, read before this returns; the sections stay, and
    /// focus unless the JSON puts it on an action.</summary>
    internal void SetDetailTop(ReadOnlySpan<byte> json)
    {
        fixed (byte* text = json) Check("detail top", bale_ui_detail_set_top(_handle, text, (nuint)json.Length));
    }

    /// <summary>The Detail page, from its JSON as UTF-8, read before this returns: the drawing of
    /// <see cref="Bale.Core.Detail.TitlePage"/> or of Request Detail. Focus where that puts it, else on card (section, column)
    /// when both are 0 or more, else where it was.</summary>
    internal void SetDetail(ReadOnlySpan<byte> json, int section = -1, int column = -1)
    {
        fixed (byte* text = json) Check("detail", bale_ui_detail_set(_handle, text, (nuint)json.Length, section, column));
    }

    internal void SetDetailState(DetailState state, string? heading = null, string? button = null)
    {
        var first = Encoding.UTF8.GetBytes(heading ?? string.Empty);
        var second = Encoding.UTF8.GetBytes(button ?? string.Empty);
        fixed (byte* a = first)
        fixed (byte* b = second)
            Check("detail state", bale_ui_detail_set_state(_handle, (int)state, a, (nuint)first.Length, b, (nuint)second.Length));
    }

    internal void DetailPicture(string key, string? path, bool cached = false)
    {
        var name = Encoding.UTF8.GetBytes(key);
        var file = path is null ? null : Encoding.UTF8.GetBytes(path);
        fixed (byte* k = name)
        fixed (byte* p = file)
            Check("detail picture", bale_ui_detail_picture(_handle, k, (nuint)name.Length, p, (nuint)(file?.Length ?? 0), cached ? 1 : 0));
    }

    /// <summary>The action's resting rect as fractions of the page width, for menus anchored to it.</summary>
    internal Windows.Foundation.Rect? DetailActionRect(int index)
    {
        float* rect = stackalloc float[4];
        var hr = bale_ui_detail_action_rect(_handle, (uint)index, rect);
        Check("action rect", hr);
        return hr == 0 ? new Windows.Foundation.Rect(rect[0], rect[1], rect[2], rect[3]) : null;
    }

    internal void FocusAction(int index) => Check("focus action", bale_ui_detail_focus_action(_handle, index));

    /// <summary>Gives Settings <see cref="Bale.Core.Settings.RustSettingsRows"/>' JSON: its categories and lines as they are now.</summary>
    internal void SetSettings(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("settings", bale_ui_settings_set(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>Focus on a category (<paramref name="row"/> -1) or its row, without a slide.</summary>
    internal void FocusSettings(int category, int row) => Check("settings focus", bale_ui_settings_focus(_handle, category, row));

    /// <summary>Opens Settings' choice panel from <see cref="Bale.Core.Settings.RustSettingsRows.ChoiceJson"/>.</summary>
    internal void OpenChoice(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("settings choice", bale_ui_settings_choice(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>Closes Settings' choice panel with nothing chosen; false when none was open.</summary>
    internal bool CloseChoice() => bale_ui_settings_choice_close(_handle) == 0;

    /// <summary>Opens the shared choice panel over the profile editor, or updates its checks when no overlay is supplied.</summary>
    internal bool SetSignInChoice(string json, Windows.UI.Composition.ContainerVisual? overlay = null)
    {
        nint nativeOverlay = 0;
        try
        {
            if (overlay is not null) nativeOverlay = WinRT.MarshalInspectable<object>.FromManaged(overlay);
            var bytes = Encoding.UTF8.GetBytes(json);
            int hr;
            fixed (byte* text = bytes) hr = bale_ui_signin_choice(_handle, nativeOverlay, text, (nuint)bytes.Length);
            Check("profile choice", hr);
            return hr == 0;
        }
        finally
        {
            if (nativeOverlay != 0) Marshal.Release(nativeOverlay);
        }
    }

    internal void CloseSignInChoice() => Check("profile choice close", bale_ui_signin_choice_close(_handle));

    /// <summary>Opens Settings' accent chooser from <see cref="Bale.Core.Settings.RustSettingsRows.AccentJson"/>.</summary>
    internal void OpenAccent(string json)
    {
        var bytes = Encoding.UTF8.GetBytes(json);
        fixed (byte* text = bytes) Check("settings accent", bale_ui_settings_accent(_handle, text, (nuint)bytes.Length));
    }

    /// <summary>The host's Back on the accent chooser: false when it wasn't open.</summary>
    internal bool AccentBack() => bale_ui_settings_accent_back(_handle) == 0;

    [UnmanagedCallersOnly]
    private static void OnSettingsEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._settingsEvents?.Invoke((SettingsEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust settings event", ex);
        }
    }

    [UnmanagedCallersOnly]
    private static void OnDetailEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            var what = (DetailEventKind)kind;
            var subject = what is DetailEventKind.Card or DetailEventKind.Focus or DetailEventKind.Tab
                ? RustDetailSubject.Read(value) : RustDetailSubject.None;
            Current?._detailEvents?.Invoke(what, first, second, value, subject);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail event", ex);
        }
    }

    [UnmanagedCallersOnly]
    private static void OnLandingEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._landingEvents?.Invoke((LandingEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            Log.Error("Rust landing event", ex);
        }
    }

    // The DLL posts events to this thread's queue; the open page is the only one that gets them.
    [UnmanagedCallersOnly]
    private static void OnGridEvent(int kind, int first, int second, byte* text, nuint length)
    {
        try
        {
            var value = length == 0 ? string.Empty : Encoding.UTF8.GetString(text, checked((int)length));
            Current?._events?.Invoke((GridEventKind)kind, first, second, value);
        }
        catch (Exception ex)
        {
            // An exception must not cross into Rust.
            Log.Error("Rust grid event", ex);
        }
    }

#if DEBUG_SERVER
    /// <summary>What the open page shows and how, when its logic is Rust; empty for the others.</summary>
    internal static string DescribeApp()
    {
        byte* text = null;
        nuint length = 0;
        if (Current?.App is not { } app || bale_app_describe(app.Id, &text, &length) != 0) return string.Empty;
        try
        {
            return Encoding.UTF8.GetString(text, checked((int)length));
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }

    /// <summary>The next page of cards that a page reads itself gets no answer (`fault catalog`).</summary>
    internal static void FailNextAppRead() => bale_app_fail_next_read();

    /// <summary>The DLL's measurements as JSON, of the open page or of the process alone.</summary>
    internal static string Stats()
    {
        byte* text = null;
        nuint length = 0;
        var hr = bale_ui_stats(Current?._handle ?? 0, &text, &length);
        if (hr < 0) return $"unavailable (0x{unchecked((uint)hr):X8})";
        try
        {
            return Encoding.UTF8.GetString(text, checked((int)length));
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }
#endif

#if DEBUG_SERVER
    /// <summary>The open landing, grid or Detail page at rest as Trueline screen JSON (epx from the screen's top left), or null
    /// with the reason: no Rust page, Home (not supported), or a page not built yet.</summary>
    internal static (string? Json, string Reason) Trueline()
    {
        if (Current is not { _handle: not 0 } page) return (null, "no Rust page is open");
        byte* text = null;
        nuint length = 0;
        var hr = bale_ui_trueline(page._handle, &text, &length);
        if (hr == unchecked((int)0x80004001)) return (null, "this Rust page has no Trueline export (Home)");
        if (hr < 0) return (null, $"bale_ui_trueline failed (0x{unchecked((uint)hr):X8})");
        if (hr == 1 || text == null) return (null, "the page is not built yet");
        try
        {
            return (Encoding.UTF8.GetString(text, checked((int)length)), "");
        }
        finally
        {
            bale_ui_free(text, length);
        }
    }
#endif

    public void Dispose() => Close(false);

    private void Close(bool transition)
    {
        if (_handle == 0) return;
        Check("close", bale_ui_close(_handle, transition ? 1 : 0));
        _handle = 0;
        _events = null;
        _requests = null;
        _fieldEvents = null;
        _landingEvents = null;
        _detailEvents = null;
        if (ReferenceEquals(Current, this)) Current = null;
    }

    private static void Check(string what, int hr)
    {
        if (hr < 0) Log.Info($"Rust UI: {what} failed 0x{unchecked((uint)hr):X8}");
    }
}
