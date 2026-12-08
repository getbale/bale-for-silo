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

    public static string HostLabel(string url) =>
        BaleCoreNative.Call("server_address.host_label", writer =>
        {
            writer.WriteString("url", url);
        }, BaleCoreJson.Default.String);

    public static string AccountDisplayName(string? username) =>
        BaleCoreNative.Call("saved_servers.account_display_name", writer =>
        {
            writer.Text("input", username);
        }, BaleCoreJson.Default.String);

    // --- SavedServerRegistry ---

    public static SavedServerState Validate(SavedServerState? state)
    {
        var result = BaleCoreNative.Call("saved_servers.validate", writer =>
        {
            writer.WritePropertyName("state");
            if (state is null) writer.WriteNullValue();
            else WriteRawState(writer, state);
        }, BaleCoreJson.Default.BaleCoreCheckedSavedServerStateDto);
        if (result.InvalidData is { } message) throw new JsonException(message);
        return FromDto(result.Ok!);
    }

    public static V1StateDto MigrateParseV1(string v1Json)
    {
        var result = BaleCoreNative.Call("saved_servers.migrate_parse_v1", writer =>
        {
            writer.WriteString("v1_json", v1Json);
        }, BaleCoreJson.Default.BaleCoreCheckedV1StateDto);
        if (result.InvalidData is { } message) throw new JsonException(message);
        return result.Ok!;
    }

    public static V1StateDto? MigrateFromLegacy(LegacyServerSession legacy, long nowMs) =>
        BaleCoreNative.Call("saved_servers.migrate_from_legacy", writer =>
        {
            writer.WriteStartObject("legacy");
            writer.Text("server_url", legacy.ServerUrl);
            writer.Text("fetched_name", legacy.FetchedName);
            writer.Text("profile_id", legacy.ProfileId);
            writer.Text("profile_name", legacy.ProfileName);
            writer.Text("profile_avatar", legacy.ProfileAvatar);
            writer.Text("account_name", legacy.AccountName);
            writer.Text("access_token_expires_at", FormatDateTimeOffset(legacy.AccessTokenExpiresAt));
            writer.WriteEndObject();
            writer.WriteNumber("now_ms", nowMs);
        }, BaleCoreJson.Default.V1StateDto);

    public static SavedServerState MigrateFinish(V1StateDto v1, bool[] signedIn, string[] newAccountIds) =>
        FromDto(BaleCoreNative.Call("saved_servers.migrate_finish", writer =>
        {
            writer.WritePropertyName("v1");
            JsonSerializer.Serialize(writer, v1, BaleCoreJson.Default.V1StateDto);
            writer.WriteStartArray("signed_in");
            foreach (var b in signedIn) writer.WriteBooleanValue(b);
            writer.WriteEndArray();
            writer.WriteStartArray("new_account_ids");
            foreach (var id in newAccountIds) writer.WriteStringValue(id);
            writer.WriteEndArray();
        }, BaleCoreJson.Default.SavedServerStateDto));

    public static SavedServer[] Sorted(SavedServerState state) =>
        [.. BaleCoreNative.Call("saved_servers.sorted", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
        }, BaleCoreJson.Default.SavedServerDtoArray).Select(FromDto)];

    public static SavedAccount[] AccountsOn(SavedServerState state, string serverId) =>
        [.. BaleCoreNative.Call("saved_servers.accounts_on", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("id", serverId);
        }, BaleCoreJson.Default.SavedAccountDtoArray).Select(FromDto)];

    public static AccountServerGroup[] Groups(SavedServerState state) =>
        [.. BaleCoreNative.Call("saved_servers.groups", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
        }, BaleCoreJson.Default.AccountServerGroupDtoArray)
            .Select(g => new AccountServerGroup(FromDto(g.Server), [.. g.Accounts.Select(FromDto)]))];

    public static SavedServerState AddAndActivate(SavedServerState state, string baseUrl, string? name,
        string? verifiedServerId, long nowMs) =>
        FromDto(BaleCoreNative.Call("saved_servers.add_and_activate", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("base_url", baseUrl);
            writer.Text("name", name);
            writer.Text("verified_server_id", verifiedServerId);
            writer.WriteNumber("now_ms", nowMs);
        }, BaleCoreJson.Default.SavedServerStateDto));

    public static SavedServerState Activate(SavedServerState state, string id, long nowMs)
    {
        var result = BaleCoreNative.Call("saved_servers.activate", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("id", id);
            writer.WriteNumber("now_ms", nowMs);
        }, BaleCoreJson.Default.BaleCoreCheckedSavedServerStateDto);
        if (result.InvalidData is { } message) throw new ArgumentException(message);
        return FromDto(result.Ok!);
    }

    public static SavedServerState ActivateAccount(SavedServerState state, string serverId, string? accountId, long nowMs)
    {
        var result = BaleCoreNative.Call("saved_servers.activate_account", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("server_id", serverId);
            writer.Text("account_id", accountId);
            writer.WriteNumber("now_ms", nowMs);
        }, BaleCoreJson.Default.BaleCoreCheckedSavedServerStateDto);
        if (result.InvalidData is { } message) throw new ArgumentException(message);
        return FromDto(result.Ok!);
    }

    public static SavedServerState UpdateActive(SavedServerState state, SavedServer updated) =>
        FromDto(BaleCoreNative.Call("saved_servers.update_active", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WritePropertyName("updated");
            WriteServer(writer, updated);
        }, BaleCoreJson.Default.SavedServerStateDto));

    public static SavedServerState? Rename(SavedServerState state, string serverId, string? name)
    {
        var dto = BaleCoreNative.Call("saved_servers.rename", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("server_id", serverId);
            writer.Text("name", name);
        }, BaleCoreJson.Default.SavedServerStateDto);
        return dto is null ? null : FromDto(dto);
    }

    public static SavedServerState? UpdateAccount(SavedServerState state, string accountId, SavedAccount updated)
    {
        var dto = BaleCoreNative.Call("saved_servers.update_account", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("account_id", accountId);
            writer.WritePropertyName("updated");
            WriteAccount(writer, updated);
        }, BaleCoreJson.Default.SavedServerStateDto);
        return dto is null ? null : FromDto(dto);
    }

    public static SavedServerState? RecordProfileCount(SavedServerState state, string accountId, int count)
    {
        var dto = BaleCoreNative.Call("saved_servers.record_profile_count", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("account_id", accountId);
            writer.WriteNumber("count", count);
        }, BaleCoreJson.Default.SavedServerStateDto);
        return dto is null ? null : FromDto(dto);
    }

    public static (SavedServerState State, SavedAccount Account) AdoptSignIn(SavedServerState state,
        string? serverUserId, string? username, long nowMs, string newAccountId)
    {
        var result = BaleCoreNative.Call("saved_servers.adopt_sign_in", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.Text("server_user_id", serverUserId);
            writer.Text("username", username);
            writer.WriteNumber("now_ms", nowMs);
            writer.WriteString("new_account_id", newAccountId);
        }, BaleCoreJson.Default.BaleCoreCheckedAdoptSignInResultDto);
        if (result.InvalidData is { } message) throw new InvalidOperationException(message);
        return (FromDto(result.Ok!.State), FromDto(result.Ok.Account));
    }

    public static SavedServerState MarkNeedsSignIn(SavedServerState state, string accountId) =>
        FromDto(BaleCoreNative.Call("saved_servers.mark_needs_sign_in", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("id", accountId);
        }, BaleCoreJson.Default.SavedServerStateDto));

    public static (SavedServerState State, SavedAccount[] Removed) RemoveAccount(SavedServerState state,
        string accountId, bool removeServer)
    {
        var result = BaleCoreNative.Call("saved_servers.remove_account", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("account_id", accountId);
            writer.WriteBoolean("remove_server", removeServer);
        }, BaleCoreJson.Default.BaleCoreCheckedRemoveResultDto);
        if (result.InvalidData is { } message) throw new ArgumentException(message);
        return (FromDto(result.Ok!.State), [.. result.Ok.Removed.Select(FromDto)]);
    }

    public static (SavedServerState State, SavedAccount[] Removed) Remove(SavedServerState state, string id)
    {
        var dto = BaleCoreNative.Call("saved_servers.remove", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("id", id);
        }, BaleCoreJson.Default.RemoveResultDto);
        return (FromDto(dto.State), [.. dto.Removed.Select(FromDto)]);
    }

    public static (SavedServerState State, int RemovedCount) RemoveAccountlessServers(SavedServerState state)
    {
        var dto = BaleCoreNative.Call("saved_servers.remove_accountless_servers", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
        }, BaleCoreJson.Default.RemoveAccountlessResultDto);
        return (FromDto(dto.State), dto.RemovedCount);
    }

    public static AccountRoute Route(SavedServerState state, bool selectionRequired, IReadOnlyList<string> sessionAccountIds)
    {
        var value = BaleCoreNative.Call("saved_servers.route", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteBoolean("selection_required", selectionRequired);
            writer.WriteStartArray("session_account_ids");
            foreach (var id in sessionAccountIds) writer.WriteStringValue(id);
            writer.WriteEndArray();
        }, BaleCoreJson.Default.String);
        return value switch
        {
            "server_entry" => AccountRoute.ServerEntry,
            "restore" => AccountRoute.Restore,
            "change_account" => AccountRoute.ChangeAccount,
            _ => AccountRoute.SignIn,
        };
    }

    public static bool RequiresHttpApproval(SavedServerState state, string? originDigest) =>
        BaleCoreNative.Call("saved_servers.requires_http_approval", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.Text("origin_digest", originDigest);
        }, BaleCoreJson.Default.Boolean);

    public static SavedServerState ApproveHttp(SavedServerState state, string originDigest) =>
        FromDto(BaleCoreNative.Call("saved_servers.approve_http", writer =>
        {
            writer.WritePropertyName("state");
            WriteState(writer, state);
            writer.WriteString("origin_digest", originDigest);
        }, BaleCoreJson.Default.SavedServerStateDto));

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

    public static string? NoticeText(ConnectionSpeedNoticeKind kind, DateTimeOffset? retryUntil, DateTimeOffset now) =>
        BaleCoreNative.Call("connection_settings.notice_text", writer =>
        {
            writer.WriteString("kind", NoticeKindWire(kind));
            if (retryUntil is { } until) writer.WriteNumber("retry_until_ticks", until.UtcTicks);
            else writer.WriteNull("retry_until_ticks");
            writer.WriteNumber("now_ticks", now.UtcTicks);
        }, BaleCoreJson.Default.String);

    public static ConnectionSettingsView BuildConnectionSettings(BufferingQualitySetting mode, ConnectionStateV2? connection,
        bool offered, bool metered, bool testing, ConnectionSpeedNotice? notice, DateTimeOffset now, TimeZoneInfo zone)
    {
        var dto = BaleCoreNative.Call("connection_settings.build", writer =>
        {
            writer.WriteBoolean("mode_supported", mode.Supported);
            writer.WriteString("mode_value", BufferingQualityModes.Wire(mode.Value));
            writer.WritePropertyName("connection");
            if (connection is null) writer.WriteNullValue();
            else WriteConnectionState(writer, connection, zone);
            writer.WriteBoolean("offered", offered);
            writer.WriteBoolean("metered", metered);
            writer.WriteBoolean("testing", testing);
            writer.WritePropertyName("notice");
            if (notice is null) writer.WriteNullValue();
            else
            {
                writer.WriteStartObject();
                writer.WriteString("kind", NoticeKindWire(notice.Kind));
                if (notice.RetryUntil is { } until) writer.WriteNumber("retry_until_ticks", until.UtcTicks);
                else writer.WriteNull("retry_until_ticks");
                writer.WriteEndObject();
            }
            writer.WriteNumber("now_ticks", now.UtcTicks);
        }, BaleCoreJson.Default.ConnectionSettingsViewDto);
        return new ConnectionSettingsView(dto.ModeShown, dto.ModeValue, dto.LearnedLimit, dto.ConnectionShown,
            dto.Skipped, dto.TestValue, dto.SpeedLine, dto.Notice, dto.Budget);
    }

    public static string SpeedLine(ConnectionStateV2? connection, DateTimeOffset now) =>
        BaleCoreNative.Call("connection_settings.speed_line", writer =>
        {
            writer.WritePropertyName("probe");
            if (connection?.Probe is { } probe) WriteProbe(writer, probe);
            else writer.WriteNullValue();
            writer.WritePropertyName("playback_sample");
            if (connection?.PlaybackSample is { } sample) WriteSample(writer, sample);
            else writer.WriteNullValue();
            writer.WriteNumber("now_ticks", now.UtcTicks);
        }, BaleCoreJson.Default.String);

    public static string LearnedLimitLabel(ConnectionLearnedLimitV2 limit, TimeZoneInfo zone) =>
        BaleCoreNative.Call("connection_settings.learned_limit_label", writer =>
        {
            WriteLearnedLimitFields(writer, limit, zone);
        }, BaleCoreJson.Default.String);

    public static string? Age(DateTimeOffset measuredAt, DateTimeOffset now) =>
        BaleCoreNative.Call("connection_settings.age", writer =>
        {
            if (measuredAt == default) writer.WriteNull("measured_at_ticks");
            else writer.WriteNumber("measured_at_ticks", measuredAt.UtcTicks);
            writer.WriteNumber("now_ticks", now.UtcTicks);
        }, BaleCoreJson.Default.String);

    public static string Transport(string? transport) =>
        BaleCoreNative.Call("connection_settings.transport", writer =>
        {
            writer.Text("input", transport);
        }, BaleCoreJson.Default.String);

    public static string Count(int count, string one, string other) =>
        BaleCoreNative.Call("connection_settings.count", writer =>
        {
            writer.WriteNumber("count", count);
            writer.WriteString("one", one);
            writer.WriteString("other", other);
        }, BaleCoreJson.Default.String);

    // --- Serialization helpers ---

    private static void WriteConnectionState(Utf8JsonWriter writer, ConnectionStateV2 connection, TimeZoneInfo zone)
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

    private static string NoticeKindWire(ConnectionSpeedNoticeKind kind) => kind switch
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

    private static void WriteRawState(Utf8JsonWriter writer, SavedServerState state)
    {
        writer.WriteStartObject();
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
        writer.WriteEndObject();
    }

    private static void WriteState(Utf8JsonWriter writer, SavedServerState state) => WriteRawState(writer, state);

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

internal sealed record V1ServerDto(
    string Id, string Url, string CredentialKey, string? FetchedName, string? ProfileId,
    string? ProfileName, string? ProfileAvatar, string? AccountName, string? AccessTokenExpiresAt,
    long LastUsedAtEpochMs, string? VerifiedServerId);

internal sealed record V1StateDto(V1ServerDto[] Entries, string? ActiveServerId, string[] ApprovedHttpOrigins);

internal sealed record AccountServerGroupDto(SavedServerDto Server, SavedAccountDto[] Accounts);

internal sealed record AdoptSignInResultDto(SavedServerStateDto State, SavedAccountDto Account);

internal sealed record RemoveResultDto(SavedServerStateDto State, SavedAccountDto[] Removed);

internal sealed record RemoveAccountlessResultDto(SavedServerStateDto State, int RemovedCount);

internal sealed record ConnectionSpeedNoticeDto(string Kind, long? RetryUntilTicks);

internal sealed record ConnectionSettingsViewDto(
    bool ModeShown, string ModeValue, string? LearnedLimit, bool ConnectionShown, bool Skipped,
    string TestValue, string? SpeedLine, string? Notice, string? Budget);
