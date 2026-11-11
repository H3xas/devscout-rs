import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const EDGE_CASES = [
  ["targeted", ["inherits", "uses-type", "call", "jsx-use", "dispatch"], { to: "Target", toFile: "target.cs" }],
  ["uses-member", ["uses-member"], { to: "Target", toFile: "target.cs", heuristic: false }],
  ["imports", ["imports"], { evidence: "declared", target: "Target" }],
  ["ambiguous", ["ambiguous"], { evidence: "ambiguous", origin: "call", raw: "Target", candidates: [], candidateCount: 0 }],
  ["ctor-di", ["ctor-di"], { iface: "IService", resolution: "plain" }],
  ["import", ["import"], { target: "Target", toFile: "target.cs" }],
  ["implements", ["implements", "overrides"], { to: "Target", toFile: "target.cs" }],
  ["bus-hop", ["bus-hop"], { evidence: "derived", message: "Message", to: "Target", toFile: "target.cs", hopEvidence: "declared" }],
];
const EXTRA_KEYS = ["extra", "constructor", "__proto__"];

export async function runDiagnosticSelftest({ schema, validate, closestFailure, checkStream, pinPath, cliPath }) {
  const pin = readFileSync(pinPath, "utf8").trimEnd().split("\n").map((line) => JSON.parse(line));
  const header = pin[0];
  const counts = Object.keys(pin.at(-1).counts);
  const edge = schema.$defs.edge;
  assert.equal(edge.oneOf.length, EDGE_CASES.length, "the edge matrix covers every branch");
  for (const [name, kinds] of EDGE_CASES) {
    const declaration = schema.$defs[`edge-${name}`].properties.kind;
    assert.deepEqual(declaration.enum ?? [declaration.const], kinds, `${name}: concrete kind coverage`);
  }

  const variants = [];
  for (const reverseRoot of [false, true]) {
    for (const reverseEdge of [false, true]) {
      const copy = structuredClone(schema);
      if (reverseRoot) copy.oneOf.reverse();
      if (reverseEdge) copy.$defs.edge.oneOf.reverse();
      variants.push(copy);
    }
  }
  for (const [name, kinds, fields] of EDGE_CASES) {
    for (const kind of kinds) {
      const value = { family: "edge", evidence: "exact", file: "source.cs", line: 1, kind, ...fields };
      const label = `${name}/${kind}`;
      for (const variant of variants) {
        assert.doesNotThrow(() => validate(value, variant, variant, label), `${label}: valid control`);
        for (const key of EXTRA_KEYS) {
          const malformed = withKey(value, key);
          assert.throws(
            () => validate(malformed, variant, variant, label),
            (error) => error.message.endsWith(`${label}: \`${key}\` is not a declared key`),
            `${label}: ${key} through both oneOf layers`,
          );
        }
        const missing = { ...value };
        delete missing.file;
        assert.throws(
          () => validate(missing, variant, variant, label),
          (error) => error.message.endsWith(`${label}: the required key \`file\` is missing`),
          `${label}: missing required field`,
        );
        assert.throws(
          () => validate({ ...value, file: 7 }, variant, variant, label),
          (error) => error.message.endsWith(`${label}.file: line is a number, expected string`),
          `${label}: invalid field type`,
        );
      }
      const valid = rebuild(header, [value], counts);
      assert.deepEqual(await checkStream("(memory)", schema, { chunks: [valid] }), {
        facts: 1,
        counts: Object.fromEntries(counts.map((family) => [family, family === "edge" ? 1 : 0])),
      }, `${label}: valid stream counts`);
      for (const key of EXTRA_KEYS) {
        await assert.rejects(
          checkStream("(memory)", schema, { chunks: [rebuild(header, [withKey(value, key)], counts)] }),
          (error) => error.message.endsWith(`line 2: \`${key}\` is not a declared key`),
          `${label}: ${key} in a digest-consistent stream`,
        );
      }
    }
  }
  selectionControls(schema, validate, closestFailure);
  cliControls({ schema, validate, pin, header, counts, cliPath });
}

function selectionControls(schema, validate, closestFailure) {
  const failures = schema.$defs.edge.oneOf.map((option) => ({ option, message: option.$ref }));
  const base = { family: "edge", evidence: "exact", file: "source.cs", line: 1, to: "Target", toFile: "target.cs" };
  for (const kind of [undefined, null, 7, {}, [], "unknown", "constructor", "__proto__", "bus"]) {
    const value = { ...base };
    if (kind !== undefined) value.kind = kind;
    assert.equal(closestFailure(value, failures, schema), "#/$defs/edge-targeted", `fallback kind ${JSON.stringify(kind)}`);
    assert.throws(() => validate(value, schema, schema, "fallback"), /matches 0 of the oneOf branches/);
  }
  const inherited = Object.assign(Object.create({ kind: "implements" }), base);
  assert.equal(closestFailure(inherited, failures, schema), "#/$defs/edge-targeted", "inherited kind supplies no match");
  const nonEdge = { ...base, family: "definition", kind: "implements" };
  assert.equal(closestFailure(nonEdge, failures, schema), "#/$defs/edge-targeted", "non-edge fallback is unchanged");
  const broad = { ...base, kind: "unknown", iface: "IService", resolution: "plain", args: [] };
  assert.equal(closestFailure(broad, failures, schema), "#/$defs/edge-ctor-di", "key overlap still wins without a kind match");
  assert.equal(
    closestFailure({ ...broad, kind: "implements" }, failures, schema),
    "#/$defs/edge-implements",
    "a unique kind match takes precedence over greater key overlap",
  );
  const first = { option: failures[0].option, message: "first" };
  const second = { option: failures[0].option, message: "second" };
  assert.equal(closestFailure(base, [first, second], schema), "first", "fallback ties preserve order");
  assert.equal(closestFailure(base, [second, first], schema), "second", "fallback ties track reordered alternatives");
  const implementsFailure = failures.find(({ message }) => message === "#/$defs/edge-implements");
  assert.equal(
    closestFailure({ ...base, kind: "implements" }, [first, implementsFailure, implementsFailure], schema),
    "first",
    "a non-unique kind match retains the narrower fallback",
  );
  assert.equal(closestFailure(base, [], schema), "", "no failed alternatives preserve the empty diagnostic");
  assert.throws(
    () => validate({ ...base, kind: "uses-member" }, schema, schema, "missing heuristic"),
    (error) => error.message.endsWith("missing heuristic: the required key `heuristic` is missing"),
    "a missing branch-specific field keeps the matching kind's error",
  );
  assert.throws(
    () => validate({ ...base, kind: "uses-member", heuristic: "invalid" }, schema, schema, "invalid heuristic"),
    (error) => error.message.endsWith("invalid heuristic.heuristic: line is a string, expected boolean"),
    "an invalid branch-specific field keeps the matching kind's error",
  );

  for (const name of ["edge-targeted", "edge-uses-member", "edge-implements"]) {
    const copy = structuredClone(schema);
    copy.$defs.diagnosticKind = copy.$defs[name].properties.kind;
    copy.$defs[name].properties.kind = { $ref: "#/$defs/diagnosticKind" };
    const kind = name === "edge-uses-member" ? "uses-member" : name === "edge-targeted" ? "dispatch" : "implements";
    const value = { ...base, kind };
    if (kind === "uses-member") value.heuristic = false;
    assert.doesNotThrow(() => validate(value, copy, copy, name));
    assert.throws(
      () => validate(withKey(value, "extra"), copy, copy, name),
      (error) => error.message.endsWith(`${name}: \`extra\` is not a declared key`),
      `${name}: a locally referenced const or enum kind`,
    );
  }
  const duplicate = structuredClone(schema);
  duplicate.$defs.edge.oneOf.push({ $ref: "#/$defs/edge-targeted" });
  assert.throws(
    () => validate({ ...base, kind: "call" }, duplicate.$defs.edge, duplicate, "duplicate"),
    /matches 2 of the oneOf branches/,
    "kind preference does not bypass the exactly-one-match rule",
  );
}

function cliControls({ schema, validate, pin, header, counts, cliPath }) {
  const scratch = mkdtempSync(join(tmpdir(), "fact-export-diagnostic-"));
  const run = (bytes, label) => {
    const home = mkdtempSync(join(scratch, "home-"));
    const path = join(home, "stream.ndjson");
    writeFileSync(path, bytes);
    const result = spawnSync(process.execPath, [cliPath, path], {
      encoding: "utf8",
      env: { ...process.env, HOME: home, SCOUT_REGISTRY: join(home, "repos.json"), SCOUT_CONTENT_DB: join(home, "content.db") },
    });
    if (result.error) throw result.error;
    assert.equal(result.signal, null, `${label}: no signal`);
    return { ...result, path };
  };
  const refusal = (bytes, reason, label) => {
    const result = run(bytes, label);
    assert.equal(result.status, 1, `${label}: refusal exit`);
    assert.equal(result.stdout, "", `${label}: empty stdout`);
    assert.match(result.stderr, /^[^\n]+\n$/, `${label}: one stderr line`);
    assert.ok(result.stderr.startsWith("line 2: the line matches 0 of the oneOf branches, and wants exactly one: "), `${label}: diagnostic wrapper`);
    assert.ok(result.stderr.includes(reason), `${label}: ${result.stderr}`);
  };
  try {
    const facts = pin.slice(1, -1);
    const index = facts.findIndex((fact) => fact.family === "edge" && fact.kind === "implements");
    assert.ok(index >= 0, "the original C# pin carries an implements edge");
    for (const key of EXTRA_KEYS) {
      const changed = facts.map((fact, at) => at === index ? withKey(fact, key) : fact);
      const result = run(rebuild(header, changed, counts), `pinned implements/${key}`);
      assert.equal(result.status, 1);
      assert.equal(result.stdout, "");
      assert.match(result.stderr, /^[^\n]+\n$/);
      assert.ok(result.stderr.startsWith(`line ${index + 2}: the line matches 0 of the oneOf branches, and wants exactly one: `));
      assert.ok(result.stderr.endsWith(`line ${index + 2}: \`${key}\` is not a declared key\n`), result.stderr);
    }
    const value = facts[index];
    const good = run(rebuild(header, [value], counts), "valid implements");
    assert.equal(good.status, 0);
    assert.equal(good.stderr, "");
    assert.equal(good.stdout, `${good.path}: ok (1 facts)\n`);
    for (const kind of [undefined, null, 7, "unknown"]) {
      const malformed = { ...value };
      if (kind === undefined) delete malformed.kind;
      else malformed.kind = kind;
      let expected;
      assert.throws(() => validate(malformed, schema, schema, "line 2"), (error) => {
        expected = error.message;
        return true;
      });
      refusal(rebuild(header, [malformed], counts), expected, `cli fallback ${JSON.stringify(kind)}`);
    }
    const invalidJson = run(Buffer.from(`${JSON.stringify(header)}\n{\n${JSON.stringify(pin.at(-1))}\n`), "unparseable fact");
    assert.equal(invalidJson.status, 1);
    assert.equal(invalidJson.stdout, "");
    assert.equal(invalidJson.stderr, "line 2: is not JSON\n");
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

function withKey(value, key) {
  return JSON.parse(JSON.stringify({ ...value, [key]: 7 }));
}

function rebuild(header, facts, families) {
  const payload = facts.map((fact) => `${JSON.stringify(fact)}\n`).join("");
  const counts = Object.fromEntries(families.map((family) => [family, 0]));
  for (const fact of facts) counts[fact.family] += 1;
  const trailer = {
    trailer: "devscout-facts",
    counts,
    facts: facts.length,
    payloadDigest: `sha256:${createHash("sha256").update(payload).digest("hex")}`,
  };
  return Buffer.from(`${JSON.stringify(header)}\n${payload}${JSON.stringify(trailer)}\n`);
}
