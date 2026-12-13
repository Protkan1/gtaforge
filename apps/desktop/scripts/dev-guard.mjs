// Runs before `vite` in `npm run dev` (and so in `npx tauri dev`).
//
// A second Vite dev server rewrites node_modules/.vite/deps while it starts,
// and only then fails on the busy port (strictPort). The first server keeps
// serving the files it knew, which are gone now: the app window stays white
// until a hard reload. So refuse before Vite starts when port 1420 is taken,
// and clear Vite's own lock (which `--bypass-lock` ignores, see
// docs/dev-setup.md) only when nothing listens.
import { rmSync } from "node:fs";
import { connect } from "node:net";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const PORT = 1420;

function listening(host) {
  return new Promise((done) => {
    const s = connect({ host, port: PORT });
    s.setTimeout(1000);
    s.once("connect", () => {
      s.destroy();
      done(true);
    });
    s.once("timeout", () => {
      s.destroy();
      done(false);
    });
    s.once("error", () => {
      done(false);
    });
  });
}

const busy = (await listening("::1")) || (await listening("127.0.0.1"));
if (busy) {
  console.error(
    `[dev-guard] Port ${PORT} is in use: a GTAForge dev server already runs. ` +
      "Close that GTAForge window (and its terminal) first. Nothing was changed.",
  );
  process.exit(1);
}
const lock = join(dirname(fileURLToPath(import.meta.url)), "..", "node_modules", ".vite", "lock");
rmSync(lock, { recursive: true, force: true });
