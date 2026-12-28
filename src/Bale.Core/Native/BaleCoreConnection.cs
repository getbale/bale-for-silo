using System.Globalization;
using System.Text.Json;
using Bale.Core.Connection;
using Bale.Core.Playback;
using Bale.Core.Settings;

namespace Bale.Core.Native;

/// <summary>
/// Thin C# bridge for `native/bale-core/src/saved_servers.rs` and `connection_settings.rs`
/// over `bale_core_call` (JSON).
/// </summary>
internal static class BaleCoreConnection
{
    // --- ServerAddress ---

    public static string? TryParseServerAddress(string? input) =>
        BaleCoreNative.Call("server_address.try_parse", writer =>
        {
            writer.Text("input", input);
        }, BaleCoreJson.Default.String);

    public static string ToBaseUrl(string url) =>
        BaleCoreNative.Call("server_address.to_base_url", writer =>
        {
            writer.WriteString("url", url);
        }, BaleCoreJson.Default.String);

    public static string IdFor(string url) =>
        BaleCoreNative.Call("server_address.id_for", writer =>
        {
            writer.WriteString("url", url);
        }, BaleCoreJson.Default.String);

    public static string ServerDisplayName(string url, string? fetchedName, string? userOverrideName) =>
        BaleCoreNative.Call("server_address.display_name", writer =>
        {
            writer.WriteString("url", url);
            writer.Text("fetched_name", fetchedName);
            writer.Text("user_override_name", userOverrideName);
        }, BaleCoreJson.Default.String);

    public static string AccountDisplayName(string? username) =>
        BaleCoreNative.Call("saved_servers.account_display_name", writer =>
        {
            writer.Text("input", username);
        }, BaleCoreJson.Default.String);

    // --- The saved servers and accounts, and the app's session (native/bale-core/src/app_session/calls.rs) ---

    public static SavedAccount[] AccountsOn(SavedServerState state, string serverId) =>
        [.. BaleCoreNative.Call("saved_servers.accounts_on", writer =>
        {
            writer.WriteStartObject("state");
            WriteStateMembers(writer, state);
            writer.WriteEndObject();
            writer.WriteString("id", serverId);
        }, BaleCoreJson.Default.SavedAccountDtoArray).Select(FromDto)];

    /// <returns>The list and its version; null when that is <paramref name="version"/> still.</returns>
    public static (ulong Version, SavedServerState State)? KnownList(ulong version) =>
        BaleCoreNative.Call("saved_list.known", writer => writer.WriteNumber("version", version), BaleCoreJson.Default.KnownListDto) is { } known ? (known.Version, FromDto(known.State)) : null;

    /// <returns>Null before the session is open.</returns>
    public static KnownSessionDto? KnownSession() =>
        BaleCoreNative.Call("app.known", static _ => { }, BaleCoreJson.Default.KnownSessionDto);

    /// <summary>The server whose login the command-line tool's file holds (sign_in/in_a_file.rs).</summary>
    public static string? ServerOfFile(string path) =>
        BaleCoreNative.Call("sign_in.server_of_file", path, BaleCoreJson.Default.String, BaleCoreJson.Default.String);

    public static void Ask(string name, bool argument) =>
        BaleCoreNative.Call(name, argument, BaleCoreJson.Default.Boolean, BaleCoreJson.Default.JsonElement);

    // --- ConnectionSettings ---

    public static ConnectionSpeedNotice? NoticeForTest(bool mediaActive, ConnectionSpeedTestOutcome? outcome,
        ConnectionSpeedReport? report, DateTimeOffset now)
    {
        var dto = BaleCoreNative.Call("connection_settings.notice_for_test", writer =>
        {
            writer.WriteBoolean("media_active", mediaActive);
            writer.WriteBoolean("has_outcome", outcome is not null);
            if (outcome?.RetryAfter is { } wait) writer.WriteNumber("retry_after_ticks", wait.Ticks);
            else writer.WriteNull("retry_after_ticks");
            writer.WriteBoolean("has_result", outcome?.Result is not null);
            writer.WriteBoolean("report_accepted", report == ConnectionSpeedReport.Accepted);
            writer.WriteNumber("now_ticks", now.UtcTicks);
        }, BaleCoreJson.Default.ConnectionSpeedNoticeDto);
        return dto is null ? null : new ConnectionSpeedNotice(ParseNoticeKind(dto.Kind),
            dto.RetryUntilTicks is { } ticks ? new DateTimeOffset(ticks, TimeSpan.Zero) : null);
    }

    // --- Serialization helpers ---

    internal static void WriteConnectionState(Utf8JsonWriter writer, ConnectionStateV2 connection, TimeZoneInfo zone)
    {
        writer.WriteStartObject();
        writer.WritePropertyName("probe");
        if (connection.Probe is { } probe) WriteProbe(writer, probe);
        else writer.WriteNullValue();
        writer.WritePropertyName("playback_sample");
        if (connection.PlaybackSample is { } sample) WriteSample(writer, sample);
        else writer.WriteNullValue();
        writer.WritePropertyName("learned_limit");
        if (connection.LearnedLimit is { } limit)
        {
            writer.WriteStartObject();
            WriteLearnedLimitFields(writer, limit, zone);
            writer.WriteEndObject();
        }
        else writer.WriteNullValue();
        if (connection.AutoBudgetKbps is { } budget) writer.WriteNumber("auto_budget_kbps", budget);
        else writer.WriteNull("auto_budget_kbps");
        writer.WriteEndObject();
    }

    private static void WriteProbe(Utf8JsonWriter writer, ConnectionProbeV2 probe)
    {
        writer.WriteStartObject();
        writer.WriteNumber("kbps", probe.Kbps);
        writer.WriteBoolean("lower_bound", probe.LowerBound);
        if (probe.MeasuredAt == default) writer.WriteNull("measured_at_ticks");
        else writer.WriteNumber("measured_at_ticks", probe.MeasuredAt.UtcTicks);
        writer.Text("transport", probe.Transport);
        writer.WriteEndObject();
    }

    private static void WriteSample(Utf8JsonWriter writer, ConnectionSampleV2 sample)
    {
        writer.WriteStartObject();
        writer.WriteNumber("kbps", sample.Kbps);
        if (sample.MeasuredAt == default) writer.WriteNull("measured_at_ticks");
        else writer.WriteNumber("measured_at_ticks", sample.MeasuredAt.UtcTicks);
        writer.WriteEndObject();
    }

    private static void WriteLearnedLimitFields(Utf8JsonWriter writer, ConnectionLearnedLimitV2 limit, TimeZoneInfo zone)
    {
        writer.WriteNumber("kbps", limit.Kbps);
        if (limit.ObservedAt == default)
        {
            writer.WriteNull("observed_month");
            writer.WriteNull("observed_day");
        }
        else
        {
            var local = TimeZoneInfo.ConvertTime(limit.ObservedAt, zone);
            writer.WriteNumber("observed_month", local.Month);
            writer.WriteNumber("observed_day", local.Day);
        }
    }

    internal static string NoticeKindWire(ConnectionSpeedNoticeKind kind) => kind switch
    {
        ConnectionSpeedNoticeKind.TryAgain => "try_again",
        ConnectionSpeedNoticeKind.StopPlayback => "stop_playback",
        ConnectionSpeedNoticeKind.NotSaved => "not_saved",
        _ => "failed",
    };

    private static ConnectionSpeedNoticeKind ParseNoticeKind(string kind) => kind switch
    {
        "try_again" => ConnectionSpeedNoticeKind.TryAgain,
        "stop_playback" => ConnectionSpeedNoticeKind.StopPlayback,
        "not_saved" => ConnectionSpeedNoticeKind.NotSaved,
        _ => ConnectionSpeedNoticeKind.Failed,
    };

    /// <summary>What Rust reads as saved_servers.rs's <c>SavedServerState</c>, in an object that the caller began.</summary>
    internal static void WriteStateMembers(Utf8JsonWriter writer, SavedServerState state)
    {
        writer.WritePropertyName("entries");
        if (state.Entries is null) writer.WriteNullValue();
        else
        {
            writer.WriteStartArray();
            foreach (var s in state.Entries)
            {
                if (s is null) writer.WriteNullValue();
                else WriteServer(writer, s);
            }
            writer.WriteEndArray();
        }
        writer.WritePropertyName("accounts");
        if (state.Accounts is null) writer.WriteNullValue();
        else
        {
            writer.WriteStartArray();
            foreach (var a in state.Accounts)
            {
                if (a is null) writer.WriteNullValue();
                else WriteAccount(writer, a);
            }
            writer.WriteEndArray();
        }
        writer.Text("active_server_id", state.ActiveServerId);
        writer.Text("active_account_id", state.ActiveAccountId);
        writer.WritePropertyName("approved_http_origins");
        if (state.ApprovedHttpOrigins is null) writer.WriteNullValue();
        else
        {
            writer.WriteStartArray();
            foreach (var o in state.ApprovedHttpOrigins) writer.WriteStringValue(o);
            writer.WriteEndArray();
        }
    }

    private static void WriteServer(Utf8JsonWriter writer, SavedServer s)
    {
        writer.WriteStartObject();
        writer.Text("id", s.Id);
        writer.Text("url", s.Url);
        writer.Text("fetched_name", s.FetchedName);
        writer.WriteNumber("last_used_at_epoch_ms", s.LastUsedAtEpochMs);
        writer.Text("verified_server_id", s.VerifiedServerId);
        writer.WriteBoolean("legacy_data_unclaimed", s.LegacyDataUnclaimed);
        writer.Text("user_override_name", s.UserOverrideName);
        writer.WriteEndObject();
    }

    private static void WriteAccount(Utf8JsonWriter writer, SavedAccount a)
    {
        writer.WriteStartObject();
        writer.Text("id", a.Id);
        writer.Text("server_id", a.ServerId);
        writer.Text("credential_key", a.CredentialKey);
        writer.Text("server_user_id", a.ServerUserId);
        writer.Text("username", a.Username);
        writer.Text("profile_id", a.ProfileId);
        writer.Text("profile_name", a.ProfileName);
        writer.Text("profile_avatar", a.ProfileAvatar);
        writer.Text("access_token_expires_at", FormatDateTimeOffset(a.AccessTokenExpiresAt));
        if (a.ProfileCount is { } count) writer.WriteNumber("profile_count", count);
        else writer.WriteNull("profile_count");
        writer.WriteNumber("added_at_epoch_ms", a.AddedAtEpochMs);
        writer.WriteNumber("last_used_at_epoch_ms", a.LastUsedAtEpochMs);
        writer.WriteBoolean("needs_sign_in", a.NeedsSignIn);
        writer.WriteBoolean("adopts_legacy_data", a.AdoptsLegacyData);
        writer.WriteEndObject();
    }

    private static string? FormatDateTimeOffset(DateTimeOffset? value) =>
        value?.ToString("O", CultureInfo.InvariantCulture);

    private static DateTimeOffset? ParseDateTimeOffset(string? value) =>
        value is null ? null : DateTimeOffset.Parse(value, CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind);

    private static SavedServer FromDto(SavedServerDto s) => new(
        s.Id, s.Url, s.FetchedName, s.LastUsedAtEpochMs, s.VerifiedServerId, s.LegacyDataUnclaimed, s.UserOverrideName);

    private static SavedAccount FromDto(SavedAccountDto a) => new(
        a.Id, a.ServerId, a.CredentialKey, a.ServerUserId, a.Username, a.ProfileId, a.ProfileName, a.ProfileAvatar,
        ParseDateTimeOffset(a.AccessTokenExpiresAt), a.ProfileCount, a.AddedAtEpochMs, a.LastUsedAtEpochMs,
        a.NeedsSignIn, a.AdoptsLegacyData);

    private static SavedServerState FromDto(SavedServerStateDto s) => new(
        [.. s.Entries.Select(FromDto)], [.. s.Accounts.Select(FromDto)],
        s.ActiveServerId, s.ActiveAccountId, s.ApprovedHttpOrigins);
}

internal sealed record SavedServerDto(
    string Id, string Url, string? FetchedName, long LastUsedAtEpochMs, string? VerifiedServerId,
    bool LegacyDataUnclaimed, string? UserOverrideName);

internal sealed record SavedAccountDto(
    string Id, string ServerId, string CredentialKey, string? ServerUserId, string? Username,
    string? ProfileId, string? ProfileName, string? ProfileAvatar, string? AccessTokenExpiresAt,
    int? ProfileCount, long AddedAtEpochMs, long LastUsedAtEpochMs, bool NeedsSignIn, bool AdoptsLegacyData);

internal sealed record SavedServerStateDto(
    SavedServerDto[] Entries, SavedAccountDto[] Accounts, string? ActiveServerId, string? ActiveAccountId,
    string[] ApprovedHttpOrigins);

internal sealed record KnownListDto(ulong Version, SavedServerStateDto State);

internal sealed record KnownSessionDto(bool IsUnreachable, string? ServerVersion, string? Server);

internal sealed record ConnectionSpeedNoticeDto(string Kind, long? RetryUntilTicks);
