using System.Text;
using GtaForge.RpfEngine;
using GtaForge.RpfEngine.Protocol;

// stdout is reserved for protocol lines. Anything else that writes to Console.Out
// (including third-party libraries) is redirected to stderr, which the host logs.
var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
var protocolOut = new StreamWriter(Console.OpenStandardOutput(), utf8) { AutoFlush = false };
var log = new StreamWriter(Console.OpenStandardError(), utf8) { AutoFlush = true };
Console.SetOut(log);
Console.SetError(log);
var input = new StreamReader(Console.OpenStandardInput(), utf8);

using var cts = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) =>
{
    e.Cancel = true;
    cts.Cancel();
};

if (args.Contains("--version"))
{
    await log.WriteLineAsync($"RpfEngine {GtaForge.RpfEngine.Commands.EngineInfo.Version}");
    return 0;
}

var dispatcher = new Dispatcher(Dispatcher.DefaultCommands(), new ProtocolWriter(protocolOut), log);
await log.WriteLineAsync($"RpfEngine {GtaForge.RpfEngine.Commands.EngineInfo.Version} ready (protocol {ProtocolInfo.Version})");
try
{
    await dispatcher.RunAsync(input, cts.Token);
}
catch (OperationCanceledException)
{
    // Ctrl+C / host shutdown.
}
return 0;
