# RpfEngine protocol (v1)

The desktop app (Rust, `gtaforge-core::engine`) talks to the C# sidecar
`RpfEngine.exe` over **stdin/stdout, one JSON object per line** (UTF-8, `\n`
terminated, no BOM). stderr is free-form diagnostic text; the host logs it under
the `rpf_engine` target and keeps the last lines for crash reports.

`PROTOCOL_VERSION` lives in `crates/gtaforge-core/src/engine/protocol.rs` and
`engine/RpfEngine/Protocol/Messages.cs` (`ProtocolInfo.Version`). Both must be
bumped together; `real_engine.rs` fails CI if they differ.

## Messages

Request (host → engine):

```json
{ "id": "r1", "cmd": "ping", "args": {} }
```

- `id`: opaque string chosen by the host, unique per in-flight request.
- `args`: object, optional (treated as `{}`).

Success response (engine → host):

```json
{ "id": "r1", "ok": true, "result": { ... } }
```

Error response:

```json
{ "id": "r1", "ok": false, "error": { "code": "E_UNKNOWN_COMMAND", "message": "..." } }
```

Progress event (zero or more, always before the final response of the same `id`):

```json
{ "id": "r7", "progress": 0.42, "message": "packing x64/vehicles.rpf" }
```

`progress` is a fraction in `0.0..=1.0` (the engine clamps it).

## Rules

- The engine processes requests **sequentially, in arrival order**. RPF writes
  have to be sequential anyway; batching happens inside a command (spec §10).
- Every request gets exactly one final response, unless the engine dies.
- A malformed line whose `id` can still be read gets an `E_BAD_REQUEST` answer;
  anything else unreadable is logged to stderr and ignored.
- The host ignores stdout lines that are not protocol messages (logged as a
  warning) and responses for unknown/expired ids.
- Nothing but protocol lines may be written to stdout. `Program.cs` redirects
  `Console.Out` to stderr so third-party libraries cannot corrupt the channel.
- EOF on stdin → the engine exits with code 0.

## Host behaviour (`EngineClient`)

| Situation | Result |
|---|---|
| No response and no progress for `timeout` (default 30 s) | `E_ENGINE_TIMEOUT`; the engine keeps running, a late answer is dropped |
| Progress events arriving | each event resets the idle timeout |
| Process exits / stdout closes | in-flight calls fail with `E_ENGINE_CRASHED` (detail = last stderr lines); next call respawns |
| More than `max_restarts` (3) crashes within `restart_window` (60 s) | `E_ENGINE_RESTART_LIMIT` until `restart()` is called |
| Exe missing | `E_ENGINE_SPAWN` |

The process is started with `CREATE_NO_WINDOW` and `kill_on_drop`; the app calls
`shutdown()` on exit.

## Error codes

| Code | Raised by | Meaning |
|---|---|---|
| `E_BAD_REQUEST` | engine | line not a valid request |
| `E_UNKNOWN_COMMAND` | engine | `cmd` not registered |
| `E_INVALID_ARGS` | engine | `args` missing / wrong type / out of range |
| `E_INTERNAL` | engine | unhandled exception (details on stderr) |
| `E_ENGINE_*` | host | see table above |

UI strings for codes live in `apps/desktop/src/i18n/locales/*.json` under `errors.*`.

## Commands

| Command | Args | Result | Since |
|---|---|---|---|
| `ping` | – | `{ pong, engineVersion, protocolVersion }` | M0 |
| `version` | – | `{ engineVersion, protocolVersion, runtime, rid }` | M0 |
| `debug.progress` | `{ steps: 1..10000, delayMs: 0..10000 }` | `{ steps }` + `steps` progress events | M0 |

Planned (spec §3.2): `init`, `rpf.list`, `rpf.extract`, `rpf.readText`,
`rpf.writeText`, `rpf.replaceFile`, `rpf.create`, `dlc.build`, `dlclist.add`,
`dlclist.remove`, `dlclist.list`. Each gets a row here when implemented.
