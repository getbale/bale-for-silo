using System.Buffers;
using System.Collections.Concurrent;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Bale.Core.Connection;

namespace Bale.Core.Native;

internal sealed partial class BaleCoreApi
{
    /// <summary>
    /// What a signed-in viewer's player has with the server (native/bale-core/src/abi_player.rs): it is asked questions and
    /// answers each once. Its requests carry that viewer's login and profile, and end when somebody else watches.
    /// </summary>
    internal sealed class Player : IDisposable
    {
        // Rust knows a player by its number here: a request under way outlives it, and then finds nobody.
        private static readonly ConcurrentDictionary<nint, Player> Players = new();
        private static long _players;

        private readonly BaleCoreApi _api;
        private readonly ProfileRequestOption _viewer;
        private readonly nint _number = (nint)Interlocked.Increment(ref _players);
        private readonly PlayerHandle _handle;
        private readonly CancellationTokenRegistration _apiDisposed;
        private readonly ConcurrentDictionary<ulong, TaskCompletionSource<(bool Failed, byte[] Json)>> _asked = new();
        private ulong _questions;

        /// <param name="arguments">Writes the members of viewer.rs's <c>ViewerArguments</c>.</param>
        public unsafe Player(BaleCoreApi api, ProfileRequestOption viewer, Action<Utf8JsonWriter> arguments)
        {
            ObjectDisposedException.ThrowIf(api._lifetime.IsCancellationRequested, api);
            _api = api;
            _viewer = viewer;
            Players[_number] = this;
            var json = Json(arguments);
            fixed (byte* data = json)
                _handle = new PlayerHandle(bale_core_player_open(api._session, data, (nuint)json.Length, &OnLoginAsked, &IsViewerCurrent, &OnAnswer, _number));
            if (_handle.IsInvalid)
            {
                Players.TryRemove(_number, out _);
                throw new BaleCoreException("The player's session could not be opened.");
            }
            _apiDisposed = api._lifetime.Token.Register(Dispose);
        }

        /// <summary>It is open, and its viewer is still the one who is signed in.</summary>
        public bool IsCurrent => !_handle.IsClosed && _viewer.IsCurrent;

        public bool HasJournal { get; private set; }

        /// <param name="journal">Writes viewer.rs's <c>OpenJournal</c>.</param>
        public void OpenJournal(Action<Utf8JsonWriter> journal)
        {
            Tell(journal, BaleCoreJson.Default.JsonElement);
            HasJournal = true;
        }

        /// <summary>Tells or asks what needs no server, and has the answer at once.</summary>
        /// <param name="note">Writes the members of plays.rs's <c>Note</c>.</param>
        public T Tell<T>(Action<Utf8JsonWriter> note, JsonTypeInfo<T> resultType)
        {
            var (number, answered) = Expect();
            if (!Ask(number, Json(note)) || !answered.Task.IsCompletedSuccessfully)
            {
                _asked.TryRemove(number, out _);
                throw new OperationCanceledException("The player's session is closed.");
            }
            return Read(answered.Task.Result, resultType, CancellationToken.None);
        }

        /// <summary>Tells something that doesn't matter anymore once the player is closed.</summary>
        public void TryTell(Action<Utf8JsonWriter> note) => Begin(note);

        /// <summary>Asks a question whose answer nobody waits for.</summary>
        /// <returns>Its number.</returns>
        public ulong Begin(Action<Utf8JsonWriter> question)
        {
            var number = Interlocked.Increment(ref _questions);
            Ask(number, Json(question));
            return number;
        }

        /// <summary>Asks a question. Rust has it when this returns, so that a later one comes after it.</summary>
        /// <param name="question">Writes the question's members (viewer.rs's <c>Question</c>).</param>
        public async Task<T> AskAsync<T>(Action<Utf8JsonWriter> question, JsonTypeInfo<T> resultType, CancellationToken cancellationToken)
        {
            cancellationToken.ThrowIfCancellationRequested();
            var (number, answered) = Expect();
            if (!Ask(number, Json(question)))
            {
                _asked.TryRemove(number, out _);
                throw new OperationCanceledException("The player's session is closed.");
            }
            try
            {
                return Read(await answered.Task.WaitAsync(cancellationToken).ConfigureAwait(false), resultType, cancellationToken);
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                CallOff(number);
                throw;
            }
        }

        /// <summary>Ends every question that is still open.</summary>
        public void Dispose()
        {
            if (!Players.TryRemove(_number, out _)) return;
            _apiDisposed.Unregister();
            _handle.Dispose();
            foreach (var number in _asked.Keys)
                if (_asked.TryRemove(number, out var asked)) asked.TrySetCanceled();
        }

        private unsafe bool Ask(ulong number, byte[] question)
        {
            if (_handle.IsClosed) return false;
            try
            {
                fixed (byte* json = question) return bale_core_player_ask(_handle, number, json, (nuint)question.Length) == 0;
            }
            catch (ObjectDisposedException) { return false; }
        }

        private (ulong Number, TaskCompletionSource<(bool Failed, byte[] Json)> Answered) Expect()
        {
            var number = Interlocked.Increment(ref _questions);
            var answered = new TaskCompletionSource<(bool Failed, byte[] Json)>(TaskCreationOptions.RunContinuationsAsynchronously);
            _asked[number] = answered;
            return (number, answered);
        }

        private static T Read<T>((bool Failed, byte[] Json) answer, JsonTypeInfo<T> resultType, CancellationToken cancellationToken) => answer.Failed
            ? throw Exception(JsonSerializer.Deserialize(answer.Json, BaleCoreApiJson.Default.BaleCoreApiFailure)!, cancellationToken)
            : JsonSerializer.Deserialize(answer.Json, resultType)!;

        /// <summary>Nobody waits for that answer anymore.</summary>
        public void CallOff(ulong number)
        {
            try { bale_core_player_call_off(_handle, number); }
            catch (ObjectDisposedException) { /* Closing calls everything off. */ }
        }

        internal static byte[] Json(Action<Utf8JsonWriter> members)
        {
            var buffer = new ArrayBufferWriter<byte>();
            using (var json = new Utf8JsonWriter(buffer))
            {
                json.WriteStartObject();
                members(json);
                json.WriteEndObject();
            }
            return buffer.WrittenSpan.ToArray();
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static byte IsViewerCurrent(nint number) => Convert.ToByte(Players.TryGetValue(number, out var player) && player._viewer.IsCurrent);

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static unsafe void OnAnswer(nint number, ulong question, int failed, byte* json, nuint length)
        {
            if (Players.TryGetValue(number, out var player) && player._asked.TryRemove(question, out var asked))
                asked.TrySetResult((failed != 0, new ReadOnlySpan<byte>(json, checked((int)length)).ToArray()));
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static unsafe void OnLoginAsked(nint number, nint question, byte* rejected, nuint length)
        {
            var token = rejected is null ? null : Encoding.UTF8.GetString(rejected, checked((int)length));
            _ = AnswerLoginAsync(Players.GetValueOrDefault(number), question, token);
        }

        private static async Task AnswerLoginAsync(Player? player, nint question, string? rejected) =>
            Answer(question, player is null ? NoLogin("stopped") : await player._api.LoginAsync(rejected, player._viewer).ConfigureAwait(false));
    }

    private sealed class PlayerHandle : SafeHandle
    {
        public PlayerHandle(nint value) : base(0, ownsHandle: true) => SetHandle(value);
        public override bool IsInvalid => handle == 0;
        protected override bool ReleaseHandle()
        {
            bale_core_player_close(handle);
            return true;
        }
    }

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe nint bale_core_player_open(SessionHandle session, byte* json, nuint length,
        delegate* unmanaged[Cdecl]<nint, nint, byte*, nuint, void> askLogin, delegate* unmanaged[Cdecl]<nint, byte> isCurrent,
        delegate* unmanaged[Cdecl]<nint, ulong, int, byte*, nuint, void> hear, nint context);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern unsafe int bale_core_player_ask(PlayerHandle player, ulong number, byte* json, nuint length);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_player_call_off(PlayerHandle player, ulong number);

    [DllImport(Library, ExactSpelling = true, CallingConvention = CallingConvention.Cdecl)]
    private static extern void bale_core_player_close(nint player);
}
