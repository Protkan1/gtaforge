using System.Text.Json.Nodes;
using GtaForge.RpfEngine.Protocol;

namespace GtaForge.RpfEngine.Tests;

public sealed class DispatcherTests : IDisposable
{
    private readonly StringWriter _out = new();
    private readonly StringWriter _log = new();
    private readonly Dispatcher _dispatcher;

    public DispatcherTests()
    {
        _dispatcher = new Dispatcher(Dispatcher.DefaultCommands(), new ProtocolWriter(_out), _log);
    }

    public void Dispose()
    {
        _out.Dispose();
        _log.Dispose();
    }

    private List<JsonObject> Lines() =>
        _out.ToString()
            .Split('\n', StringSplitOptions.RemoveEmptyEntries)
            .Select(l => JsonNode.Parse(l)!.AsObject())
            .ToList();

    private async Task<List<JsonObject>> Run(params string[] lines)
    {
        await _dispatcher.RunAsync(new StringReader(string.Join('\n', lines)), TestContext.Current.CancellationToken);
        return Lines();
    }

    [Fact]
    public async Task Ping_ReturnsPongWithVersions()
    {
        var lines = await Run("""{"id":"r1","cmd":"ping","args":{}}""");

        var resp = Assert.Single(lines);
        Assert.Equal("r1", resp["id"]!.GetValue<string>());
        Assert.True(resp["ok"]!.GetValue<bool>());
        var result = resp["result"]!.AsObject();
        Assert.True(result["pong"]!.GetValue<bool>());
        Assert.Equal(ProtocolInfo.Version, result["protocolVersion"]!.GetValue<int>());
        Assert.False(string.IsNullOrEmpty(result["engineVersion"]!.GetValue<string>()));
    }

    [Fact]
    public async Task Ping_WithoutArgs_IsAccepted()
    {
        var lines = await Run("""{"id":"r1","cmd":"ping"}""");
        Assert.True(Assert.Single(lines)["ok"]!.GetValue<bool>());
    }

    [Fact]
    public async Task UnknownCommand_ReturnsStructuredError()
    {
        var lines = await Run("""{"id":"r2","cmd":"nope","args":{}}""");

        var resp = Assert.Single(lines);
        Assert.False(resp["ok"]!.GetValue<bool>());
        Assert.Equal(ErrorCodes.UnknownCommand, resp["error"]!["code"]!.GetValue<string>());
    }

    [Fact]
    public async Task Progress_EventsPrecedeResult_AndAreMonotonic()
    {
        var lines = await Run("""{"id":"p","cmd":"debug.progress","args":{"steps":4,"delayMs":0}}""");

        Assert.Equal(5, lines.Count);
        var fractions = lines.Take(4).Select(l => l["progress"]!.GetValue<double>()).ToList();
        Assert.Equal([0.25, 0.5, 0.75, 1.0], fractions);
        Assert.All(lines, l => Assert.Equal("p", l["id"]!.GetValue<string>()));
        Assert.True(lines[^1]["ok"]!.GetValue<bool>());
        Assert.Equal(4, lines[^1]["result"]!["steps"]!.GetValue<int>());
    }

    [Fact]
    public async Task InvalidArgs_ReturnInvalidArgsError()
    {
        var lines = await Run("""{"id":"x","cmd":"debug.progress","args":{"steps":0,"delayMs":0}}""");
        Assert.Equal(ErrorCodes.InvalidArgs, Assert.Single(lines)["error"]!["code"]!.GetValue<string>());
    }

    [Fact]
    public async Task WrongArgType_ReturnsInvalidArgsError()
    {
        var lines = await Run("""{"id":"x","cmd":"debug.progress","args":{"steps":"many"}}""");
        Assert.Equal(ErrorCodes.InvalidArgs, Assert.Single(lines)["error"]!["code"]!.GetValue<string>());
    }

    [Fact]
    public async Task MalformedLine_WithReadableId_IsAnswered()
    {
        // `args` must be an object; the id is still recoverable.
        var lines = await Run("""{"id":"m1","cmd":"ping","args":[1,2]}""");
        var resp = Assert.Single(lines);
        Assert.Equal("m1", resp["id"]!.GetValue<string>());
        Assert.Equal(ErrorCodes.BadRequest, resp["error"]!["code"]!.GetValue<string>());
    }

    [Fact]
    public async Task Garbage_IsLoggedAndSkipped_ThenNextRequestWorks()
    {
        var lines = await Run("not json at all", "", """{"id":"ok","cmd":"ping"}""");

        var resp = Assert.Single(lines);
        Assert.Equal("ok", resp["id"]!.GetValue<string>());
        Assert.Contains("bad request line", _log.ToString(), StringComparison.Ordinal);
    }

    [Fact]
    public async Task Requests_AreAnsweredInArrivalOrder()
    {
        var lines = await Run(
            """{"id":"a","cmd":"ping"}""",
            """{"id":"b","cmd":"version"}""",
            """{"id":"c","cmd":"ping"}""");

        Assert.Equal(["a", "b", "c"], lines.Select(l => l["id"]!.GetValue<string>()));
    }

    [Fact]
    public async Task EveryOutputLine_IsSingleLineJson()
    {
        await Run("""{"id":"v","cmd":"version"}""");
        var raw = _out.ToString();
        Assert.EndsWith("\n", raw, StringComparison.Ordinal);
        Assert.DoesNotContain("\r", raw, StringComparison.Ordinal);
        Assert.Single(raw.Split('\n', StringSplitOptions.RemoveEmptyEntries));
    }
}
