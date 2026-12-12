using Bale.Core.Layout;
using Bale.Core.Profiles;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox;

/// <summary>
/// Choose a picture, over the profile editor. The form is the editor's: only Select on a picture (or on Initials)
/// changes it; looking at other styles doesn't.
/// </summary>
public sealed partial class ProfilePicturePage : Page, IBackHandler, IRestoresFocus
{
    private const string Initials = "initials";
    private static readonly SolidColorBrush EmptyFill = PillChrome.Brush(LayoutColors.FillOnDark, LayoutColors.RestFillOpacity);

    private sealed record Slot(Button Button, ImageBrush Image, Border Check);

    private readonly List<(Button Button, LayoutV2Pill Pill, string Style)> _pills = [];
    private readonly List<Slot> _slots = [];
    private readonly ProfilePicture _preview = new(ProfilesLayout.Xbox.PreviewSize);
    private IReadOnlyList<ProfileAvatarPresets.Preset> _presets = [];
    private ProfileNavigation? _household;
    private ProfileForm _form = new();
    private string _style = ProfileAvatarPresets.DefaultStyleId;
    private int _batch;
    private int _lastSlot;
    private Control? _lastFocus;
    private bool _active;
    internal bool IsProfilePreview => _household?.IsPreview == true;

    public ProfilePicturePage()
    {
        InitializeComponent();
        BuildLayout();
        AccentGradient.Attach(Root);
    }

    protected override void OnNavigatedTo(NavigationEventArgs args)
    {
        base.OnNavigatedTo(args);
        if (args.Parameter is not ProfilePictureNavigation request) return;
        _active = true;
        _household = request.Household;
        _form = request.Form;
        _style = _form.AvatarStyleId;
        _batch = _form.AvatarBatch;
        var named = !string.IsNullOrWhiteSpace(_form.Name);
        PreviewName.Text = named ? _form.Name : "Name";
        PreviewName.Foreground = named ? LayoutV2.White : LayoutV2.CaptionColor;
        ShowPresets();
        _lastSlot = Math.Max(0, CurrentSlot());
        // Until a picture has focus, the big one is the current picture.
        if (_household.PictureUrl(_form) is { } url)
            _preview.Show(EmptyFill, string.Empty, ProfileView.AvatarImage(url, (int)ProfilesLayout.Xbox.PreviewSize));
        _lastFocus = _style == Initials ? ActivePill() : _slots[_lastSlot].Button;
        RestoreFocus();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _active = false;
#if DEBUG_SERVER
        CloseRust();
#endif
        // Only the editor carries the household on.
        if (args.SourcePageType != typeof(ProfileEditorPage)) _household?.Repository.Management.End();
        base.OnNavigatedFrom(args);
    }

    private void BuildLayout()
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        TopBar.Attach(this, tagline: "a client for Silo");

        Title.FontFamily = PreviewName.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(Title, tokens.PageTitle);
        Title.FontWeight = FontWeights.Bold;
        Title.Foreground = LayoutV2.White;
        Title.Margin = new Thickness(tokens.ContentLeft, tokens.SearchHeaderTop, 0, 0);

        PillRow.Margin = new Thickness(tokens.ContentLeft, layout.PicturePillsTop, 0, 0);
        PillRow.Width = layout.PictureGridRight - tokens.ContentLeft;
        PillRow.ColumnSpacing = tokens.GapSmall;
        Pills.Spacing = tokens.GapSmall;
        var template = PillTemplateSource.Template;
        foreach (var style in ProfileAvatarPresets.Styles)
        {
            var label = new TextBlock { Text = style.Label };
            var button = new Button { Content = label };
            AutomationProperties.SetName(button, style.Label);
            var pill = LayoutV2Pill.Attach(button, template, label);
            button.GotFocus += (_, _) =>
            {
                _lastFocus = button;
                button.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = false });
            };
            button.Click += (_, _) => OnStyleChosen(style.Id);
            _pills.Add((button, pill, style.Id));
            Pills.Children.Add(button);
        }

        var shuffleLabel = new TextBlock { Text = "Shuffle" };
        var shuffleIcon = LucideIcon.Create(LucidePaths.RefreshCw, layout.ShuffleIconSize);
        shuffleIcon.Opacity = LayoutColors.PillLabelOpacity;
        var shuffle = new StackPanel { Orientation = Orientation.Horizontal, Spacing = layout.ShuffleGap };
        shuffle.Children.Add(shuffleIcon);
        shuffle.Children.Add(shuffleLabel);
        ShuffleButton.Content = shuffle;
        LayoutV2Pill.Attach(ShuffleButton, template, shuffleLabel);
        ShuffleButton.GotFocus += (_, _) =>
        {
            _lastFocus = ShuffleButton;
            shuffleIcon.Opacity = 1;
        };
        ShuffleButton.LostFocus += (_, _) => shuffleIcon.Opacity = LayoutColors.PillLabelOpacity;

        for (var index = 0; index < ProfilesLayout.PictureColumns * ProfilesLayout.PictureRows; index++)
        {
            var slot = BuildSlot(index);
            _slots.Add(slot);
            Pictures.Children.Add(slot.Button);
        }

        Preview.Margin = new Thickness(layout.PreviewLeft, layout.PictureGridTop, 0, tokens.Platform.Height - tokens.SafeBottom);
        Preview.Width = layout.PreviewWidth;
        _preview.Root.HorizontalAlignment = HorizontalAlignment.Center;
        Preview.Children.Insert(0, _preview.Root);
        LayoutV2.TextLine(PreviewName, tokens.Heading);
        PreviewName.FontWeight = FontWeights.SemiBold;
        PreviewName.Margin = LayoutV2.TopGap(tokens.GapMedium);
    }

    private Slot BuildSlot(int index)
    {
        var tokens = LayoutV2.Tokens;
        var layout = ProfilesLayout.Xbox;
        var size = layout.GridPictureSize;
        var image = new ImageBrush { Stretch = Stretch.UniformToFill };
        var mark = ProfileAccent.Mark;
        var check = new Border
        {
            Width = layout.PictureCheckSize,
            Height = layout.PictureCheckSize,
            CornerRadius = new CornerRadius(layout.PictureCheckSize / 2),
            Background = PillChrome.Brush(mark),
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Bottom,
            Visibility = Visibility.Collapsed,
            Child = Centred(LucideIcon.Create(LucidePaths.Check, SignInLayout.Xbox.IconSize, ProfilesLayout.CheckStroke, PillChrome.Ink(AccentMark.InkOn(mark)))),
        };
        var content = new Grid { Children = { new Ellipse { Fill = EmptyFill }, new Ellipse { Fill = image } } };
        var button = new Button { Width = size, Height = size };
        LayoutV2.Button(button, ButtonTemplateSource.Template, content, size / 2, null, new Thickness(0));
        // Over the button's chrome, whose round corners would clip it.
        if (button.Content is Grid layers) layers.Children.Add(check);
        Canvas.SetLeft(button, tokens.Poster.LeftPositions[index % ProfilesLayout.PictureColumns]);
        Canvas.SetTop(button, layout.PictureGridTop + index / ProfilesLayout.PictureColumns * layout.PictureGridPitch);
        button.GotFocus += (_, _) =>
        {
            _lastSlot = index;
            _lastFocus = button;
            _preview.Show(EmptyFill, string.Empty, image.ImageSource);
        };
        button.Click += (_, _) =>
        {
            if (!_active) return;
            _form.SelectAvatar(_presets[index], _batch);
            Frame.GoBack();
        };
        return new Slot(button, image, check);

        static Viewbox Centred(Viewbox icon)
        {
            icon.HorizontalAlignment = HorizontalAlignment.Center;
            icon.VerticalAlignment = VerticalAlignment.Center;
            return icon;
        }
    }

    private void ShowPresets()
    {
        foreach (var (_, pill, style) in _pills) pill.SetActive(style == _style);
        var shown = _style == Initials ? Visibility.Collapsed : Visibility.Visible;
        Pictures.Visibility = ShuffleButton.Visibility = shown;
        _presets = ProfileAvatarPresets.Batch(_style, _batch);
        if (_style == Initials) return;
        var current = CurrentSlot();
        for (var index = 0; index < _slots.Count; index++)
        {
            // Decoded for the big picture, which shows the same image.
            _slots[index].Image.ImageSource = ProfileView.AvatarImage(_presets[index].ImageUrl, (int)ProfilesLayout.Xbox.PreviewSize);
            _slots[index].Check.Visibility = index == current ? Visibility.Visible : Visibility.Collapsed;
            AutomationProperties.SetName(_slots[index].Button, index == current ? $"Picture {index + 1}, current" : $"Picture {index + 1}");
        }
    }

    /// <summary>The form's picture among those shown, or -1.</summary>
    private int CurrentSlot()
    {
        var reference = _form.EffectiveAvatar;
        for (var index = 0; index < _presets.Count; index++)
            if (_presets[index].Reference == reference) return index;
        return -1;
    }

    private void OnStyleChosen(string style)
    {
        if (!_active) return;
        if (style == Initials)
        {
            _form.SelectStyle(Initials);
            Frame.GoBack();
            return;
        }
        if (style == _style) return;
        _style = style;
        _batch = style == _form.AvatarStyleId ? _form.AvatarBatch : 0;
        ShowPresets();
        _lastSlot = Math.Max(0, CurrentSlot());
    }

    private void OnShuffleClick(object sender, RoutedEventArgs args)
    {
        if (!_active) return;
        _batch++;
        ShowPresets();
        _lastSlot = Math.Max(0, CurrentSlot());
    }

    private Button ActivePill() => _pills.First(pill => pill.Style == _style).Button;

    public bool OnBack()
    {
        if (Frame.CanGoBack) Frame.GoBack();
        return true;
    }

    public void RestoreFocus()
    {
#if DEBUG_SERVER
        if (FocusRust()) return;
#endif
        FocusRetry.Until(Body, () => !_active || (_lastFocus ?? ActivePill()).Focus(FocusState.Programmatic));
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs args)
    {
        int vertical = SettingsInput.VerticalStep(args.Key), horizontal = SettingsInput.HorizontalStep(args.Key);
        if (vertical == 0 && horizontal == 0) return;
        args.Handled = true;
        if (FocusManager.GetFocusedElement() is not Button focused) return;
        const int columns = ProfilesLayout.PictureColumns;
        var slot = _slots.FindIndex(candidate => ReferenceEquals(candidate.Button, focused));
        if (slot >= 0)
        {
            var target = slot + horizontal + vertical * columns;
            if (horizontal != 0)
            {
                if (target >= 0 && target / columns == slot / columns) Move(_slots.ElementAtOrDefault(target)?.Button);
            }
            else if (target < 0) Move(ActivePill());
            else Move(_slots.ElementAtOrDefault(target)?.Button);
            return;
        }
        Button[] pills = [.. _pills.Select(pill => pill.Button), ShuffleButton];
        var index = Array.IndexOf(pills, focused);
        if (index < 0) RestoreFocus();
        else if (horizontal != 0)
        {
            if (pills.ElementAtOrDefault(index + horizontal) is { Visibility: Visibility.Visible } pill) Move(pill);
        }
        else if (vertical < 0) BackBar.FocusFrom(focused);
        else if (Pictures.Visibility == Visibility.Visible) Move(_slots[_lastSlot].Button);

        static void Move(Control? target) => target?.Focus(FocusState.Keyboard);
    }
}
