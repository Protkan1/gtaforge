// Checks the signature of a built installer with the app's public key and
// writes the `latest.json` the updater reads (docs/updater.md).
//   node scripts/release-manifest.mjs <installer.exe> <tag> <out.json>
// Fails when the signature does not belong to the key, the file or the
// version, so a wrong signing key can never reach a release.
import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";
import { pathToFileURL } from "node:url";

const text = (base64) => Buffer.from(base64.trim(), "base64").toString("utf8");

/** Minisign: algorithm (2 bytes), key id (8), then the key or signature. */
function packet(line, length) {
  const b = Buffer.from(line ?? "", "base64");
  if (b.length !== length) throw new Error("unexpected minisign data");
  return {
    algorithm: b.toString("latin1", 0, 2),
    id: b.toString("hex", 2, 10),
    rest: b.subarray(10),
  };
}

/** Throws unless `signature` is a valid one of `file` for `version`. */
export function checkSignature(file, signature, pubkey, version) {
  const key = packet(text(pubkey).split(/\r?\n/)[1], 42);
  const [, line, comment = "", global = ""] = text(signature).split(/\r?\n/);
  const sig = packet(line, 74);
  if (key.id !== sig.id) throw new Error("signed with another key");
  if (sig.algorithm !== "ED") throw new Error("not a prehashed signature");
  const publicKey = createPublicKey({
    key: { kty: "OKP", crv: "Ed25519", x: key.rest.toString("base64url") },
    format: "jwk",
  });
  const hash = createHash("blake2b512").update(file).digest();
  if (!verify(null, hash, publicKey, sig.rest)) throw new Error("the file does not match");
  const trusted = comment.replace(/^trusted comment: /, "");
  const signed = Buffer.concat([sig.rest, Buffer.from(trusted)]);
  if (!verify(null, signed, publicKey, Buffer.from(global, "base64"))) {
    throw new Error("the signed comment does not match");
  }
  if (!trusted.split("\t").includes(`version:${version}`)) {
    throw new Error(`not signed for version ${version}`);
  }
}

/** Only NSIS copies update themselves: an MSI copy would get a second app. */
export function manifest(installer, tag, version, signature, news) {
  const url = `https://github.com/Protkan1/gtaforge/releases/download/${tag}/${installer}`;
  return {
    version,
    news,
    platforms: { "windows-x86_64-nsis": { url, signature: signature.trim() } },
  };
}

/** The update window's lines (`data/whats-new.json`); a release needs them. */
export function newsOf(all, version) {
  const news = all[version];
  for (const lang of ["tr", "en"]) {
    const lines = news?.[lang];
    // The app shows at most 6 lines of 200 characters (`app_update.rs`).
    if (!lines?.length || lines.length > 6 || lines.some((l) => l.length > 200)) {
      throw new Error(`data/whats-new.json: ${version} needs 1 to 6 short lines in ${lang}`);
    }
  }
  return news;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [installer, tag, out] = process.argv.slice(2);
  const config = (name) =>
    JSON.parse(readFileSync(new URL(`../src-tauri/${name}`, import.meta.url), "utf8"));
  const { version } = config("tauri.conf.json");
  const { pubkey } = config("tauri.release.conf.json").plugins.updater;
  if (tag !== `v${version}` && !tag.startsWith(`v${version}-`)) {
    throw new Error(`tag ${tag} is not version ${version}`);
  }
  const signature = readFileSync(`${installer}.sig`, "utf8");
  checkSignature(readFileSync(installer), signature, pubkey, version);
  const whatsNew = new URL("../../../data/whats-new.json", import.meta.url);
  const news = newsOf(JSON.parse(readFileSync(whatsNew, "utf8")), version);
  writeFileSync(
    out,
    `${JSON.stringify(manifest(basename(installer), tag, version, signature, news), null, 2)}\n`,
  );
  console.log(`signature ok: ${basename(installer)}, version ${version}`);
}
