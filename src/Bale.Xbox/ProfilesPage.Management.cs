using Bale.Core.Api.Models;
using Bale.Core.Auth;
using Bale.Core.Profiles;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

public sealed partial class ProfilesPage
{
    private readonly ProfileManagementPrompt _reverify;
    private ProfileNavigation? _household;
    private ProfileManagementGate? _gate;
    private IReadOnlyList<Profile> _profiles = [];
    private Control? _lastAction;
    private bool _focusInUtilities;
    private bool _pinForManagement;
    internal bool IsProfilePreview => _household?.IsPreview == true;
    private bool IsCurrent => _active && _household is { } household
        && (household.IsPreview || ReferenceEquals(Session.Client?.Profiles, household.Repository));

    private bool CanUsePicker => IsCurrent && !_leaving && !Session.IsReopeningProfile;

    private ProfileView ViewFor(Profile profile) => new(profile, ProfileAvatars.ImageUrl(profile.AvatarUrl, _household!.ResolveAvatar));

    /// <summary>Hidden once the household reaches its limit (ProfileMenu.CanAdd).</summary>
    private bool CanAddProfile => ProfileMenu.CanAdd(_profiles.Count, (_household?.Repository as ProfileRepository)?.MaxProfiles);

    private void RebuildProfiles(bool restoreFocus)
    {
        var previous = _tiles.ElementAtOrDefault(_lastProfileIndex)?.View;
        if (!ProfileManagementGate.CanManage(_profiles)) _gate?.Done();
        var managing = _gate?.IsManaging == true;
        var views = _profiles.Select(profile => new ProfileView(profile,
            ProfileAvatars.ImageUrl(profile.AvatarUrl, _household!.ResolveAvatar), managing)).ToList();
        var canManage = ProfileManagementGate.CanManage(_profiles);
        if (canManage && !managing && CanAddProfile) views.Add(new(new Profile(), null, isAdd: true));
        BuildTiles(views);
        ManageButton.Visibility = canManage && !managing ? Visibility.Visible : Visibility.Collapsed;
        ChangeAccountButton.Visibility = SignOutButton.Visibility = managing ? Visibility.Collapsed : Visibility.Visible;
        DoneButton.Visibility = managing ? Visibility.Visible : Visibility.Collapsed;
        ShowHeading(managing);
        var selectedId = IsProfilePreview ? null : Session.Client?.ProfileId ?? AppSettings.ProfileId;
        var back = restoreFocus ? _returnTo : null;
        _returnTo = null;
        var index = back is not null
            ? views.FindIndex(view => back.Length == 0 ? view.IsAdd : !view.IsAdd && view.Profile.Id == back)
            : restoreFocus && previous is not null
            ? views.FindIndex(view => previous.IsAdd ? view.IsAdd : !view.IsAdd && view.Profile.Id == previous.Profile.Id)
            : views.FindIndex(view => !view.IsAdd && view.Profile.Id == selectedId);
        if (back is not null && index >= 0) _focusInUtilities = false;
        _lastProfileIndex = index >= 0 ? index : Math.Clamp(_lastProfileIndex, 0, Math.Max(0, views.Count - 1));
#if DEBUG_SERVER
        SyncRust();
#endif
    }

    // TvProfileSelectionScreen (pinOpenedBy): closing a PIN prompt, whether it was
    // accepted or cancelled, puts focus back on the profile it asked about. The
    // manage gate asks for the primary profile's PIN, so that tile, not Manage.
    private void ReturnFocusToProfile(string? id)
    {
        var index = _tiles.FindIndex(tile => !tile.View.IsAdd && tile.View.Profile.Id == id);
        if (index < 0) return;
        _lastProfileIndex = index;
        _focusInUtilities = false;
    }

    public void RestoreFocus()
    {
        if (!_active || PinPrompt.IsOpen || SignOutPrompt.IsOpen || RememberPrompt.IsOpen) return;
#if DEBUG_SERVER
        if (FocusRust()) return;
#endif
        if (_focusInUtilities || _tiles.Count == 0)
            FocusRetry.Until(PickerActions, () => !_active || PickerPanel.Visibility != Visibility.Visible || FocusAction(FocusState.Programmatic));
        else RestoreProfileFocus();
    }

    private void OnManageClick(object sender, RoutedEventArgs args)
    {
        if (CanUsePicker && _gate is not null) ApplyManagementAction(_gate.Request(_profiles));
    }

    private void OnDoneClick(object sender, RoutedEventArgs args)
    {
        if (CanUsePicker) FinishManaging();
    }

    private void FinishManaging()
    {
        _gate?.Done();
        RebuildProfiles(restoreFocus: true);
        RestoreFocus();
    }

    private void ApplyManagementAction(ProfileManagementAction action)
    {
        if (action == ProfileManagementAction.EnterPin && _gate?.PinProfile is { } primary)
        {
            OpenPin(ViewFor(primary), management: true);
            return;
        }
        if (action is not (ProfileManagementAction.Manage or ProfileManagementAction.Create)) return;
        RebuildProfiles(restoreFocus: true);
        _focusInUtilities = false; // Managing starts on the profiles.
        if (action == ProfileManagementAction.Create) OpenEditor();
        else RestoreFocus();
    }

    private void OpenEditor(Profile? profile = null)
    {
        if (_household is null || _gate?.IsManaging != true || !CanUsePicker) return;
        // Back here focuses the tile that opened the editor: the edited profile, or Add.
        _returnTo = profile?.Id ?? string.Empty;
        Frame.Navigate(typeof(ProfileEditorPage), new ProfileEditorNavigation(_household, profile));
    }

    /// <summary>Add from the picker's own mode: it asks for the manage gate, so coming back ends that again.</summary>
    private void RequestAdd()
    {
        if (_gate is not { } gate) return;
        _addEndsManaging = !gate.IsManaging;
        ApplyManagementAction(gate.Request(_profiles, add: true));
    }
}
