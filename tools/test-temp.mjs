import { AsyncLocalStorage } from "node:async_hooks";
import { accessSync, constants, mkdtempSync, opendirSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { isAbsolute, join } from "node:path";

const current = new AsyncLocalStorage();

function inputs() {
  try {
    const keep = process.env.DEVSCOUT_TEST_KEEP_FAILED ?? "0";
    if (keep !== "0" && keep !== "1") throw new Error("invalid retention value");
    const root = process.env.DEVSCOUT_TEST_TMP_ROOT ?? tmpdir();
    if (!root || !isAbsolute(root) || !statSync(root).isDirectory()) throw new Error("invalid temporary root");
    accessSync(root, constants.R_OK | constants.W_OK | constants.X_OK);
    const directory = opendirSync(root);
    try { directory.readSync(); } finally { directory.closeSync(); }
    return { root, keep: keep === "1" };
  } catch (error) {
    throw new Error(`test-temp-input-invalid: ${error.message}`);
  }
}

export function testTempDirectory() {
  const scope = current.getStore();
  if (!scope) throw new Error("temporary allocation requires a test scope");
  const path = mkdtempSync(join(scope.root, "ds-"));
  scope.paths.push(path);
  return path;
}

export async function withTestTemps(body) {
  const scope = { ...inputs(), paths: [] };
  let failed = false;
  try {
    return await current.run(scope, body);
  } catch (error) {
    failed = true;
    throw error;
  } finally {
    const errors = [];
    for (const path of scope.paths.reverse()) {
      if (failed && scope.keep) {
        process.stderr.write(`test-temp-retained: ${JSON.stringify(path)}\n`);
      } else {
        try { rmSync(path, { recursive: true }); }
        catch (error) { errors.push(`test-temp-cleanup-failed: ${path}: ${error.message}`); }
      }
    }
    if (errors.length) {
      if (failed) process.stderr.write(`${errors.join("\n")}\n`);
      else throw new Error(errors.join("\n"));
    }
  }
}
