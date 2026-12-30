import { readFileSync } from "node:fs";
import { strict as assert } from "node:assert";
const read = (path) => readFileSync(new URL("../" + path, import.meta.url), "utf8");
const json = (path) => JSON.parse(read(path));
const { version } = json("package.json");
assert.match(version, /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/, "Use a stable X.Y.Z version");
const [major, minor, patch] = version.split(".").map(Number);
assert(major <= 255 && minor <= 255 && patch <= 65535, "Windows Installer version out of range");
const lock = json("package-lock.json");
const workspacePkg = read("Cargo.toml").split("[workspace.package]")[1]?.split(/^\[/m)[0];
const cargoLock = read("Cargo.lock");
const versionOf = (block) => block?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
const lockPkgVersion = (name) => {
  const re = new RegExp(`^name = "${name}"$`, "m");
  const block = cargoLock.split("[[package]]").find((b) => re.test(b));
  return versionOf(block);
};

for (const [file, value] of Object.entries({
  "package-lock.json": lock.version,
  "package-lock.json (root)": lock.packages[""].version,
  "src-tauri/tauri.conf.json": json("src-tauri/tauri.conf.json").version,
  "Cargo.toml [workspace.package]": versionOf(workspacePkg),
  "Cargo.lock (proxyswitch_core)": lockPkgVersion("proxyswitch_core"),
  "Cargo.lock (proxy_switch)": lockPkgVersion("proxy_switch"),
  "Cargo.lock (proxy_switch_lite)": lockPkgVersion("proxy_switch_lite"),
})) {
  assert.equal(value, version, file + " must match package.json " + version);
}
assert(read("CHANGELOG.md").split(/\r?\n/).some((line) => line.startsWith("## [" + version + "] ")), "Missing changelog version");
console.log("ProxySwitch " + version + ": manifests, workspace lock files and changelog agree.");
