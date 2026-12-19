<!-- Moved verbatim from AGENTS.md on 2026-12-19. -->

# UWP: pitfalls and platform docs

The pages are drawn by `native/bale-ui` now, so the XAML list and template entries matter only for the XAML that is left
(page hosts, `Themes/Skyline.xaml`).

## Native AOT + UWP pitfalls (all hit for real)

Each of these crashed or silently broke the app on the console while compiling fine:

- **Don't read XAML resources from code** (`Application.Current.Resources["..."]`): `InvalidCastException`.
  Style in XAML; switch looks with visual states (`VisualStateManager.GoToState`), `ToggleButton`
  `Checked`, or templates. Colors needed in code are literals.
- **Focus events report list containers as `ContentControl`**, never `ListViewItem`/`GridViewItem`.
  Match `e.OriginalSource is ContentControl { Content: CardView v }`. Same caution for `sender`:
  match on `Control`/`FrameworkElement`.
- **`ContentPresenter` doesn't project**: from `GetTemplateChild`, the visual tree or focus events it
  comes back as a plain `FrameworkElement`, so `(ContentPresenter)x` throws and `is ContentPresenter`
  is false. Use a `Border` (set `Child`) for slots you fill from code (`PageFrame`).
- **`ListView.ContainerFromIndex` returns null** for the rails. Find containers in
  `ItemsPanelRoot.Children` by `Content`.
- **Classes handed to XAML lists must be `partial`**, and the project needs `AllowUnsafeBlocks`
  plus `CsWinRTAotOptimizerEnabled=Auto` (already set), or `ItemsSource` throws `E_INVALIDARG`.
- **No implicit transitions (`BrushTransition`, `ScalarTransition`) inside `ControlTemplate`s**: the
  first layout crashed natively. They're fine on plain elements.
- **Never put `ScaleTransition`/`Scale` on a list item's template root.** Gamepad A's press tilt
  sets a `Projection` on that root, and UWP throws `UnauthorizedAccessException` ("Calling
  Projection API is not allowed ... ScaleTransition") and the app ends. Keyboard Enter doesn't
  tilt, so test focus lifts with `press a` too. Scale an inner element (`Art`, `TrailerLift`).
- **A template that presents `Content` twice must get a string**, never an element (one element
  can't have two parents). `SkylineTabStyle` does this.
- **No XAML `OpacityTransition` on an element you also use with `ElementCompositionPreview`**;
  animate in Composition instead. **Composition mask brushes can't be nested**; combine masks into
  one image (`Assets/ArtMask.png`).
- **`StackPanel.Spacing` still counts collapsed children**: a gap is added after every child, hidden
  or not, so an icon whose label shows only on focus sat 8 px (one hidden label) to 16 px (label and
  value) left of its round button's centre (Detail actions, player buttons, fixed 2026-11-16). For
  content with children you collapse, zero the spacing while they are hidden
  (`ActionButton.SetLabelSpacing`) or use a margin on the child instead of `Spacing`, since a
  collapsed child's margin takes no room.
- **UWP doesn't clamp `CornerRadius`**: a radius bigger than half the height draws an oval. Pills
  get a fixed height and radius = height / 2 (`SkylineTabHeight`/`SkylineTabPill` etc.).
- **An exception thrown from a handler attached with `AddHandler(..., handledEventsToo: true)`
  ends the app without reaching `UnhandledException`** and without a log line. Wrap those
  handlers in try/catch and log.
- **Icons are inline `Path Data="M…"` strings** inside a `Viewbox` (Path 24×24 for Material data).
  UWP can't build a `PathGeometry` resource from a `Figures="M…"` string (WMC0055), and a
  `PathIcon` doesn't scale its geometry, so 24-unit data in a smaller box draws as a clipped blob.
  To switch icons by state, stack one `Path` per icon and toggle `Visibility`.
- `DebugSettings.XamlResourceReferenceFailed` is WinUI 3 only. `GettingFocus` args are
  `GettingFocusEventArgs`. Injected gamepad buttons are `Windows.Gaming.Input.GamepadButtons`.
- Windows can only partly draw SVG; Silo's DiceBear preset avatars load as PNG
  (`ProfileAvatars.ImageUrl`).

When the app dies with nothing logged, it's native: add `Log.Info` breadcrumbs, redeploy, and read
`xbox-logs.sh` to see the last step reached.

## Platform docs (check before guessing)

Look up UWP media and Xbox app behavior in Microsoft's docs before guessing:

- [UWP audio, video and camera](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/)
  (most useful): MediaPlayer, MediaSource/AdaptiveMediaSource, codecs, HDR, audio, timed text,
  custom media sources.
- [Xbox HEVC/4K guidance](https://learn.microsoft.com/en-us/windows/uwp/audio-video-camera/hevc-xbox):
  `hevcPlayback`, ProtectionCapabilities checks, extended memory, display modes (60 Hz with
  3:2 pulldown; no 120 Hz media modes), `MF_MT_DECODER_USE_MAX_RESOLUTION` and DPB count.
- [UWP on Xbox](https://learn.microsoft.com/en-us/windows/uwp/xbox-apps/) and the general
  [UWP docs](https://learn.microsoft.com/en-us/windows/uwp/): app model, suspend/resume,
  capabilities, system resources (Series apps get D3D11/D3D12 at FL 11.0; see docs/player-plan.md
  for what was measured).
