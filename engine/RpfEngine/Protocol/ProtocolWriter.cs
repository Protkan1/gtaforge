using System.Text.Json;
using System.Text.Json.Nodes;

namespace GtaForge.RpfEngine.Protocol;

/// <summary>
/// Serialises protocol lines to the real stdout. Thread-safe: progress events and
/// responses may come from different tasks.
/// </summary>
internal sealed class ProtocolWriter(TextWriter output)
{
    private readonly Lock _gate = new();

    public void Ok(string id, object? result) =>
        Write(new JsonObject
        {
            ["id"] = id,
            ["ok"] = true,
            ["result"] = result is null ? null : JsonSerializer.SerializeToNode(result, Json.Options),
        });

    public void Error(string id, string code, string message) =>
        Write(new JsonObject
        {
            ["id"] = id,
            ["ok"] = false,
            ["error"] = new JsonObject { ["code"] = code, ["message"] = message },
        });

    public void Progress(string id, double progress, string? message) =>
        Write(new JsonObject
        {
            ["id"] = id,
            ["progress"] = Math.Clamp(progress, 0.0, 1.0),
            ["message"] = message,
        });

    private void Write(JsonObject line)
    {
        var text = line.ToJsonString(Json.Options);
        lock (_gate)
        {
            output.Write(text);
            output.Write('\n');
            output.Flush();
        }
    }
}
