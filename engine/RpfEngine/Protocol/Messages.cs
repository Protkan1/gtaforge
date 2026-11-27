using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace GtaForge.RpfEngine.Protocol;

/// <summary>Protocol constants. Must match <c>PROTOCOL_VERSION</c> in gtaforge-core.</summary>
internal static class ProtocolInfo
{
    public const int Version = 1;
}

/// <summary>Incoming request line: <c>{ "id", "cmd", "args" }</c>.</summary>
internal sealed record Request(
    [property: JsonPropertyName("id")] string Id,
    [property: JsonPropertyName("cmd")] string Cmd,
    [property: JsonPropertyName("args")] JsonObject? Args);

internal sealed record ErrorBody(
    [property: JsonPropertyName("code")] string Code,
    [property: JsonPropertyName("message")] string Message);

/// <summary>Stable error codes. Rust maps these to i18n keys.</summary>
internal static class ErrorCodes
{
    public const string BadRequest = "E_BAD_REQUEST";
    public const string UnknownCommand = "E_UNKNOWN_COMMAND";
    public const string InvalidArgs = "E_INVALID_ARGS";
    public const string Internal = "E_INTERNAL";
}

/// <summary>Thrown by handlers to return a structured error instead of E_INTERNAL.</summary>
internal sealed class EngineException(string code, string message) : Exception(message)
{
    public string Code { get; } = code;
}

internal static class Json
{
    public static readonly JsonSerializerOptions Options = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        DefaultIgnoreCondition = JsonIgnoreCondition.Never,
        WriteIndented = false,
    };
}
