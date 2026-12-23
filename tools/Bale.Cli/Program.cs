// Developer tool: exercises Bale.Core against a real Silo server from Linux, no Xbox needed.
//
//   bale-cli capability <server>
//   bale-cli pair-test <server>    open a sign-in code, then cancel it
//   bale-cli login <server>        sign in with a code and keep the session (~/.config/bale-cli)
//   bale-cli profiles              list the signed-in account's profiles
//   bale-cli home [--json] [--for-you]         print the home rows Bale would show
//   bale-cli detail <content-id>   print a title's detail page as Bale shows it
//   bale-cli search <query>        print search results and their artwork
//   bale-cli calendar [YYYY-MM-DD] [days] [following|trending|all]   print those days' releases (default: a week from today, all) and the art each card gets
//   bale-cli play-plan <content-id> [Bale Test] [--file <fileId>] [--subtitle <index|-1>] [--av1-max-height <1080|2160>] [--hdr10] [--fallback-claims] [--delivery auto|hls|remux] [--url-file <path>] [--save-head <path> <MiB>] [--save-range <path> <offset> <bytes>] [--hold <seconds>]
//       Bale Test only; private original_http URL file, hold 0–3600 s then stop (also on Ctrl+C)
//       Plans as a Series X on a 1080p SDR display (decoder report + console tone map); --hdr10 = HDR10 display, --fallback-claims = failed decoder probe
//       Explicit file selection; AV1 defaults to 1080p, 2160p is an unmeasured debug claim
//       HLS seek probe: --delivery hls --start <seconds> --reanchor <seconds> (repeatable) --inspect-hls
//   bale-cli logout
//
// Run with: dotnet run --project tools/Bale.Cli -- <command> ...

using System.Text.Json;
using Bale.Core;
using Bale.Core.Auth;
using Bale.Core.Connection;
using Bale.Core.Detail;
using Bale.Core.Browse;

var identity = new ClientIdentity(
    DeviceId: "bale-cli-" + Environment.MachineName.ToLowerInvariant(),
    DeviceName: $"Bale CLI ({Environment.MachineName})",
    Platform: "linux",
    ClientName: "Bale CLI",
    ClientVersion: "0.1.0",
    ClientChannel: "dev",
    ClientFamily: "desktop");

using var cts = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) => { e.Cancel = true; cts.Cancel(); };

var command = args.FirstOrDefault() ?? "";
try
{
switch (command)
{
    case "capability" or "pair-test" or "login":
    {
        if (args.Length < 2 || !ServerAddress.TryParse(args[1], out var server))
        {
            return Usage();
        }

        using var client = new SiloClient(server, identity);
        var flow = client.DeviceLogin;

        if (command == "capability")
        {
            var capability = await flow.GetCapabilityAsync(cts.Token);
            Console.WriteLine($"device sign-in: {capability?.State}, cancel: {capability?.Cancel}, opened signal: {capability?.OpenedSignal}");
            return 0;
        }

        var ticket = await flow.StartAsync(identity.DeviceName, identity.Platform, cts.Token);
        if (command == "pair-test")
        {
            Console.WriteLine($"server issued code {ticket.DisplayCode} for {ticket.ActivateText}, expires {ticket.ExpiresAt:u}");
            await flow.CancelAsync(ticket);
            Console.WriteLine("canceled it again");
            return 0;
        }

        Console.WriteLine($"Go to {ticket.ActivateText} and enter {ticket.DisplayCode}");
        Console.WriteLine($"(or open {ticket.VerificationUriComplete})");
        try
        {
            var result = await flow.WaitForApprovalAsync(ticket, () => Console.WriteLine("Link opened, waiting for approval..."), cts.Token);
            if (result.Outcome != DeviceLoginOutcome.Approved)
            {
                Console.WriteLine($"Not signed in: {result.Outcome}");
                return 1;
            }

            client.SignIn(result.Tokens!, result.ProfileId, result.ProfileToken);
            CliSession.Save(new CliSession(ServerAddress.ToBaseUrl(server), client.RefreshToken!, client.ProfileId));
            Console.WriteLine($"Signed in as {client.Account?.Username}, profile {client.ProfileId ?? "(server default)"}. Session saved to {CliSession.Path}.");
            return 0;
        }
        catch (OperationCanceledException)
        {
            await flow.CancelAsync(ticket);
            Console.WriteLine("Canceled.");
            return 1;
        }
    }

    case "progress":
    {
        // Read-only: what a profile's Detail sees as progress (defaults to Bale Test, like play-plan).
        if (args.Length < 2) return Usage();
        using var client = await CliSession.ResumeAsync(identity, cts.Token);
        if (client is null) { Console.Error.WriteLine("Not signed in."); return 1; }
        var profileName = args.Length > 2 ? string.Join(' ', args.Skip(2)) : "Bale Test";
        var profile = (await client.GetProfilesAsync(cts.Token)).FirstOrDefault(p => p.Name == profileName);
        if (profile?.Id is null) { Console.Error.WriteLine($"No profile named {profileName}."); return 1; }
        client.UseProfile(profile.Id);
        var detail = await client.Detail.LoadAsync(args[1], cts.Token);
        Console.WriteLine($"{detail.Title} resume={detail.ResumeSeconds} position={detail.PlaybackPositionSeconds} flags={detail.Flags} play={detail.PlayTargetId}");
        return 0;
    }

    case "setting":
    {
        // Development only: set or clear one Silo setting at profile scope (Bale Test unless BALE_PROFILE names another).
        // bale-cli setting <key> <json-value|clear>, e.g. setting ui.title_art false
        if (args.Length != 3) return Usage();
        using var client = await CliSession.ResumeAsync(identity, cts.Token);
        if (client is null) { Console.Error.WriteLine("Not signed in."); return 1; }
        var profileName = Environment.GetEnvironmentVariable("BALE_PROFILE") is { Length: > 0 } named ? named : "Bale Test";
        var profile = (await client.GetProfilesAsync(cts.Token)).FirstOrDefault(p => p.Name == profileName);
        if (profile?.Id is null) { Console.Error.WriteLine($"No profile named {profileName}."); return 1; }
        client.UseProfile(profile.Id);
        var item = client.Api.Api.V2.Settings.Values[args[1]];
        if (args[2] == "clear")
        {
            await item.DeleteAsync(c => c.QueryParameters.Scope = Bale.Core.Api.Api.V2.Settings.Values.Item.DeleteScopeQueryParameterType.Profile, cts.Token);
            Console.WriteLine($"{args[1]} cleared for {profileName}");
            return 0;
        }
        using var parsed = JsonDocument.Parse(args[2]);
        Microsoft.Kiota.Abstractions.Serialization.UntypedNode value = parsed.RootElement.ValueKind switch
        {
            JsonValueKind.True => new Microsoft.Kiota.Abstractions.Serialization.UntypedBoolean(true),
            JsonValueKind.False => new Microsoft.Kiota.Abstractions.Serialization.UntypedBoolean(false),
            JsonValueKind.String => new Microsoft.Kiota.Abstractions.Serialization.UntypedString(parsed.RootElement.GetString()),
            JsonValueKind.Number => new Microsoft.Kiota.Abstractions.Serialization.UntypedDouble(parsed.RootElement.GetDouble()),
            _ => throw new ArgumentException("value must be true, false, a number or a JSON string"),
        };
        _ = await item.PutAsync(new Bale.Core.Api.Models.SettingValueWrite { Value = value },
            c => c.QueryParameters.Scope = Bale.Core.Api.Api.V2.Settings.Values.Item.PutScopeQueryParameterType.Profile, cts.Token);
        Console.WriteLine($"{args[1]} set for {profileName}");
        return 0;
    }

    case "play-plan":
    {
        if (args.Length < 2) return Usage();
        if (!PlayPlanOptions.TryParse(args.Skip(2), out var options, out var error))
        {
            Console.Error.WriteLine(error);
            return Usage();
        }
        using var client = await CliSession.ResumeAsync(identity, cts.Token);
        if (client is null) { Console.Error.WriteLine("Not signed in."); return 1; }
        return await PlayPlanCommand.RunAsync(client, identity, args[1], options, cts.Token);
    }

    case "speed-test":
    {
        // Diagnostic: runs the same Core speed test the console runs, from this machine. Not reported.
        var mode = args.Length > 1 && args[1] == "accurate" ? Bale.Core.Playback.ConnectionSpeedTestMode.Accurate
            : Bale.Core.Playback.ConnectionSpeedTestMode.Quick;
        using var client = await CliSession.ResumeAsync(identity, cts.Token);
        if (client is null) { Console.Error.WriteLine("Not signed in."); return 1; }
        var profile = (await client.GetProfilesAsync(cts.Token)).FirstOrDefault(p => p.Name == "Bale Test");
        if (profile?.Id is null) { Console.Error.WriteLine("No profile named Bale Test."); return 1; }
        client.UseProfile(profile.Id);
        await client.GetAccountAsync(cts.Token);
        var state = await client.Playback.RefreshConnectionAsync(cts.Token);
        if (client.Playback.Speed.Schedule is not { } schedule) { Console.Error.WriteLine("Server offers no connection_speed_v1."); return 1; }
        Console.WriteLine($"connection={state?.Connection ?? "unknown"} target={schedule.TargetKbps?.ToString() ?? "none"} budget={state?.AutoBudgetKbps?.ToString() ?? "none"}");
        var clock = System.Diagnostics.Stopwatch.StartNew();
        var outcome = await client.Playback.RunSpeedTestAsync(schedule, mode, cts.Token);
        Console.WriteLine(outcome.Result is { } r
            ? $"{mode}: {r.Kbps} kbps lower_bound={r.LowerBound} bytes={r.Bytes} duration_ms={r.DurationMs} wall_ms={clock.ElapsedMilliseconds}"
            : $"{mode}: measured nothing retry_after={outcome.RetryAfter?.TotalSeconds.ToString() ?? "none"} wall_ms={clock.ElapsedMilliseconds}");
        Console.WriteLine("windows_kbps=" + string.Join(",", outcome.WindowKbps));
        return 0;
    }

    case "profiles" or "home" or "logout" or "detail" or "search" or "overlays" or "library-collections" or "library-containers" or "calendar":
    {
        using var client = await CliSession.ResumeAsync(identity, cts.Token);
        if (client is null)
        {
            Console.Error.WriteLine("Not signed in. Run: bale-cli login <server>");
            return 1;
        }

        if (command == "logout")
        {
            await client.SignOutAsync(cts.Token);
            CliSession.Delete();
            Console.WriteLine("Signed out.");
            return 0;
        }

        // BALE_PROFILE=<name> picks a profile when the account has several (Automatic picks none).
        var profiles = await client.GetProfilesAsync(cts.Token);
        if (Environment.GetEnvironmentVariable("BALE_PROFILE") is { Length: > 0 } wanted
            && profiles.FirstOrDefault(p => p.Name == wanted)?.Id is { } wantedId)
        {
            client.UseProfile(wantedId);
        }
        else if (client.ProfileId is null && ProfileChoice.Automatic(profiles, null) is { } automatic)
        {
            client.UseProfile(automatic.Id!);
        }

        if (command == "profiles")
        {
            foreach (var profile in await client.GetProfilesAsync(cts.Token))
            {
                var marks = string.Join(", ", new[] { profile.IsPrimary == true ? "primary" : null, profile.HasPin == true ? "PIN" : null, profile.IsChild == true ? "child" : null }.Where(m => m is not null));
                Console.WriteLine($"{(profile.Id == client.ProfileId ? "*" : " ")} {profile.Name} [{profile.Id}] {marks}");
            }

            return 0;
        }

        if (command == "library-collections")
        {
            // What the shell's Collections probe sees: each library's collection sections from /api/v2/library/{id}/collections.
            foreach (var library in (await client.Browse.LoadLibraryTabsAsync()).SelectMany(tab => tab.Libraries))
            {
                try
                {
                    using var page = await client.Grids.CollectionsAsync(library.Id!, cancellationToken: cts.Token);
                    Console.WriteLine($"{library.Name} [{library.Type}]: {page.Cards?.Rows.Count ?? 0} sections, {page.Cards?.Count ?? 0} collections");
                }
                catch (Exception ex) when (ex is not OperationCanceledException)
                {
                    Console.WriteLine($"{library.Name} [{library.Type}]: error {ex.GetType().Name}: {ex.Message}");
                }
            }

            return 0;
        }

        if (command == "library-containers")
        {
            // Read-only, counts only: pages GET /api/v2/catalog per type and buckets each item's
            // overlay_summary.container (the server's best file). Never prints item details.
            var census = new ContainerCensus();
            var clock = System.Diagnostics.Stopwatch.StartNew();
            var requests = 0;
            foreach (var kind in new[] { "movie", "episode" })
            {
                string? cursor = null;
                var seenCursors = new HashSet<string>();
                do
                {
                    var page = await client.Api.Api.V2.Catalog.GetAsync(config =>
                    {
                        config.QueryParameters.Source = Bale.Core.Api.Api.V2.Catalog.GetSourceQueryParameterType.Query;
                        config.QueryParameters.Type = kind;
                        config.QueryParameters.Limit = 100;
                        config.QueryParameters.Cursor = cursor;
                    }, cts.Token);
                    requests++;
                    Console.Error.WriteLine($"{kind}: page {requests} items={page?.Items?.Count ?? 0} total={page?.Total} ms={clock.ElapsedMilliseconds}");
                    foreach (var item in page?.Items ?? []) census.Add(kind, item.OverlaySummary?.Container);
                    cursor = page?.Page?.HasMore == true ? page.Page.NextCursor : null;
                    if (cursor is not null && !seenCursors.Add(cursor)) throw new InvalidDataException("Catalog cursor repeated.");
                }
                while (cursor is not null);
            }

            var kinds = census.Kinds.ToList();
            Console.WriteLine($"{"container",-28}{string.Concat(kinds.Select(k => $"{k,10}"))}{"total",10}");
            foreach (var bucket in census.Buckets())
            {
                var counts = kinds.Select(k => census.Count(k, bucket)).ToList();
                Console.WriteLine($"{bucket,-28}{string.Concat(counts.Select(c => $"{c,10}"))}{counts.Sum(),10}");
            }

            Console.WriteLine($"requests={requests} wall_ms={clock.ElapsedMilliseconds}");
            return 0;
        }

        if (command == "overlays")
        {
            // The card-overlay settings this profile sees: its own document, else the server default.
            var overlays = await client.ReadCardOverlaysAsync(cts.Token);
            Console.WriteLine($"enabled={overlays.Enabled} source={overlays.Source} preset={overlays.Preset} images={overlays.Images.Count}");
            if (overlays.Style is { } style) Console.WriteLine($"style: {style}");
            Console.WriteLine(overlays.SourceDocument ?? "(no document)");
            return 0;
        }

        if (command == "calendar")
        {
            if (!CalendarCommand.TryParse(args.Skip(1), out var calendar))
            {
                return Usage();
            }

            await calendar.RunAsync(client, cts.Token);
            return 0;
        }

        if (command == "search")
        {
            if (args.Length < 2)
            {
                return Usage();
            }

            using var found = await client.Grids.SearchAsync(string.Join(' ', args.Skip(1)), null, showAudiobooks: true, ArtworkWidths.Tv1080,
                cancellationToken: cts.Token);
            for (var i = 0; found.Cards?.Card(i) is { } card; i++)
            {
                Console.WriteLine($"{card.Title} [{card.Type} {card.ContentId}]");
                Console.WriteLine($"  image: {card.ImageUrl?.ToString() ?? "(none)"}");
            }

            return 0;
        }

        if (command == "detail")
        {
            if (args.Length < 2)
            {
                return Usage();
            }

            var detail = await client.Detail.LoadAsync(args[1], cts.Token);
            Console.WriteLine($"{detail.Title}{(detail.Subtitle is null ? "" : " — " + detail.Subtitle)}  [{detail.Type}]");
            Console.WriteLine($"  {string.Join(" · ", detail.SourceTokens)}  {detail.ContentRating}");
            Console.WriteLine($"  {string.Join(" · ", detail.Facts)}  {string.Join(" ", detail.Ratings.Select(r => r.Name + " " + r.Display))}  {string.Join(" ", detail.QualityBadges)}");
            Console.WriteLine($"  {detail.Tagline}");
            Console.WriteLine($"  {detail.CreditLine}");
            Console.WriteLine($"  flags: {detail.Flags}  play: {detail.PlayTargetId} (season {detail.PlaySeasonNumber})");
            Console.WriteLine($"  cast: {string.Join(", ", detail.Cast.Take(5).Select(c => $"{c.Name} ({c.Role})"))}");
            foreach (var version in detail.Versions)
            {
                var summary = string.Join(" · ", new[]
                {
                    PlaybackFormatting.VersionCompactLabel(version), PlaybackFormatting.VersionDetailLabel(version),
                }.Where(label => !string.IsNullOrWhiteSpace(label)));
                Console.WriteLine($"  version file={version.FileId} {summary}");
                foreach (var track in version.VideoTracks ?? [])
                {
                    Console.WriteLine($"    video codec={track.Codec} {track.Width}x{track.Height} bits={track.BitDepth} transfer={track.ColorTransfer} fps={track.FrameRate}");
                }

                // Silo's alternate-version fallback only moves between files with matching keys.
                if (!string.IsNullOrEmpty(version.EditionKey) || !string.IsNullOrEmpty(version.PresentationGroupKey) || !string.IsNullOrEmpty(version.PresentationKind))
                    Console.WriteLine($"    edition={version.EditionKey} group={version.PresentationGroupKey} kind={version.PresentationKind} part={version.PresentationPartIndex}");
                var audio = version.AudioTracks ?? [];
                foreach (var row in PlaybackFormatting.SelectorOptions(PlaybackSelectorKind.Audio, detail, new(version.FileId)))
                {
                    if (row.TrackIndex is not { } i) continue;
                    var track = audio[i];
                    Console.WriteLine($"    audio #{i} codec={track.Codec} lang={track.Language} layout={track.Layout} title=\"{track.Title}\": {row.Title}, {row.Detail}");
                }
                var subtitles = version.SubtitleTracks ?? [];
                for (var i = 0; i < subtitles.Count; i++)
                {
                    var track = subtitles[i];
                    Console.WriteLine($"    subtitle #{i} codec={track.Codec} lang={track.Language} external={track.External} forced={track.Forced}");
                }
            }
            if (detail.IsSeries)
            {
                var seasons = await client.Detail.SeasonsAsync(detail.ContentId, cts.Token);
                Console.WriteLine($"  seasons: {string.Join(", ", seasons.Select(s => $"{s.Title} ({s.EpisodeCount})"))}");
                var season = detail.PlaySeasonNumber ?? seasons.FirstOrDefault()?.Number ?? 1;
                var episodes = await client.Detail.EpisodesAsync(detail.ContentId, season, cts.Token);
                var nextUp = episodes.FirstOrDefault(e => e.ContentId == detail.PlayTargetId);
                Console.WriteLine($"  play button: {PlayLabel.For(detail, nextUp)}");
                foreach (var episode in episodes.Take(3))
                {
                    Console.WriteLine($"    {episode.Caption}  ({episode.CaptionMeta}){(episode.Played ? " (watched)" : "")}");
                }
            }
            else
            {
                Console.WriteLine($"  play button: {PlayLabel.For(detail, null)}");
            }

            // Trailers & More (TrailerLaunch): what each card does, never its link.
            foreach (var trailer in detail.Trailers)
            {
                var action = TrailerLaunch.For(trailer) switch
                {
                    ExtraPlayback extra => $"plays extra {extra.ContentId}" + (extra.FileId is { } file ? $" file={file}" : string.Empty),
                    TrailerLink => "opens YouTube",
                    _ => "does nothing",
                };
                Console.WriteLine($"  trailer: {trailer.Title} ({trailer.Secondary}): {action}");
            }

            // The title page's collections row (Android cb2c32d8a): one collection's other titles, or "Also in".
            try
            {
                var collections = await client.Detail.CollectionsRowAsync(detail.ContentId, detail.Type, cts.Token);
                Console.WriteLine(collections is null ? "  collections: none" : $"  collections: {collections.Title}"
                    + (collections.IsPreview ? " (preview + Explore all)" : string.Empty) + ": "
                    + string.Join(", ", collections.Cards.Select(card => $"{card.Title} [{card.ContentId}]")));
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                Console.WriteLine($"  collections: read failed ({ex.GetType().Name})");
            }

            return 0;
        }

        using var landing = args.Contains("--for-you")
            ? await client.Landing.ForYouAsync(ArtworkWidths.Tv1080, cancellationToken: cts.Token)
            : await client.Landing.HomeAsync(ArtworkWidths.Tv1080, cancellationToken: cts.Token);
        var rows = landing.Rows.Select((row, index) => new
        {
            Row = row,
            Cards = Enumerable.Range(0, row.Cards).Select(column => landing.Card(index, column)!).ToArray(),
        }).ToArray();
        if (args.Contains("--json"))
        {
            Console.WriteLine(JsonSerializer.Serialize(rows, new JsonSerializerOptions { WriteIndented = true }));
            return 0;
        }

        foreach (var (row, cards) in rows.Select(shown => (shown.Row, shown.Cards)))
        {
            Console.WriteLine($"## {row.Title}  ({row.SectionType}, {(row.Wide ? "Landscape" : "Poster")}{(row.Featured ? ", featured" : "")}, {row.Cards} cards)");
            foreach (var card in cards.Take(5))
            {
                var progress = card.Progress is { } p ? $" {p:P0}" : "";
                Console.WriteLine($"   {card.Title}{(card.EpisodeTitle is null ? "" : " — " + card.EpisodeTitle)}{progress}");
            }
        }

        return 0;
    }

    default:
        return Usage();
}
}
catch (Exception ex) when (command == "play-plan")
{
    PlayPlanCommand.PrintFailure("play-plan", ex);
    return 1;
}
catch (Bale.Core.Api.Models.Problem problem)
{
    Console.Error.WriteLine($"Server said {problem.Status}: {problem.Title}. {problem.Detail}");
    return 1;
}

static int Usage()
{
    Console.Error.WriteLine("usage: bale-cli <capability|pair-test|login> <server> | <profiles|home [--json] [--for-you]|detail <id>|search <query>|calendar [YYYY-MM-DD] [days] [following|trending|all]|overlays|library-collections|library-containers|play-plan <id> [Bale Test] [--file <fileId>] [--subtitle <index|-1>] [--av1-max-height <1080|2160>] [--hdr10] [--fallback-claims] [--delivery auto|hls|remux] [--start <seconds>] [--reanchor <seconds>] [--inspect-hls] [--url-file <path>] [--save-head <path> <MiB>] [--save-range <path> <offset> <bytes>] [--hold <seconds>]|setting <key> <json-value|clear>|logout>");
    return 2;
}

internal sealed record CliInstallation(string InstallationId) : Bale.Core.Playback.IPlaybackInstallationId;

/// <summary>The CLI's saved session. Only for development: the refresh token sits in a 0600 file.</summary>
internal sealed record CliSession(string Server, string RefreshToken, string? ProfileId)
{
    public static string Path { get; } = System.IO.Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "bale-cli", "session.json");

    public static void Save(CliSession session)
    {
        Directory.CreateDirectory(System.IO.Path.GetDirectoryName(Path)!);
        File.WriteAllText(Path, JsonSerializer.Serialize(session));
        if (!OperatingSystem.IsWindows())
        {
            File.SetUnixFileMode(Path, UnixFileMode.UserRead | UnixFileMode.UserWrite);
        }
    }

    public static void Delete() => File.Delete(Path);

    public static async Task<SiloClient?> ResumeAsync(ClientIdentity identity, CancellationToken cancellationToken)
    {
        if (!File.Exists(Path) || JsonSerializer.Deserialize<CliSession>(File.ReadAllText(Path)) is not { } saved
            || !ServerAddress.TryParse(saved.Server, out var server))
        {
            return null;
        }

        var client = new SiloClient(server, identity);
        if (!await client.ResumeAsync(saved.RefreshToken, cancellationToken))
        {
            client.Dispose();
            Delete();
            return null;
        }

        if (saved.ProfileId is not null)
        {
            client.UseProfile(saved.ProfileId);
        }

        Save(saved with { RefreshToken = client.RefreshToken! });
        return client;
    }
}
