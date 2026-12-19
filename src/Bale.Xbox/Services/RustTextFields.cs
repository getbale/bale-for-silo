using System.Text;
using System.Text.Json;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Services;

/// <summary>
/// The text fields of a Rust page (bale_ui ABI 48): Rust draws them and edits them through Windows.UI.Text.Core (the
/// on-screen keyboard, a USB keyboard, input methods). Each stands for a XAML TextBox or PasswordBox, its twin, which
/// stays in the page, invisible, where the field is drawn: it keeps the text (the page's handlers, validation and
/// Save run off its TextChanged as before), its place and its focus calls. Focus asked for on a twin goes to the
/// host instead and makes its field the one typing goes to (<see cref="Activating"/> lets the page move its Rust
/// focus there too).
/// </summary>
internal sealed class RustTextFields
{
    internal enum FieldLook { Pill, Search }

    internal sealed class Field
    {
        internal required string Id { get; init; }
        internal required Control Twin { get; init; }
        internal FieldLook Look { get; init; }
        /// <summary>A Lucide icon name (search, user, lock), or null.</summary>
        internal string? Icon { get; init; }
        /// <summary>The keyboard's layout: text, search, url, name, number, password.</summary>
        internal string Scope { get; init; } = "text";
        /// <summary>always: Left and Right move the caret; keyboard: only while the on-screen keyboard is up.</summary>
        internal string Caret { get; init; } = "always";
        /// <summary>Whether Select and Enter may open the keyboard now (sign-in: not while connecting).</summary>
        internal Func<bool>? Opens { get; init; }
        /// <summary>Keys the field leaves go on to the Rust page (true), or come back to the host to route (Search).</summary>
        internal bool PageKeys { get; init; } = true;
    }

    // SkylineSearchTextBoxStyle: the icon column is 48 wide with a 20 glyph, the placeholder 15.5 (Skyline.xaml).
    private const double SearchIconColumn = 48;
    private const double SearchIconSize = 20;
    private const double SearchHintSize = 15.5;
    /// <summary>XAML's MaxLength 0 is no limit: the field's then takes this many UTF-16 units.</summary>
    private const int NoLimit = 4096;

    private readonly RustGridHost _host;
    private readonly List<Field> _fields = [];
    private RustUi? _rust;
    private bool _fromRust;
    private string? _sent;
    /// <summary>The fields Rust has now: a text or focus sent for any other one is lost.</summary>
    private List<Field> _drawn = [];

    internal RustTextFields(RustGridHost host) => _host = host;

    /// <summary>The field typing goes to, or null.</summary>
    internal Field? Active { get; private set; }

    /// <summary>Whether Rust has the fields now (between <see cref="Attach"/> and <see cref="Detach"/>).</summary>
    internal bool Attached => _rust is { IsOpen: true };

    internal bool KeyboardVisible { get; private set; }

    /// <summary>Focus was asked for on a field's twin (or Rust's focus reached it): the page makes it the active field.</summary>
    internal event Action<Field>? Activating;

    /// <summary>The keyboard's done key, or Enter while it is up.</summary>
    internal event Action<Field>? Submitted;

    internal event Action<bool>? KeyboardChanged;

    internal Field Add(Field field)
    {
        _fields.Add(field);
        var twin = field.Twin;
        twin.GettingFocus += (_, args) => OnTwinGettingFocus(field, args);
        twin.IsEnabledChanged += (_, _) => Sync();
        switch (twin)
        {
            case TextBox box:
                box.TextChanged += (_, _) => Push(field);
                break;
            case PasswordBox box:
                box.PasswordChanged += (_, _) => Push(field);
                break;
        }
        return field;
    }

    internal Field? Find(Control twin) => _fields.FirstOrDefault(field => ReferenceEquals(field.Twin, twin));

    internal static string Text(Field field) => field.Twin switch
    {
        TextBox box => box.Text,
        PasswordBox box => box.Password,
        _ => string.Empty,
    };

    /// <summary>Rust has a page open: the fields are drawn there from now on, their twins invisible.</summary>
    internal void Attach(RustUi rust)
    {
        if (ReferenceEquals(_rust, rust)) return;
        _rust = rust;
        _sent = null;
        _drawn = [];
        rust.OnFields(OnEvent);
        Sync();
    }

    /// <summary>The Rust page closed: nothing is active, the twins are what they were.</summary>
    internal void Detach()
    {
        _rust = null;
        _sent = null;
        _drawn = [];
        Active = null;
        KeyboardVisible = false;
    }

    /// <summary>
    /// What a page does where it focused a field's twin: while Rust draws the field, Rust's field becomes the active
    /// one (<see cref="Activating"/>) and the host takes focus; otherwise the twin takes it as before.
    /// </summary>
    internal bool TryFocus(Control twin)
    {
        if (!Attached || Find(twin) is not { } field || !twin.IsEnabled || !IsShown(twin))
            return twin.Focus(FocusState.Programmatic);
        Activating?.Invoke(field);
        if (_host.FocusState == FocusState.Unfocused) _host.Focus(FocusState.Programmatic);
        return true;
    }

    /// <summary>
    /// Sends the fields' looks and places, as the twins are laid out now. A field Rust gets for the first time (or
    /// again: it forgets one that was hidden) also gets its text, and focus if typing goes to it.
    /// </summary>
    internal void Sync()
    {
        if (_rust is not { IsOpen: true } rust) return;
        var tokens = LayoutV2.Tokens;
        var signIn = SignInLayout.Xbox;
        var origin = _host.TransformToVisual(null).TransformPoint(new Windows.Foundation.Point(0, 0));
        var drawn = new List<Field>();
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartObject();
            json.WriteStartArray("origin");
            json.WriteNumberValue(Math.Round(origin.X, 2));
            json.WriteNumberValue(Math.Round(origin.Y, 2));
            json.WriteEndArray();
            json.WriteStartArray("fields");
            foreach (var field in _fields)
            {
                var twin = field.Twin;
                if (twin.Visibility != Visibility.Visible || twin.ActualWidth <= 0 || !IsShown(twin)) continue;
                var box = twin.TransformToVisual(_host).TransformBounds(new Windows.Foundation.Rect(0, 0, twin.ActualWidth, twin.ActualHeight));
                drawn.Add(field);
                json.WriteStartObject();
                json.WriteString("id", field.Id);
                json.WriteString("look", field.Look == FieldLook.Search ? "search" : "pill");
                json.WriteStartArray("rect");
                foreach (var v in new[] { box.X, box.Y, box.Width, box.Height }) json.WriteNumberValue(Math.Round(v, 2));
                json.WriteEndArray();
                json.WriteNumber("radius", tokens.ButtonRadius);
                if (field.Icon is { } icon) json.WriteString("icon", icon);
                if (field.Look == FieldLook.Search)
                {
                    json.WriteNumber("icon_size", SearchIconSize);
                    json.WriteNumber("icon_left", (SearchIconColumn - SearchIconSize) / 2);
                    json.WriteNumber("text_left", SearchIconColumn);
                    json.WriteNumber("hint_size", SearchHintSize);
                }
                else
                {
                    json.WriteNumber("icon_size", signIn.IconSize);
                    json.WriteNumber("icon_left", tokens.GapMedium);
                    json.WriteNumber("text_left", field.Icon is null ? tokens.GapMedium : signIn.FieldTextLeft);
                    json.WriteNumber("hint_size", tokens.Body.Size);
                }
                json.WriteNumber("text_right", tokens.GapMedium);
                json.WriteNumber("text_size", tokens.Body.Size);
                json.WriteNumber("line", tokens.Body.LineHeight);
                json.WriteString("placeholder", Placeholder(twin));
                json.WriteString("scope", field.Scope);
                var password = twin is PasswordBox;
                json.WriteBoolean("password", password);
                json.WriteBoolean("revealed", twin is PasswordBox { PasswordRevealMode: PasswordRevealMode.Visible });
                var limit = twin switch { TextBox t => t.MaxLength, PasswordBox p => p.MaxLength, _ => 0 };
                json.WriteNumber("limit", limit > 0 ? limit : NoLimit);
                json.WriteString("caret", field.Caret);
                json.WriteBoolean("enabled", twin.IsEnabled);
                json.WriteBoolean("opens", twin.IsEnabled && (field.Opens?.Invoke() ?? true));
                json.WriteBoolean("page_keys", field.PageKeys);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteEndObject();
        }
        var sent = Encoding.UTF8.GetString(stream.ToArray());
        // Pages call this on every layout pass: only a change goes to Rust.
        if (sent == _sent || !rust.SetFields(sent)) return;
        _sent = sent;
        var added = drawn.Where(field => !_drawn.Contains(field)).ToList();
        _drawn = drawn;
        foreach (var field in added)
        {
            rust.SetFieldText(field.Id, Text(field));
            if (ReferenceEquals(Active, field)) rust.FocusField(field.Id);
        }
    }

    /// <summary>Makes <paramref name="field"/> the one typing goes to (null: none, and the keyboard closes).</summary>
    internal void Focus(Field? field)
    {
        if (_rust is not { IsOpen: true } rust) return;
        if (ReferenceEquals(Active, field)) return;
        Active = field;
        rust.FocusField(field?.Id);
        if (field is not null) Announce(field);
    }

    internal void ShowKeyboard()
    {
        if (Active is { } field && field.Twin.IsEnabled && (field.Opens?.Invoke() ?? true)) _rust?.FieldKeyboard(true);
    }

    internal void HideKeyboard() => _rust?.FieldKeyboard(false);

    private static string Placeholder(Control twin) => twin switch
    {
        TextBox t => t.PlaceholderText ?? string.Empty,
        PasswordBox p => p.PlaceholderText ?? string.Empty,
        _ => string.Empty,
    };

    /// <summary>Visible on screen but for the opacity the Rust page gives the XAML page's parts.</summary>
    private static bool IsShown(UIElement element)
    {
        for (DependencyObject? at = element; at is not null; at = Windows.UI.Xaml.Media.VisualTreeHelper.GetParent(at))
            if (at is UIElement { Visibility: Visibility.Collapsed }) return false;
        return true;
    }

    private void Announce(Field field)
    {
        var twin = field.Twin;
        var name = AutomationProperties.GetName(twin);
        if (string.IsNullOrEmpty(name)) name = Placeholder(twin);
        _host.FieldFocused(name, twin is PasswordBox ? string.Empty : Text(field), twin is PasswordBox,
            twin.IsEnabled ? value => SetText(field, value) : null);
    }

    /// <summary>A screen reader's text for a field: the twin takes it, and Rust from the twin.</summary>
    private static void SetText(Field field, string value)
    {
        switch (field.Twin)
        {
            case TextBox box: box.Text = value; break;
            case PasswordBox box: box.Password = value; break;
        }
    }

    private void OnTwinGettingFocus(Field field, GettingFocusEventArgs args)
    {
        if (!Attached) return;
        // The twin never takes focus while Rust draws it: the host does, and the field gets the typing.
        if (!args.TrySetNewFocusedElement(_host)) return;
        args.Handled = true;
        Activating?.Invoke(field);
    }

    /// <summary>The twin's text changed (the page set it, or Rust did): Rust gets the page's.</summary>
    private void Push(Field field)
    {
        if (_fromRust || _rust is not { IsOpen: true } rust) return;
        rust.SetFieldText(field.Id, Text(field));
        if (ReferenceEquals(Active, field)) Announce(field);
    }

    private void OnEvent(RustUi.FieldEventKind kind, string id, string text)
    {
        switch (kind)
        {
            case RustUi.FieldEventKind.Text:
                if (_fields.FirstOrDefault(f => f.Id == id) is not { } field) return;
                _fromRust = true;
                try
                {
                    // The twin's own handlers run as they did for typing in it.
                    SetText(field, text);
                }
                finally
                {
                    _fromRust = false;
                }
                if (ReferenceEquals(Active, field)) Announce(field);
                break;
            case RustUi.FieldEventKind.Submit:
                if (_fields.FirstOrDefault(f => f.Id == id) is { } submitted) Submitted?.Invoke(submitted);
                break;
            case RustUi.FieldEventKind.KeyboardShown:
            case RustUi.FieldEventKind.KeyboardHidden:
                KeyboardVisible = kind == RustUi.FieldEventKind.KeyboardShown;
                KeyboardChanged?.Invoke(KeyboardVisible);
                break;
        }
    }
}
