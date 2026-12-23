namespace Bale.Core.Detail;

/// <summary>
/// The viewer's writes on a title page: one runs at a time, its change shows before the server answers and goes back when
/// the server refuses it. Also tells which reads a Watched write made old. Everything runs on the page's thread.
/// </summary>
public sealed class DetailWrites
{
    /// <summary>What the page says when the server refused the write.</summary>
    public const string FailedMessage = "Couldn't update that. Try again.";

    private int _watched;

    /// <summary>True while a write waits for its answer; the flags on the page are that write's.</summary>
    public bool Running { get; private set; }

    /// <summary>True once the server took the write; false when it refused it, or when another one still runs (nothing happens then).</summary>
    public async Task<bool> RunAsync(Action show, Func<Task> write, Action<Exception> undo)
    {
        if (Running) return false;
        Running = true;
        try
        {
            show();
            await write();
            return true;
        }
        catch (Exception ex)
        {
            undo(ex);
            return false;
        }
        finally
        {
            Running = false;
        }
    }

    /// <summary>A Watched write landed: numbers the re-read that follows it.</summary>
    public int WatchedLanded() => ++_watched;

    /// <summary>False when a later Watched write landed: its own re-read brings the state, this one's answer is old.</summary>
    public bool IsLatest(int landed) => landed == _watched;

    /// <summary>A page read, made again when a Watched write landed meanwhile: the answer may be from before it.</summary>
    public async Task<T> ReadAsync<T>(Func<Task<T>> read)
    {
        while (true)
        {
            var landed = _watched;
            var answer = await read();
            if (landed == _watched) return answer;
        }
    }
}
