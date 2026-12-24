namespace Bale.Core.Browse;

/// <summary>
/// When a library's Recommended rows are read again, and which answers they take. One read runs at a time. A card's change
/// is on screen before the server has it, so an answer from before it is dropped, and no read starts until it is through.
/// (Home has HomeFeedState, whose reads also follow the events socket.)
/// </summary>
public sealed class FeedReads
{
    private int _version;
    private int _changes;
    private bool _reading;
    private bool _wanted;

    private bool Due => _wanted && !_reading && _changes == 0;

    /// <summary>Starts a read, whose number the answer is checked with. Null: not now, and the read follows once it can.</summary>
    public int? Begin()
    {
        _wanted = _reading || _changes > 0;
        if (_wanted) return null;
        _reading = true;
        return _version;
    }

    /// <summary>The rows still are what this read's answer replaces.</summary>
    public bool Takes(int read) => _changes == 0 && read == _version;

    /// <summary>The read is over, however it ended.</summary>
    /// <returns>Whether to read again now.</returns>
    public bool End(int read)
    {
        _reading = false;
        _wanted |= read != _version;
        return Due;
    }

    /// <summary>A card's change shows, and the server is being told.</summary>
    public void BeginChange()
    {
        _changes++;
        _version++;
    }

    /// <summary>The server took the change or refused it.</summary>
    /// <param name="refresh">The change can move other cards: a watched episode brings up the next one.</param>
    /// <returns>Whether to read again now.</returns>
    public bool EndChange(bool refresh)
    {
        _changes--;
        _wanted |= refresh;
        return Due;
    }
}
