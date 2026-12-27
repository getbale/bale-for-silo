using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.System;
using Windows.UI.ViewManagement;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox.Controls;

/// <summary>
/// Search's text field and its Clear button, on the search line of a page that Rust draws (native/bale-app's search_page.rs),
/// which leaves room for them. Rust also draws the field (<see cref="RustTextFields"/>), where the text box stays laid out,
/// invisible, and keeps the text; Clear is XAML's. Focus alone never opens the keyboard (TvSearchScreen.kt's
/// read-only-until-Select field).
/// </summary>
internal sealed class SearchField : StackPanel
{
    private readonly TextBox _box;
    private readonly Button _clear;
    private readonly RustTextFields _fields;

    internal SearchField(RustGridHost host)
    {
        var tokens = LayoutV2.Tokens;
        Orientation = Orientation.Horizontal;
        HorizontalAlignment = HorizontalAlignment.Left;
        VerticalAlignment = VerticalAlignment.Top;
        UseLayoutRounding = false;
        // Hidden until the page is open, so that a failed open shows its error state alone (ST-6).
        Visibility = Visibility.Collapsed;
        Margin = new Thickness(tokens.ContentLeft, tokens.SearchHeaderTop, 0, 0);
        Height = tokens.ButtonHeight;
        _box = new TextBox
        {
            Style = (Style)Application.Current.Resources["SkylineSearchTextBoxStyle"],
            InputScope = new InputScope { Names = { new InputScopeName(InputScopeNameValue.Search) } },
            PreventKeyboardDisplayOnProgrammaticFocus = true,
            Opacity = 0,
            Width = tokens.SearchFieldWidth,
            Height = tokens.ButtonHeight,
            MinHeight = 0,
            FontSize = tokens.Body.Size,
            FontFamily = LayoutV2.Inter,
            CornerRadius = new CornerRadius(tokens.ButtonRadius),
            Padding = new Thickness(0, 0, tokens.GapMedium, 0),
        };
        _clear = new Button
        {
            Style = (Style)Application.Current.Resources["SkylineSearchClearButtonStyle"],
            Visibility = Visibility.Collapsed,
            Width = tokens.PillHeight,
            Height = tokens.PillHeight,
            CornerRadius = new CornerRadius(tokens.TabRadius),
            VerticalAlignment = VerticalAlignment.Center,
            Margin = new Thickness(tokens.GapSmall, 0, 0, 0),
        };
        AutomationProperties.SetName(_clear, "Clear search");
        Children.Add(_box);
        Children.Add(_clear);

        // Left and Right move the caret; Right at the end of the text reaches Clear (TvSearchScreen.kt).
        _fields = new RustTextFields(host);
        _fields.Add(new RustTextFields.Field
        {
            Id = "query",
            Twin = _box,
            Look = RustTextFields.FieldLook.Search,
            Icon = "search",
            Scope = "search",
            Caret = "always",
            PageKeys = false,
        });
        _fields.Activating += field =>
        {
            Entered?.Invoke();
            _fields.Focus(field);
        };
        _box.GotFocus += (_, _) => Entered?.Invoke();
        _box.SizeChanged += (_, _) => _fields.Sync();
        _box.TextChanged += (_, _) =>
        {
            _clear.Visibility = _box.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
            Typed?.Invoke(_box.Text);
        };
        _clear.GotFocus += (_, _) => Entered?.Invoke();
        _clear.Click += (_, _) => Clear();
    }

    /// <summary>The text is another one now, whoever changed it.</summary>
    internal event Action<string>? Typed;

    /// <summary>The field or its Clear button gets focus.</summary>
    internal event Action? Entered;

    /// <summary>Down: focus goes to the page below.</summary>
    internal event Action? Left;

    /// <summary>Typing goes to the field: it has the host's keys, and the page has none.</summary>
    internal bool IsTyping => _fields.Active is not null;

    /// <summary>The page is open and draws the field from now on.</summary>
    internal void Attach(RustUi rust)
    {
        Visibility = Visibility.Visible;
        _fields.Attach(rust);
    }

    internal void Detach()
    {
        Visibility = Visibility.Collapsed;
        _fields.Detach();
    }

    /// <summary>The host is laid out anew.</summary>
    internal void Sync() => _fields.Sync();

    internal void Show(string text, string placeholder)
    {
        _box.PlaceholderText = placeholder;
        if (_box.Text != text) _box.Text = text;
        _fields.Sync();
    }

    /// <summary>Focus to the field: to the host, once Rust draws it, whose keys are the field's then.</summary>
    internal void Enter() => _box.Focus(FocusState.Programmatic);

    /// <summary>The field has focus no more: it stops typing, and its keyboard closes.</summary>
    internal void Leave() => _fields.Focus(null);

    private void Clear()
    {
        // TvSearchScreen.kt onClearQuery: focus back to the field, the text gone, the keyboard open.
        Enter();
        _box.Text = string.Empty;
        try
        {
            if (IsTyping) _fields.ShowKeyboard();
            else InputPane.GetForCurrentView().TryShow();
        }
        catch (Exception ex)
        {
            Log.Error("Search clear keyboard", ex);
        }
    }

    /// <summary>
    /// The directions on Clear, and on the text box while Rust doesn't draw the field: Up to the top bar, Down to the page,
    /// Right from the end of the text to Clear and Left back. Null for any other element or key.
    /// </summary>
    internal FocusRoute? Route(DependencyObject? source, FocusInput input)
    {
        var inBox = XamlFocusRouter.Within(source, _box);
        var onClear = XamlFocusRouter.Within(source, _clear);
        if (!inBox && !onClear) return null;
        switch (input)
        {
            case FocusInput.Up:
                ShellPage.Current?.FocusSelectedTab();
                break;
            case FocusInput.Down:
                Left?.Invoke();
                break;
            case FocusInput.Right when inBox:
                if (_clear.Visibility != Visibility.Visible || _box.SelectionLength != 0 || _box.SelectionStart < _box.Text.Length) return null;
                _clear.Focus(FocusState.Keyboard);
                break;
            case FocusInput.Left when onClear:
                Enter();
                break;
            case FocusInput.Right when onClear:
                break;
            default:
                return null;
        }
        return new FocusRoute(FocusRouteKind.Stop);
    }

    /// <summary>
    /// A key that the field didn't use for its caret, its text or its keyboard: the directions, as <see cref="Route"/>.
    /// </summary>
    /// <returns>False: it isn't the field's, such as Back.</returns>
    internal bool Direction(VirtualKey key)
    {
        int vertical = SettingsInput.VerticalStep(key), horizontal = SettingsInput.HorizontalStep(key);
        if (vertical < 0) ShellPage.Current?.FocusSelectedTab();
        else if (vertical > 0) Left?.Invoke();
        else if (horizontal > 0 && _clear.Visibility == Visibility.Visible) _clear.Focus(FocusState.Keyboard);
        else return horizontal != 0;
        return true;
    }
}
