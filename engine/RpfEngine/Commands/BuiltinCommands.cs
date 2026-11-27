using System.Reflection;
using GtaForge.RpfEngine.Protocol;

namespace GtaForge.RpfEngine.Commands;

internal static class EngineInfo
{
    public static string Version { get; } =
        typeof(EngineInfo).Assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion
            .Split('+')[0]
        ?? "0.0.0";
}

/// <summary><c>ping</c> → <c>{ pong, engineVersion, protocolVersion }</c>.</summary>
internal sealed class PingCommand : ICommand
{
    public string Name => "ping";

    public Task<object?> ExecuteAsync(CommandContext ctx) =>
        Task.FromResult<object?>(new PingResult(true, EngineInfo.Version, ProtocolInfo.Version));

    internal sealed record PingResult(bool Pong, string EngineVersion, int ProtocolVersion);
}

/// <summary><c>version</c> → engine, runtime and protocol details for the About screen.</summary>
internal sealed class VersionCommand : ICommand
{
    public string Name => "version";

    public Task<object?> ExecuteAsync(CommandContext ctx) =>
        Task.FromResult<object?>(new VersionResult(
            EngineInfo.Version,
            ProtocolInfo.Version,
            System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription,
            System.Runtime.InteropServices.RuntimeInformation.RuntimeIdentifier));

    internal sealed record VersionResult(string EngineVersion, int ProtocolVersion, string Runtime, string Rid);
}

/// <summary>
/// <c>debug.progress { steps, delayMs }</c> — emits progress events, then returns.
/// Exercises the progress path end to end; harmless in production.
/// </summary>
internal sealed class DebugProgressCommand : ICommand
{
    public string Name => "debug.progress";

    public async Task<object?> ExecuteAsync(CommandContext ctx)
    {
        var args = ctx.ArgsAs<Args>();
        if (args.Steps is < 1 or > 10_000)
        {
            throw new EngineException(ErrorCodes.InvalidArgs, "steps must be within 1..10000");
        }
        for (var i = 1; i <= args.Steps; i++)
        {
            await Task.Delay(TimeSpan.FromMilliseconds(Math.Clamp(args.DelayMs, 0, 10_000)), ctx.Cancellation);
            ctx.Report((double)i / args.Steps, $"step {i}/{args.Steps}");
        }
        return new Result(args.Steps);
    }

    internal sealed record Args(int Steps, int DelayMs);

    internal sealed record Result(int Steps);
}
