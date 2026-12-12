using Bale.Core.Layout;
using Bale.Core.Profiles;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class ShellPage
{
    // TvTopMenuBar.kt: the avatar always waits the first 120ms, even when switching from another panel.
    private readonly DispatcherTimer _avatarDwell = new() { Interval = TopMenuPreviewTiming.Delay(hasOpenPanel: false, isProfile: true) };
    private bool _profileMenuEntered;
    private bool _profileDwellSuppressed;
    private bool _restoringProfileFocus;
    private bool _signingOut;

    private void InitializeProfileMenu()
    {
        BuildProfileMenu();
#if DEBUG_SERVER
        InitializeRustMenu();
#endif
        AvatarButton.GotFocus += OnAvatarFocus;
        AvatarButton.LostFocus += OnAvatarBlur;
        ProfilePanel.PreviewKeyDown += OnProfilePanelPreviewKeyDown;
        ProfilePanel.PreviewKeyUp += OnProfilePanelPreviewKeyUp;
        SignOutPrompt.SignOutRequested += OnSignOutRequested;
        SignOutPrompt.Dismissed += OnSignOutDismissed;
        _avatarDwell.Tick += (_, _) =>
        {
            _avatarDwell.Stop();
            if (!_profileDwellSuppressed && AvatarButton.FocusState != FocusState.Unfocused) OpenProfilePanel(enter: false);
        };
    }

    /// <summary>ui-components.md B.4, Profile menu.</summary>
    private void BuildProfileMenu()
    {
        var tokens = LayoutV2.Tokens;
        ProfilePanel.Width = tokens.MenuPanelWidth;
        ProfilePanel.Margin = new Thickness(0, tokens.TopBarBottom + tokens.GapSmall, tokens.Platform.Width - tokens.ContentRight, 0);
        ProfileSurface.Background = ProfileBrush(LayoutColors.PanelSurface);
        ProfileSurface.CornerRadius = new CornerRadius(tokens.PanelRadius);
        ProfileShadowMask.RadiusX = ProfileShadowMask.RadiusY = tokens.PanelRadius;
        ProfileSurface.Padding = new Thickness(tokens.MenuPanelPadding);

        var avatar = tokens.TopBarHeight;
        ProfileHeader.Height = 24 * tokens.Unit;
        ProfileHeader.Margin = new Thickness(tokens.GapMedium, 0, tokens.GapMedium, tokens.GapSmall);
        ProfileHeader.ColumnSpacing = ProfileIconGap;
        PanelAvatar.Width = PanelAvatar.Height = avatar;
        PanelAvatar.CornerRadius = new CornerRadius(avatar / 2);
        PanelInitial.FontFamily = PanelProfileName.FontFamily = PanelServer.FontFamily = LayoutV2.Inter;
        PanelInitial.FontSize = tokens.Body.Size;
        LayoutV2.TextLine(PanelProfileName, tokens.Body);
        LayoutV2.TextLine(PanelServer, tokens.Caption);
        PanelServer.Foreground = LayoutV2.CaptionColor;

        ProfileRow(HistoryRow, LucidePaths.History);
        ProfileRow(RequestsRow, LucidePaths.Inbox);
        ProfileRow(SettingsRow, LucidePaths.Settings);
        ProfileRow(SwitchProfileRow, LucidePaths.Users);
        ProfileRow(AddProfileRow, LucidePaths.UserPlus);
        ProfileRow(ChangeAccountRow, LucidePaths.ArrowLeftRight);
        ProfileRow(SignOutRow, LucidePaths.LogOut, destructive: true);
    }

    private static double ProfileIconGap => 6 * LayoutV2.Tokens.Unit;
    private static SolidColorBrush ProfileBrush(uint argb) => new(LayoutV2.FromArgb(argb));

    /// <summary>A one-line menu row: its icon and label, a white pill when focused.</summary>
    private void ProfileRow(Button row, string icon, bool destructive = false)
    {
        var tokens = LayoutV2.Tokens;
        var restColor = destructive ? LayoutColors.DestructiveOnDark : LayoutColors.TextPrimary;
        var focusedColor = destructive ? LayoutColors.DestructiveOnLight : LayoutColors.FocusedText;
        var restInk = ProfileBrush(restColor);
        var focusedInk = ProfileBrush(focusedColor);
        // A Path takes its ink when it is made, so each state has its own icon.
        var restIcon = Icon(restColor);
        var focusedIcon = Icon(focusedColor);
        var label = new TextBlock { Text = row.Content as string ?? string.Empty };
        LayoutV2.CenterButtonLabel(label);
        label.TextTrimming = TextTrimming.CharacterEllipsis;
        Grid.SetColumn(label, 1);
        var content = new Grid { ColumnSpacing = ProfileIconGap, Children = { restIcon, focusedIcon, label } };
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.ColumnDefinitions.Add(new ColumnDefinition());
        var surface = new Border
        {
            CornerRadius = new CornerRadius(tokens.MenuRowRadius(tokens.MenuRowHeight)),
            Padding = new Thickness(tokens.GapMedium, 0, tokens.GapMedium, 0),
            Child = content,
        };
        row.Template = ProfileRowTemplateSource.Template;
        row.Height = tokens.MenuRowHeight;
        row.MinWidth = row.MinHeight = 0;
        row.Padding = new Thickness(0);
        row.HorizontalAlignment = HorizontalAlignment.Stretch;
        row.HorizontalContentAlignment = HorizontalAlignment.Stretch;
        row.VerticalContentAlignment = VerticalAlignment.Stretch;
        row.UseSystemFocusVisuals = false;
        row.Content = surface;
        AutomationProperties.SetName(row, label.Text);
#if DEBUG_SERVER
        _profilePaint[row] = Paint;
#endif
        row.GotFocus += (_, _) => Paint(true);
        row.LostFocus += (_, _) => Paint(false);
        Paint(false);

        Viewbox Icon(uint argb) => LucideIcon.Create(icon, 7 * tokens.Unit, ink: $"#{argb:X8}");

        void Paint(bool focused)
        {
            surface.Background = focused ? LayoutV2.White : ProfileRowRest;
            label.Foreground = focused ? focusedInk : restInk;
            label.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Normal;
            restIcon.Opacity = focused ? 0 : 1;
            focusedIcon.Opacity = focused ? 1 : 0;
        }
    }

    // Transparent, not empty: the whole row takes the pointer.
    private static readonly SolidColorBrush ProfileRowRest = new(Colors.Transparent);

    private void OnAvatarFocus(object sender, RoutedEventArgs e)
    {
        // TvTopMenuBar.kt leaves the old cascade visible until the 120ms profile dwell finishes;
        // TvShellFocusState.kt previewProfileMenu closes it only when that preview actually opens.
        _dwell.Stop();
        _dwellTab = null;
        _avatarDwell.Stop();
        if (!_profileDwellSuppressed) _avatarDwell.Start();
    }

    private void OnAvatarBlur(object sender, RoutedEventArgs e)
    {
        _avatarDwell.Stop();
        _profileDwellSuppressed = false;
        // TvShellFocusState.closeProfilePreview: blur dismisses a preview, never a menu being entered.
        if (!_profileMenuEntered)
        {
            ProfilePanel.Visibility = Visibility.Collapsed;
            UpdateTopBarFocus();
            AvatarButton.XYFocusDown = null;
        }
    }

    private void OnAvatarClick(object sender, RoutedEventArgs e) => OpenProfilePanel();

    private void OpenProfilePanel(bool enter = true)
    {
        Log.Info($"Profile menu open enter={enter}");
        ClosePanels();
        _profileMenuEntered = enter;
        ProfilePanel.Visibility = Visibility.Visible;
        SurfaceShadow.Attach(ProfileShadow, ProfileShadowMask, LayoutV2.FloatingSurfaceShadow);
        UpdateTopBarFocus();
        _ = RefreshRequestsCapabilityAsync();
        // TvProfileDropdown focuses its first row, History.
        AvatarButton.XYFocusDown = HistoryRow;
        if (enter)
        {
            FocusRetry.Until(ProfilePanel, () => ProfilePanel.Visibility != Visibility.Visible || HistoryRow.Focus(FocusState.Programmatic));
        }
    }

    private void DismissProfileMenu()
    {
#if DEBUG_SERVER
        if (RustShellKeys)
        {
            ClosePanels();
            EnterShell(-1, quiet: true, "profile dismiss");
            return;
        }
#endif
        ClosePanels();
        // TvTopMenuBar.profileFocusRequest suppresses dwell until the viewer leaves the avatar.
        _profileDwellSuppressed = true;
        FocusRetry.Until(AvatarButton, () =>
        {
            _restoringProfileFocus = true;
            try { return AvatarButton.Focus(FocusState.Programmatic); }
            finally { _restoringProfileFocus = false; }
        });
    }

    private void OnProfilePanelPreviewKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key is not (VirtualKey.Escape or VirtualKey.Back)) return;
        e.Handled = true;
        DismissProfileMenu();
    }

    private void OnProfilePanelPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        try
        {
            // TvProfileDropdown dismisses on KeyUp. Consume KeyDown so the app-wide Back policy
            // cannot close this menu early or handle a held Escape again on the underlying page.
            if (e.Key is VirtualKey.Escape or VirtualKey.Back)
            {
                e.Handled = true;
                return;
            }
            var step = e.Key switch
            {
                VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => -1,
                VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => 1,
                _ => 0,
            };
            if (step != 0)
            {
                e.Handled = true;
                Control[] candidates = [HistoryRow, RequestsRow, SettingsRow, SwitchProfileRow, AddProfileRow, ChangeAccountRow, SignOutRow];
                var rows = candidates.Where(row => row.Visibility == Visibility.Visible && row.IsEnabled).ToArray();
                var focused = FocusManager.GetFocusedElement() as DependencyObject;
                var index = Array.FindIndex(rows, row => IsWithin(focused, row));
                rows[Math.Clamp(index + step, 0, rows.Length - 1)].Focus(FocusState.Keyboard);
            }
            else if (e.Key is VirtualKey.Left or VirtualKey.Right or VirtualKey.Tab
                or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadDPadRight
                or VirtualKey.GamepadLeftThumbstickLeft or VirtualKey.GamepadLeftThumbstickRight)
            {
                // TvProfileDropdown cancels every directional exit; Left/Up do NOT close it.
                e.Handled = true;
            }
        }
        catch (Exception ex)
        {
            e.Handled = true;
            Log.Error("Profile menu navigation", ex);
        }
    }

    /// <summary>ProfileMenuRow.kt: Switch Profile, Add Profile or no row, by the account's profile count and limit.</summary>
    private void ShowProfileRow(ProfileMenuRow row)
    {
        SwitchProfileRow.Visibility = row == ProfileMenuRow.SwitchProfile ? Visibility.Visible : Visibility.Collapsed;
        AddProfileRow.Visibility = row == ProfileMenuRow.AddProfile ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnAddProfileClick(object sender, RoutedEventArgs e)
    {
        if (_signingOut) return;
        // TvMainShell.kt closes the menu, then opens the picker's new-profile form (primary PIN first).
        ClosePanels();
        SwitchProfile(add: true);
    }

    private void OnPersonalListClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string kind }) OpenPersonalList(kind);
    }

    private void OnSignOutClick(object sender, RoutedEventArgs e)
    {
        if (_signingOut) return;
        // TvMainShell.kt hides the profile dropdown before opening the dialog.
        ClosePanels();
        SignOutPrompt.Show();
    }

    private async void OnSignOutRequested(bool removeServer) => await SignOutAsync(removeServer);

    private void OnSignOutDismissed()
    {
        // TvMainShell.kt's dismissProfileMenu restores the avatar, not the old Sign Out row.
        if (Current == this && !_signingOut) DismissProfileMenu();
    }

    private void OnChangeAccountClick(object sender, RoutedEventArgs e)
    {
        if (_signingOut) return;
        // TvAppNavigation.kt pushes Change Account over the shell without destroying the signed-in session.
        ClosePanels();
        _personalReturnToProfile = true;
        Frame.Navigate(typeof(ChangeAccountPage));
    }

    private void OnSettingsClick(object sender, RoutedEventArgs e) => OpenSettings();
}
