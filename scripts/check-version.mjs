import { readFileSync } from "node:fs";
import { strict as assert } from "node:assert";
const read = (path) => readFileSync(new URL("../" + path, import.meta.url), "utf8");
const json = (path) => JSON.parse(read(path));
const { version } = json("package.json");
assert.match(version, /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/, "Use a stable X.Y.Z version");
const [major, minor, patch] = version.split(".").map(Number);
assert(major <= 255 && minor <= 255 && patch <= 65535, "Windows Installer version out of range");
const lock = json("package-lock.json");
const cargo = read("src-tauri/Cargo.toml").split("[package]")[1]?.split(/^\[/m)[0];
const crate = read("src-tauri/Cargo.lock").split("[[package]]").find(block => /^name = "proxy_switch"$/m.test(block));
const versionOf = (block) => block?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
for (const [file, value] of Object.entries({
  "package-lock.json": lock.version,
  "package-lock.json (root)": lock.packages[""].version,
  "tauri.conf.json": json("src-tauri/tauri.conf.json").version,
  "Cargo.toml": versionOf(cargo),
  "Cargo.lock": versionOf(crate),
})) {
  assert.equal(value, version, file + " must match package.json " + version);
}
assert(read("CHANGELOG.md").split(/\r?\n/).some(line => line.startsWith("## [" + version + "] ")), "Missing changelog version");
console.log("ProxySwitch " + version + ": manifests, lock files and changelog agree.");
