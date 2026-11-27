using System.Text.Json;
using System.Text.Json.Nodes;
using GtaForge.RpfEngine.Commands;
using GtaForge.RpfEngine.Protocol;

namespace GtaForge.RpfEngine;

/// <summary>
/// Reads request lines and dispatches them to commands.
///
/// Requests are executed one at a time, in arrival order. RPF writes must be
/// sequential anyway (see the spec, section 10); concurrency inside a batch is the
/// command's own business.
/// </summary>
internal sealed class Dispatcher
{
    private readonly Dictionary<string, ICommand> _commands;
    private readonly ProtocolWriter _writer;
    private readonly TextWriter _log;

    public Dispatcher(IEnumerable<ICommand> commands, ProtocolWriter writer, TextWriter log)
    {
        _commands = commands.ToDictionary(c => c.Name, StringComparer.Ordinal);
        _writer = writer;
        _log = log;
    }

    public static IReadOnlyList<ICommand> DefaultCommands() =>
        [new PingCommand(), new VersionCommand(), new DebugProgressCommand()];

    /// <summary>Process lines until EOF on <paramref name="input"/>.</summary>
    public async Task RunAsync(TextReader input, CancellationToken cancellation)
    {
        while (!cancellation.IsCancellationRequested)
        {
            var line = await input.ReadLineAsync(cancellation);
            if (line is null)
            {
                break; // host closed stdin → exit cleanly
            }
            if (string.IsNullOrWhiteSpace(line))
            {
                continue;
            }
            await HandleLineAsync(line, cancellation);
        }
    }

    internal async Task HandleLineAsync(string line, CancellationToken cancellation)
    {
        Request? req;
        try
        {
            req = JsonSerializer.Deserialize<Request>(line, Json.Options);
        }
        catch (JsonException e)
        {
            await _log.WriteLineAsync($"bad request line: {e.Message}");
            TryReplyToMalformed(line, e.Message);
            return;
        }
        if (req is null || string.IsNullOrEmpty(req.Id) || string.IsNullOrEmpty(req.Cmd))
        {
            await _log.WriteLineAsync("request without id or cmd");
            if (!string.IsNullOrEmpty(req?.Id))
            {
                _writer.Error(req.Id, ErrorCodes.BadRequest, "missing cmd");
            }
            return;
        }

        if (!_commands.TryGetValue(req.Cmd, out var command))
        {
            _writer.Error(req.Id, ErrorCodes.UnknownCommand, $"unknown command: {req.Cmd}");
            return;
        }

        var ctx = new CommandContext(req.Id, req.Args ?? [], _writer, cancellation);
        try
        {
            var result = await command.ExecuteAsync(ctx);
            _writer.Ok(req.Id, result);
        }
        catch (EngineException e)
        {
            _writer.Error(req.Id, e.Code, e.Message);
        }
        catch (Exception e) when (e is not OperationCanceledException)
        {
            await _log.WriteLineAsync($"command {req.Cmd} failed: {e}");
            _writer.Error(req.Id, ErrorCodes.Internal, e.Message);
        }
    }

    /// <summary>If a broken line still carries a readable id, answer it so the caller doesn't hang.</summary>
    private void TryReplyToMalformed(string line, string reason)
    {
        try
        {
            if (JsonNode.Parse(line) is JsonObject obj && obj["id"]?.GetValue<string>() is { Length: > 0 } id)
            {
                _writer.Error(id, ErrorCodes.BadRequest, reason);
            }
        }
        catch (Exception e) when (e is JsonException or InvalidOperationException or FormatException)
        {
            // Not even JSON with an id — nothing to answer.
        }
    }
}
