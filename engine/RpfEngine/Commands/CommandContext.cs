using System.Text.Json;
using System.Text.Json.Nodes;
using GtaForge.RpfEngine.Protocol;

namespace GtaForge.RpfEngine.Commands;

/// <summary>Per-request context handed to a command handler.</summary>
internal sealed class CommandContext(string id, JsonObject args, ProtocolWriter writer, CancellationToken cancellation)
{
    public string Id { get; } = id;
    public JsonObject Args { get; } = args;
    public CancellationToken Cancellation { get; } = cancellation;

    /// <summary>Report progress in 0..1 for this request.</summary>
    public void Report(double progress, string? message = null) => writer.Progress(Id, progress, message);

    /// <summary>Deserialize <see cref="Args"/> into a typed record.</summary>
    public T ArgsAs<T>()
    {
        try
        {
            return Args.Deserialize<T>(Json.Options)
                ?? throw new EngineException(ErrorCodes.InvalidArgs, "arguments missing");
        }
        catch (JsonException e)
        {
            throw new EngineException(ErrorCodes.InvalidArgs, e.Message);
        }
    }
}

/// <summary>A protocol command. Return value becomes <c>result</c>.</summary>
internal interface ICommand
{
    string Name { get; }
    Task<object?> ExecuteAsync(CommandContext ctx);
}
