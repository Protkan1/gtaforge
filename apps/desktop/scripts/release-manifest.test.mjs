// @vitest-environment node
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { checkSignature, manifest, newsOf } from "./release-manifest.mjs";

const b64 = (s) => Buffer.from(s).toString("base64");
const file = Buffer.from("installer");

/** A throw-away key made for this run only. */
function signer(id = "12345678") {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const raw = Buffer.from(publicKey.export({ format: "jwk" }).x, "base64url");
  const pubkey = b64(
    `untrusted comment: x\n${b64(Buffer.concat([Buffer.from(`Ed${id}`), raw]))}\n`,
  );
  const signature = (version) => {
    const s = sign(null, createHash("blake2b512").update(file).digest(), privateKey);
    const comment = `timestamp:1\tfile:a.exe\tversion:${version}`;
    const global = sign(null, Buffer.concat([s, Buffer.from(comment)]), privateKey);
    const line = b64(Buffer.concat([Buffer.from(`ED${id}`), s]));
    return b64(`untrusted comment: x\n${line}\ntrusted comment: ${comment}\n${b64(global)}\n`);
  };
  return { pubkey, signature };
}

it("accepts only the right key, file and version", () => {
  const a = signer();
  const sig = a.signature("1.2.3");
  expect(() => checkSignature(file, sig, a.pubkey, "1.2.3")).not.toThrow();
  expect(() => checkSignature(Buffer.from("other"), sig, a.pubkey, "1.2.3")).toThrow("file");
  expect(() => checkSignature(file, sig, a.pubkey, "1.2.4")).toThrow("version 1.2.4");
  expect(() => checkSignature(file, sig, signer("87654321").pubkey, "1.2.3")).toThrow(
    "another key",
  );
  expect(() => checkSignature(file, sig, signer().pubkey, "1.2.3")).toThrow("file");
  // A changed version in the comment breaks the second signature.
  const forged = b64(Buffer.from(sig, "base64").toString().replace("1.2.3", "9.9.9"));
  expect(() => checkSignature(file, forged, a.pubkey, "9.9.9")).toThrow("comment");
});

it("names the release's own address, for NSIS copies only", () => {
  const m = manifest("GTAForge_1.2.3_x64-setup.exe", "v1.2.3-test", "1.2.3", "sig\n", {
    tr: ["a"],
  });
  expect(m).toEqual({
    version: "1.2.3",
    news: { tr: ["a"] },
    platforms: {
      "windows-x86_64-nsis": {
        url: "https://github.com/Protkan1/gtaforge/releases/download/v1.2.3-test/GTAForge_1.2.3_x64-setup.exe",
        signature: "sig",
      },
    },
  });
});

it("has news in both languages for the version in the repo", () => {
  const read = (p) => JSON.parse(readFileSync(new URL(p, import.meta.url), "utf8"));
  const all = read("../../../data/whats-new.json");
  const { version } = read("../src-tauri/tauri.conf.json");
  expect(newsOf(all, version).tr.length).toBeGreaterThan(0);
  for (const bad of [undefined, { tr: ["a"] }, { tr: ["a"], en: ["x".repeat(201)] }]) {
    expect(() => newsOf({ 1: bad }, "1")).toThrow("whats-new");
  }
});
