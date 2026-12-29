# Partner Center text

Drafts to paste into Partner Center for the first Xbox submission. Field limits are from Microsoft's "Add and edit
Store listing info" page (checked 2026-11-30). Keep these in step with the app: claim only what the console has
verified (README status and `docs/parity-backlog.md`), and keep the outside services in step with
[PRIVACY.md](../PRIVACY.md).

Never write the demo server's address or its login in this file. They go into Partner Center only (see "Notes for
certification" below).

## Store listing

**Product name** (reserved in Partner Center): Bale. Never "Silo ..." (Silo's trademark policy).

**Short title** (50 characters at most; Xbox may show it instead of the full title): Bale

**Voice title** (255 at most): Bale

**Short description** (1,000 at most; Microsoft suggests under 270):

> A client for Silo, the self-hosted media server. You need a Silo server to use Bale. Browse your libraries and
> watch your movies and shows on Xbox, with your progress kept in step across your devices.

**Description** (10,000 at most, plain text). Policy 10.2.4 wants the dependency on another service stated up front,
so the first paragraph says it:

> Bale is a client for Silo, a self-hosted media server. You need your own Silo server, or an account on someone
> else's, to use Bale. Bale is an independent project and is not affiliated with or endorsed by the Silo project.
>
> Sign in with your username and password, or with a code from the Silo app on your phone. Bale finds Silo servers on
> your home network, and connects to servers anywhere else by address.
>
> Pick your profile, PIN included, and Bale opens on your server's Home: Continue Watching, new arrivals and the rows
> you choose. Browse your libraries and collections, search, look at cast pages and the release calendar, and request
> new titles when your server allows it.
>
> Bale plays your media directly whenever the console can, so your server does less work. It decodes HEVC, VP9 and
> AV1 on the console, plays up to 4K, and tone-maps HDR video for SDR TVs. When a file needs it, Bale asks your
> server to repackage or convert the stream.
>
> Subtitles keep their styling, including styled ASS subtitles and Blu-ray picture subtitles, and TV captions keep
> their colours. You can change the subtitle font, size, colour and background.
>
> Playback progress goes back to your server, so you can stop on Xbox and carry on from the same spot on another
> device.
>
> Bale has no ads, no analytics and no purchases. It is free software under the GNU AGPL, version 3 or later; the
> source code is at github.com/getbale/bale-for-silo.
>
> Silo is a trademark of Silo Media L.L.C.

**Product features** (up to 20, 200 characters each; Partner Center adds the bullets):

- Sign in with a username and password, or a code from your phone
- Finds Silo servers on your home network
- Profiles with PINs
- Continue Watching, and progress kept in step with your other devices
- Libraries, collections, search, cast pages and the release calendar
- Request new titles when your server allows it
- Direct play of HEVC, VP9 and AV1, up to 4K
- HDR tone-mapped for SDR TVs
- Styled subtitles and TV captions, with your own subtitle style
- No ads, no analytics, free and open source

**Search terms**: Silo, media server, home media, self-hosted, movies, TV shows. Microsoft's listing page no longer
states the limits; Partner Center shows them in the form.

**What's new in this version**: leave empty for the first submission (Microsoft's advice).

**Copyright and trademark info**: © 2026 Bale contributors. Silo is a trademark of Silo Media L.L.C.

**Additional license terms**: "Bale is free software under the GNU Affero General Public License, version 3 or later.
Source code, licences and notices: https://github.com/getbale/bale-for-silo". Whether to use this field instead of
the Store's standard application licence is the owner's call (`docs/store-readiness.md`, Licences).

**Developed by**: Bale contributors

**Privacy policy URL**: https://github.com/getbale/bale-for-silo/blob/main/PRIVACY.md

**Website and support contact**: https://github.com/getbale/bale-for-silo (support: its Issues page).

**Category**: Entertainment.

**Additional system requirements**: none. Recommended hardware, if a line is wanted: "A Silo server on your network
or on the internet."

**Screenshots and art**: art in `assets/store/` (`scripts/export-store-art.sh`). Xbox screenshots are 1920x1080 to
3840x2160 PNG (`scripts/xbox-screenshot.sh`); take them on the demo server, never the owner's own library.

## Pricing and properties

- Price: free. No in-app purchases, no subscriptions.
- Markets: all. The app has text only in English, so declare English as the only listing language.
- Device families: Xbox only (the package targets Windows.Xbox alone).
- Product declarations: the app does not depend on non-Microsoft drivers or NT services; it may be installed on
  other drives. Tick the accessibility declaration only after someone has tested Bale against Microsoft's
  accessibility guidelines; nobody has yet.
- Xbox: Bale is an app, not a game. It uses no Xbox network features (no Xbox sign-in, achievements or multiplayer).

## Capability justifications

Paste the three texts in `docs/store-readiness.md` ("Partner Center: capability justifications"). `hevcPlayback` is a
restricted capability, and Partner Center asks for its reason during submission.

## Age rating (IARC questionnaire)

Answer for what the app itself contains and does. Facts to answer from:

- Bale ships no films, shows or other content. Everything it shows comes from a Silo server the user signs in to with
  an account that existed already; the user's server owner decides what's on it (policy 11.11.3's opt-in case).
- Bale has no chat, messaging or social features, and users can't share anything with other users through it.
- It doesn't collect or share personal information with the publisher or with other users. It sends what PRIVACY.md
  lists to the user's own server, and loads images from DiceBear, TMDB and YouTube.
- It has no purchases, ads, gambling or location sharing.
- It isn't a web browser and can't open arbitrary web addresses. A trailer, the privacy policy and the licences show a QR
  code for the viewer's phone, with a button that opens that one address in Microsoft Edge.
- Profiles and PINs are the Silo server's own controls; Bale applies them.

If the questionnaire asks whether users can reach unrestricted content, answer from the first point: the content
belongs to the user's own server, not to the app. Pick the app category the questionnaire offers for media players.

## Notes for certification

Paste this, with the demo server's address and login filled in from the owner's own notes (the public Silo demo
server, run by the Silo project, not by Bale):

> Bale is a client for Silo, a self-hosted media server, and needs a Silo server to work. Please use the public Silo
> demo server:
>
> Server address: <demo server address>
> Username: <demo username>
> Password: <demo password>
>
> To test:
> 1. Launch Bale. On "Connect to your server", type the server address and choose Connect.
> 2. Choose "Sign in with a password" and enter the username and password, then choose Sign in.
> 3. Pick any profile. Bale asks once whether to open it by itself from now on; either answer is fine.
> 4. Home shows the server's rows. Choose a movie or an episode and press Play. In the player, A or the D-pad shows the
>    controls with Pause selected, so a second A pauses. The triggers skip back and forward, and the bumpers move between
>    chapters. B leaves the player.
> 5. Settings is in the profile menu (the picture or letter at the top right). Settings › About has the version, the
>    privacy policy and the licences.
>
> The demo server belongs to the Silo project and its content can change. If it's down, any Silo server works.
>
> hevcPlayback is used for HEVC, 4K and HDR video through the console's decoders, as Microsoft's Xbox HEVC guidance
> requires. Bale has no in-app purchases, ads or account creation; it never asks for a Microsoft account.

Checked on the console on 2026-12-29 with the release build and the demo server: the names above are what the screens
show. Check again before pasting (`docs/store-readiness.md`, owner checklist step 4).
