using Bale.Core.Api.Models;
using Bale.Core.Auth;
using Bale.Core.Layout;
using Bale.Core.Profiles;
using Bale.Core.Settings;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>New profile and Edit profile.</summary>
public sealed partial class ProfileEditorPage : Page, IBackHandler, IRestoresFocus
{
    private const string AnyRating = "any";
    private const string AllLibraries = "";
    private readonly ProfileManagementPrompt _reverify;
    private readonly FieldKeyboard _keyboard;
    private readonly OptionPanel _options;
    // The picture can depend on the name (Initials): load it once typing pauses, not for each letter.
    private readonly DispatcherTimer _pictureDelay = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private ProfileEditorNavigation? _request;
    private ProfileNavigation? _household;
    private ProfileForm _form = new();
    private IReadOnlyList<Profile> _profiles = [];
    private IReadOnlyList<UserLibrary> _libraries = [];
    private IReadOnlySet<string>? _assignable;
    private CancellationTokenSource? _lifetime;
    private Control? _lastFocus;
    private Uri? _pictureUrl;
    private ImageSource? _pictureImage;
    private string? _error;
    private bool _active;
    private bool _filling;
    private bool _saving;
    private bool _deleting;
    private bool _choosingPin;
    private bool _loadingLibraries;
    private bool _librariesLoaded;
    private string? _librariesError;
    internal bool IsProfilePreview => _household?.IsPreview == true;
    private bool IsCurrent => _active && _household is { } household
        && (household.IsPreview || ReferenceEquals(Session.Client?.Profiles, household.Repository));
    private bool IsBusy => _saving || _deleting;

    public ProfileEditorPage()
    {
        InitializeComponent();
        BuildLayout();
#if DEBUG_SERVER
        WatchRust();
#endif
        AccentGradient.Attach(Root);
        _keyboard = new(ColumnLayout);
        _options = new(Root, ButtonTemplateSource.Template, FocusTarget);
        _reverify = new(PinPrompt, profile => new ProfileView(profile, ProfileAvatars.ImageUrl(profile.AvatarUrl, _household!.ResolveAvatar)));
        PinPrompt.PinEntered += OnPinChosen;
        PinPrompt.Dismissed += () => { if (_choosingPin) ClosePinPad(); };
        DeletePrompt.Confirmed += OnDeleteConfirmed;
        DeletePrompt.Dismissed += RestoreFocus;
        _pictureDelay.Tick += (_, _) =>
        {
            _pictureDelay.Stop();
            if (_active) ShowPicture();
        };
    }

    protected override async void OnNavigatedTo(NavigationEventArgs args)
    {
        base.OnNavigatedTo(args);
        if (args.Parameter is not ProfileEditorNavigation request) return;
        _active = true;
        _request = request;
        _household = request.Household;
        var lifetime = _lifetime = new();
        _keyboard.Attach();
        _reverify.Activate(_household.Repository.Management);
        // Back from the picture page keeps the half-filled form.
        var draft = args.NavigationMode == NavigationMode.Back ? request.Draft : null;
        request.Draft = null;
        _form = draft ?? new(request.Profile);
        SetupForm();
        _ = LoadLibrariesAsync();
        var loading = request.Profile is not null && draft is null;
        _lastFocus = draft is null ? NameBox : ChangePictureButton;
        if (loading) ShowLoadingFields(true);
        else RestoreFocus();
        try
        {
            _profiles = await _household.Repository.ListAsync(lifetime.Token);
            if (!IsCurrent) return;
            if (loading && request.Profile is { } selected)
            {
                if (_profiles.FirstOrDefault(profile => profile.Id == selected.Id) is { } loaded)
                {
                    _form = new(loaded);
                    SetupForm();
                }
                else SetError("Profile not found");
            }
        }
        catch (OperationCanceledException) when (!IsCurrent || lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Profile editor load", ex);
            // Create's duplicate pre-check is best effort; the server still enforces uniqueness.
            if (IsCurrent && loading) SetError(ProfileRepository.ErrorMessage(ex, "Failed to load profile"));
        }
        finally
        {
            if (IsCurrent && loading)
            {
                ShowLoadingFields(false);
                RestoreFocus();
            }
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs args)
    {
        _active = false;
#if DEBUG_SERVER
        CloseRust();
#endif
        _lifetime?.Cancel();
        _pictureDelay.Stop();
        _keyboard.Detach();
        _options.Close(restore: false);
        _reverify.Deactivate();
        // The picture page comes back here, so it keeps the household unlocked.
        if (args.SourcePageType != typeof(ProfilesPage) && args.SourcePageType != typeof(ProfilePicturePage))
            _household?.Repository.Management.End();
        _choosingPin = false;
        PinPrompt.Hide(restoreFocus: false);
        DeletePrompt.Hide();
        ShowLoadingFields(false);
        base.OnNavigatedFrom(args);
    }

    private void SetupForm()
    {
        Title.Text = _form.IsEditing ? "Edit profile" : "New profile";
        _save.Text = SaveLabel;
        DeleteButton.Visibility = _form.IsEditing && _request?.Profile is { } profile && ProfileManagementGate.CanDelete(profile)
            ? Visibility.Visible : Visibility.Collapsed;
        _filling = true;
        NameBox.Text = _form.Name;
        _filling = false;
        ShowName();
        ShowPicture();
        ShowAccess();
    }

    private string SaveLabel => _form.IsEditing ? "Save" : "Create profile";

    private void ShowName()
    {
        var named = !string.IsNullOrWhiteSpace(_form.Name);
        CardName.Text = named ? _form.Name : "Name";
        CardName.Foreground = named ? LayoutV2.White : LayoutV2.CaptionColor;
        _save.Ready = named;
    }

    private void ShowPicture()
    {
        var tint = ProfileAvatarPresets.PreviewTint(_form.Name, _form.EffectiveAvatar);
        var url = _household!.PictureUrl(_form);
        var image = url is null ? null : url == _pictureUrl ? _pictureImage
            : ProfileView.AvatarImage(url, (int)ProfilesLayout.Xbox.EditorPictureSize);
        _pictureUrl = url;
        _pictureImage = image;
        _picture.Show(new SolidColorBrush(LayoutV2.FromArgb(tint)),
            string.IsNullOrWhiteSpace(_form.Name) ? string.Empty : _form.Name[..1].ToUpperInvariant(), image);
#if DEBUG_SERVER
        SendRust();
#endif
    }

    private void ShowAccess()
    {
        var access = _form.Access;
        SetValue(PinRow, _pinValue, OnOff(_form.PinEnabled));
        SetValue(KidsRow, _kidsValue, OnOff(access.IsChild));
        SetValue(RatingRow, _ratingValue, access.MaxContentRating ?? "Any");
        SetValue(LibrariesRow, _librariesValue, _librariesError is not null && !_loadingLibraries ? "Try again"
            : !_librariesLoaded ? "Loading…"
            : !access.LibraryRestrictionsEnabled ? "All"
            : $"{_libraries.Count(library => access.AllowedLibraryIds.Contains(library.Id!))} of {_libraries.Count}");
        ShowDescription();

        static string OnOff(bool on) => on ? "On" : "Off";
    }

    /// <summary>The focused row's description. An error takes its place until something changes.</summary>
    private void ShowDescription()
    {
        Description.Foreground = _error is null ? DescriptionInk : ErrorInk;
        Description.Text = _error
            ?? (ReferenceEquals(_lastFocus, PinRow) ? "Asks for a 4-digit PIN before this profile opens."
            : ReferenceEquals(_lastFocus, KidsRow) ? "Limits this profile to kid-friendly ratings and the libraries you choose."
            : ReferenceEquals(_lastFocus, RatingRow) ? ProfileAccessLimits.RatingCaption(_form.Access.MaxContentRating)
            : ReferenceEquals(_lastFocus, LibrariesRow) ? LibrariesDescription()
            : string.Empty);

        string LibrariesDescription() => _librariesError ?? (_librariesLoaded && _libraries.Count == 0
            ? "No libraries are available to assign." : "Choose which libraries this profile can watch.");
    }

    private void SetError(string? error)
    {
        _error = error;
        ShowDescription();
    }

    private void OnNameChanged(object sender, TextChangedEventArgs args)
    {
        if (_filling) return;
        _form.Name = NameBox.Text.Trim();
        SetError(null);
        ShowName();
        _pictureDelay.Stop();
        _pictureDelay.Start();
    }

    private void OnPinClick(object sender, RoutedEventArgs args)
    {
        if (IsBusy) return;
        if (!_form.PinEnabled)
        {
            OpenPinPad();
            return;
        }
        _options.ShowChoices(PinRow, new("PIN", (SettingsChoice[])[new("change", "Change PIN"), new("remove", "Remove PIN")], null),
            SettingsTextV2.ChoiceHint, choice =>
            {
                if (choice == "change")
                {
                    OpenPinPad();
                    return;
                }
                _form.TogglePin(false);
                SetError(null);
                ShowAccess();
            });
    }

    private void OpenPinPad()
    {
        _choosingPin = true;
        PinPrompt.Show(new ProfileView(new Profile { Id = _form.ProfileId, Name = _form.Name }, _household!.PictureUrl(_form)), "Choose a PIN");
    }

    private void OnPinChosen(string pin)
    {
        if (!_choosingPin) return;
        _form.ConfirmPin(pin);
        SetError(null);
        ShowAccess();
        ClosePinPad();
    }

    private void ClosePinPad()
    {
        _choosingPin = false;
        PinPrompt.Hide(restoreFocus: false);
        FocusTarget(PinRow);
    }

    private void OnKidsClick(object sender, RoutedEventArgs args)
    {
        if (IsBusy) return;
        _form.Access = _form.Access.WithChild(!_form.Access.IsChild);
        SetError(null);
        ShowAccess();
    }

    private void OnRatingClick(object sender, RoutedEventArgs args)
    {
        if (IsBusy) return;
        var current = _form.Access.MaxContentRating;
        var options = ProfileAccessLimits.RatingOptions(current).Select(rating => new SettingsChoice(rating ?? AnyRating, rating ?? "Any")).ToArray();
        var model = new SettingsPickerModel("Maximum rating", options, current ?? AnyRating);
#if DEBUG_SERVER
        if (OpenRustChoice(RatingRow, model, SettingsTextV2.ChoiceHint, ChooseRating, isChecked: null)) return;
#endif
        _options.ShowChoices(RatingRow, model, SettingsTextV2.ChoiceHint, ChooseRating);

        void ChooseRating(string choice)
        {
            _form.Access = _form.Access.WithRating(choice == AnyRating ? null : choice);
            SetError(null);
            ShowAccess();
        }
    }

    private async void OnLibrariesClick(object sender, RoutedEventArgs args)
    {
        if (IsBusy) return;
        if (!_librariesLoaded) // Loading, or failed: "Try again".
        {
            await LoadLibrariesAsync();
            return;
        }
        var options = _libraries.Select(library => new SettingsChoice(library.Id!, library.Name ?? string.Empty))
            .Prepend(new(AllLibraries, "All libraries")).ToArray();
        var first = options.FirstOrDefault(option => IsChecked(option.Id));
        var model = new SettingsPickerModel("Libraries", options, first?.Id);
        const string hint = "Press Back when you're done";
#if DEBUG_SERVER
        if (OpenRustChoice(LibrariesRow, model, hint, ToggleLibrary, IsChecked)) return;
#endif
        _options.ShowChecks(LibrariesRow, model, hint, IsChecked, ToggleLibrary);

        void ToggleLibrary(string id)
        {
            var access = _form.Access;
            _form.Access = id == AllLibraries ? access.WithRestrictions(false)
                : access.LibraryRestrictionsEnabled ? access.WithLibrary(id, !access.AllowedLibraryIds.Contains(id))
                : access.WithRestrictions(true).WithLibrary(id, true);
            SetError(null);
            ShowAccess();
        }

        bool IsChecked(string id) => id == AllLibraries ? !_form.Access.LibraryRestrictionsEnabled
            : _form.Access.LibraryRestrictionsEnabled && _form.Access.AllowedLibraryIds.Contains(id);
    }

    private async Task LoadLibrariesAsync()
    {
        if (_loadingLibraries || !IsCurrent || _lifetime is not { } lifetime) return;
        _loadingLibraries = true;
        ShowAccess();
        try
        {
            var libraries = await _household!.Repository.ListLibrariesAsync(lifetime.Token);
            if (!IsCurrent || lifetime.IsCancellationRequested) return;
            // All assignable IDs validate changed payloads, while TV only shows non-reading libraries.
            _assignable = libraries.Where(library => !string.IsNullOrEmpty(library.Id)).Select(library => library.Id!).ToHashSet();
            _libraries = ProfileLibraries.ShownOnTv(libraries).ToArray();
            _librariesLoaded = true;
            _librariesError = null;
        }
        catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Profile libraries", ex);
            if (IsCurrent) _librariesError = ProfileRepository.ErrorMessage(ex, "Failed to load libraries");
        }
        finally
        {
            _loadingLibraries = false;
            if (IsCurrent) ShowAccess();
        }
    }

    private void OnChangePictureClick(object sender, RoutedEventArgs args)
    {
        if (!IsBusy) ChangePicture();
    }

    internal void ChangePicture()
    {
        if (!IsCurrent || _request is not { } request || _household is not { } household) return;
        request.Draft = _form;
        Frame.Navigate(typeof(ProfilePicturePage), new ProfilePictureNavigation(household, _form));
    }

    private async void OnSaveClick(object sender, RoutedEventArgs args)
    {
        if (IsBusy || !IsCurrent || _lifetime is not { } lifetime) return;
        var error = string.IsNullOrWhiteSpace(_form.Name) ? "Enter a profile name" : _form.Validate(_profiles, _assignable);
        if (error is not null) { SetError(error); return; }
        _saving = true;
        SetError(null);
        _save.Text = "Saving…";
        try
        {
            var repository = _household!.Repository;
            var saved = _form.IsEditing
                ? await repository.UpdateAsync(_form.ProfileId!, _form.BuildUpdate(_assignable), lifetime.Token)
                : await repository.CreateAsync(_form.BuildCreate(), lifetime.Token);
            if (!IsCurrent || lifetime.IsCancellationRequested) return;
            if (!IsProfilePreview && Session.Client?.ProfileId == saved.Id)
            {
                Session.ProfileName = saved.Name;
                Session.ProfileAvatar = ProfileAvatars.ImageUrl(saved.AvatarUrl, _household.ResolveAvatar);
                Session.Persist();
            }
            ReturnToPicker();
        }
        catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Profile save", ex);
            if (IsCurrent) SetError(ProfileRepository.ErrorMessage(ex, _form.IsEditing ? "Failed to update profile" : "Failed to create profile"));
        }
        finally
        {
            _saving = false;
            _save.Text = SaveLabel;
        }
    }

    private void OnDeleteClick(object sender, RoutedEventArgs args)
    {
        if (!IsBusy && IsCurrent && _request?.Profile is { } profile) DeletePrompt.ShowDeleteProfile(profile.Name ?? string.Empty);
    }

    private async void OnDeleteConfirmed()
    {
        if (IsBusy || !IsCurrent || _lifetime is not { } lifetime || _household is not { } household
            || _request?.Profile is not { Id: { } id } profile || !ProfileManagementGate.CanDelete(profile)) return;
        _deleting = true;
        SetError(null);
        RestoreFocus();
        var selected = !household.IsPreview && Session.Client?.ProfileId == id;
        try
        {
            await household.Repository.DeleteAsync(id, lifetime.Token);
            if (!IsCurrent || lifetime.IsCancellationRequested) return;
            if (!household.IsPreview)
            {
                // Core cleared the live deleted selection before the picker reloads. Clear any remembered pick too.
                if (AppSettings.ProfileId == id)
                {
                    AppSettings.ProfileId = null;
                    AppSettings.ProfileName = null;
                    AppSettings.ProfileAvatar = null;
                }
                if (selected) { Session.ProfileName = null; Session.ProfileAvatar = null; }
                Session.Persist();
            }
            ReturnToPicker();
        }
        catch (OperationCanceledException) when (lifetime.IsCancellationRequested) { }
        catch (Exception ex)
        {
            Log.Error("Profile delete", ex);
            if (IsCurrent) SetError(ProfileRepository.ErrorMessage(ex, $"Failed to delete {profile.Name}"));
        }
        finally
        {
            _deleting = false;
            RestoreFocus();
        }
    }

    private void ReturnToPicker()
    {
        if (Frame.CanGoBack) Frame.GoBack();
        else if (Frame.Navigate(typeof(ProfilesPage), _household) && _household?.IsPreview != true) Frame.BackStack.Clear();
    }

    public bool OnBack()
    {
        if (_keyboard.IsVisible) { _keyboard.Hide(); return true; }
#if DEBUG_SERVER
        if (CloseRustChoice()) return true;
#endif
        if (_options.Close() || DeletePrompt.Dismiss()) return true;
        if (_choosingPin) return PinPrompt.Dismiss();
        if (_reverify.Dismiss() || _deleting) return true;
        ReturnToPicker();
        return true;
    }

    public void RestoreFocus()
    {
#if DEBUG_SERVER
        SyncRust();
        if (FocusRust()) return;
#endif
        if (_lastFocus is { Visibility: Visibility.Visible } last) FocusTarget(last);
        else FocusTarget(NameBox);
    }

    private void FocusTarget(Control control) => FocusRetry.Until(EditorLayout, () => !IsCurrent || PinPrompt.IsOpen || DeletePrompt.IsOpen
        || _options.IsOpen || control.Focus(FocusState.Programmatic));
}
