#!/usr/bin/env node
// The export contract's second reader: a dependency-free check that streams a
// pinned export line by line, validates every line against the committed JSON
// Schema, and recomputes the trailer's payload digest from the fact bytes.
//
// It exists because the Rust suite validates the same contract with the same
// code that produced it. A round trip through another language, reading the
// schema as a document rather than as a Rust type, is what makes "the schema
// describes the stream" a claim rather than a restatement.
//
// It holds one line at a time and hashes exact fact bytes as they arrive, so
// the largest export this repository knows how to produce costs no more memory
// than its longest line.

import { createHash } from "node:crypto";
import { createReadStream, readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { TextDecoder } from "node:util";

import { withTestTemps } from "../test-temp.mjs";
import { runUtf8Selftest } from "./utf8-selftest.mjs";
import { runDiagnosticSelftest } from "./diagnostic-selftest.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, "..", "..");
const SCHEMA_PATH = join(ROOT, "docs", "reference", "fact-export.schema.json");
const PIN_DIR = join(ROOT, "fixtures", "fact-export");
const NEGATIVE_DIR = join(HERE, "negative");

const FORMAT = "devscout-facts";

// One reason for every byte spelling that fails to decode. A replacement
// character in the text is not evidence of corruption: it can be a literal
// U+FFFD the exporter meant to publish, so the bytes decide, not the strings.
const UTF8_REFUSAL = "the stream is not valid UTF-8";

// Every keyword the schema may use. A schema that reaches for one outside this
// set is refused rather than partly applied: a check that silently ignored a
// constraint would pass everything it did not understand.
const SUPPORTED_KEYWORDS = new Set([
  "$schema",
  "$id",
  "$defs",
  "$ref",
  "title",
  "description",
  "type",
  "const",
  "enum",
  "required",
  "properties",
  "additionalProperties",
  "items",
  "oneOf",
  "pattern",
  "minimum",
]);

const FAMILIES = [
  "definition",
  "edge",
  "publish-site",
  "handler-registration",
  "di-registration",
  "unresolved-import",
  "test-file",
  "transport-address",
];

// One named defect per negative fixture, so the selftest asserts WHY a stream
// was refused rather than only that it was.
const NEGATIVES = {
  "undeclared-key.ndjson": "is not a declared key",
  "non-integer-line.ndjson": "line is a number",
  "malformed-line.ndjson": "is not JSON",
  "missing-trailer.ndjson": "the last line is not a trailer",
  "digest-mismatch.ndjson": "payloadDigest does not match the fact lines",
  "inherited-proto-key.ndjson": "`__proto__` is not a declared key",
  "inherited-constructor-key.ndjson": "`constructor` is not a declared key",
};

function fail(message) {
  throw new Error(message);
}

function assertSubset(node, where) {
  if (node === null || typeof node !== "object") return;
  if (Array.isArray(node)) {
    node.forEach((entry, index) => assertSubset(entry, `${where}[${index}]`));
    return;
  }
  for (const [key, value] of Object.entries(node)) {
    if (!SUPPORTED_KEYWORDS.has(key)) {
      fail(`${where}: the schema uses \`${key}\`, which is outside the supported subset`);
    }
    // `$defs` and `properties` map NAMES to schemas: the names are the
    // document's own vocabulary, and only their values are schemas.
    if (["$defs", "properties"].includes(key)) {
      for (const [name, sub] of Object.entries(value)) {
        assertSubset(sub, `${where}.${key}.${name}`);
      }
    }
    if (["items", "oneOf", "additionalProperties"].includes(key)) {
      assertSubset(value, `${where}.${key}`);
    }
  }
}

function typeMatches(value, type) {
  switch (type) {
    case "object":
      return value !== null && typeof value === "object" && !Array.isArray(value);
    case "array":
      return Array.isArray(value);
    case "string":
      return typeof value === "string";
    case "boolean":
      return typeof value === "boolean";
    case "null":
      return value === null;
    case "integer":
      return Number.isInteger(value);
    case "number":
      return typeof value === "number";
    default:
      return false;
  }
}

// A name from a line or a `$ref` is looked up only as the map's own key: read
// through the prototype, `constructor` or `__proto__` finds an object in every
// map and passes as a declared schema with no constraints.
function own(map, name) {
  return map !== undefined && Object.hasOwn(map, name) ? map[name] : undefined;
}

function validate(value, schema, root, where) {
  if (schema.$ref !== undefined) {
    const prefix = "#/$defs/";
    if (!schema.$ref.startsWith(prefix)) {
      fail(`${where}: \`${schema.$ref}\` is not a local $defs reference`);
    }
    const name = schema.$ref.slice(prefix.length);
    const target = own(root.$defs, name);
    if (target === undefined) fail(`${where}: \`${schema.$ref}\` names no definition`);
    return validate(value, target, root, where);
  }
  const shape = schema.type;
  const types = Array.isArray(shape) ? shape : shape === undefined ? [] : [shape];
  if (types.length && !types.some((type) => typeMatches(value, type))) {
    fail(`${where}: line is a ${Array.isArray(value) ? "array" : typeof value}, expected ${types.join(" or ")}`);
  }
  if (schema.const !== undefined && JSON.stringify(value) !== JSON.stringify(schema.const)) {
    fail(`${where}: expected the constant ${JSON.stringify(schema.const)}`);
  }
  if (schema.enum !== undefined && !schema.enum.some((allowed) => JSON.stringify(allowed) === JSON.stringify(value))) {
    fail(`${where}: ${JSON.stringify(value)} is not one of the enumerated values`);
  }
  if (schema.minimum !== undefined && typeof value === "number" && value < schema.minimum) {
    fail(`${where}: ${value} is below the minimum ${schema.minimum}`);
  }
  if (schema.pattern !== undefined) {
    if (typeof value !== "string") fail(`${where}: a pattern applies to a string`);
    if (!new RegExp(schema.pattern).test(value)) {
      fail(`${where}: ${value} does not match ${schema.pattern}`);
    }
  }
  if (schema.required !== undefined) {
    for (const name of schema.required) {
      if (!Object.hasOwn(value, name)) fail(`${where}: the required key \`${name}\` is missing`);
    }
  }
  if (schema.properties !== undefined) {
    for (const [name, sub] of Object.entries(value)) {
      const property = own(schema.properties, name);
      if (property !== undefined) {
        validate(sub, property, root, `${where}.${name}`);
      } else if (schema.additionalProperties === false) {
        fail(`${where}: \`${name}\` is not a declared key`);
      }
    }
  }
  if (schema.items !== undefined) {
    value.forEach((item, index) => validate(item, schema.items, root, `${where}[${index}]`));
  }
  if (schema.oneOf !== undefined) {
    const failures = [];
    let matched = 0;
    for (const option of schema.oneOf) {
      try {
        validate(value, option, root, where);
        matched += 1;
      } catch (error) {
        failures.push({ option, message: String(error.message) });
      }
    }
    if (matched !== 1) {
      fail(
        `${where}: the line matches ${matched} of the oneOf branches, and wants exactly one: ${closestFailure(value, failures, root)}`,
      );
    }
  }
}

// An edge's declared kind identifies its branch even when its other keys fit
// a narrower alternative. Preserve that error through enclosing oneOf layers.
function closestFailure(value, failures, root) {
  if (value !== null && typeof value === "object"
      && own(value, "family") === "edge" && typeof own(value, "kind") === "string") {
    let matches = 0;
    let matchingMessage = "";
    for (const { option, message } of failures) {
      const count = matchingEdgeKinds(option, value.kind, root);
      matches += count;
      if (count === 1) matchingMessage = message;
    }
    if (matches === 1) return matchingMessage;
  }
  let best = "";
  let bestScore = -1;
  let bestDeclared = Number.POSITIVE_INFINITY;
  const keys = value !== null && typeof value === "object" ? Object.keys(value) : [];
  for (const { option, message } of failures) {
    const declared = declaredKeys(option, root);
    const score = keys.filter((key) => declared.has(key)).length;
    // Ties go to the narrower branch: a branch declaring every key of every
    // family is not a better fit than one declaring exactly this line's keys.
    if (score > bestScore || (score === bestScore && declared.size < bestDeclared)) {
      bestScore = score;
      bestDeclared = declared.size;
      best = message;
    }
  }
  return best;
}

function localSchema(schema, root) {
  if (schema === null || typeof schema !== "object") return {};
  const ref = own(schema, "$ref");
  if (ref === undefined) return schema;
  const prefix = "#/$defs/";
  if (typeof ref !== "string" || !ref.startsWith(prefix)) return {};
  return localSchema(own(own(root, "$defs"), ref.slice(prefix.length)), root);
}

function declaresValue(schema, value, root) {
  const declaration = localSchema(schema, root);
  if (own(declaration, "const") === value) return true;
  const values = own(declaration, "enum");
  return Array.isArray(values) && values.includes(value);
}

function matchingEdgeKinds(schema, kind, root) {
  const declaration = localSchema(schema, root);
  const properties = own(declaration, "properties");
  let matches = declaresValue(own(properties, "family"), "edge", root)
    && declaresValue(own(properties, "kind"), kind, root) ? 1 : 0;
  for (const option of own(declaration, "oneOf") ?? []) {
    matches += matchingEdgeKinds(option, kind, root);
  }
  return matches;
}

function declaredKeys(schema, root) {
  if (schema.$ref !== undefined) {
    const name = schema.$ref.slice("#/$defs/".length);
    return declaredKeys(own(root.$defs, name) ?? {}, root);
  }
  const keys = new Set(Object.keys(schema.properties ?? {}));
  for (const option of schema.oneOf ?? []) {
    for (const key of declaredKeys(option, root)) keys.add(key);
  }
  return keys;
}

function parseLine(line, where) {
  try {
    return JSON.parse(line);
  } catch {
    fail(`${where}: is not JSON`);
  }
}

async function checkStream(path, schema, options = {}) {
  const hash = createHash("sha256");
  const counts = Object.fromEntries(FAMILIES.map((family) => [family, 0]));
  let header = null;
  let deferred = null;
  let facts = 0;
  let lines = 0;
  let sawCarriageReturn = false;
  let pending = "";

  const flushFact = (line, where) => {
    const value = parseLine(line, where);
    validate(value, schema, schema, where);
    if (!FAMILIES.includes(value.family)) fail(`${where}: \`${value.family}\` is not a family`);
    counts[value.family] += 1;
    facts += 1;
    // The digest covers the fact lines' exact bytes, each with its newline.
    // Strict decoding is byte-exact, so encoding the line again returns the
    // bytes that arrived, with no normalization.
    hash.update(`${line}\n`, "utf8");
  };

  const accept = (line, where) => {
    if (header === null) {
      header = parseLine(line, where);
      validate(header, schema, schema, where);
      if (header.format !== FORMAT) fail(`${where}: the header is not a \`${FORMAT}\` header`);
      return;
    }
    if (deferred !== null) flushFact(deferred.line, deferred.where);
    deferred = { line, where };
  };

  const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  const decodeChunk = (chunk) => {
    try {
      return decoder.decode(chunk, { stream: true });
    } catch {
      fail(UTF8_REFUSAL);
    }
  };
  // The flush is what refuses a sequence the stream ends in the middle of: it
  // is the decoder alone that holds those bytes, so nothing else can report them.
  const flushDecoder = () => {
    try {
      return decoder.decode();
    } catch {
      fail(UTF8_REFUSAL);
    }
  };

  const stream = options.chunks ?? createReadStream(path);
  for await (const chunk of stream) {
    const text = decodeChunk(chunk);
    if (text.includes("\r")) sawCarriageReturn = true;
    pending += text;
    let index = pending.indexOf("\n");
    while (index >= 0) {
      const line = pending.slice(0, index);
      pending = pending.slice(index + 1);
      lines += 1;
      accept(line, `line ${lines}`);
      index = pending.indexOf("\n");
    }
  }
  pending += flushDecoder();
  if (sawCarriageReturn) fail("the stream carries a carriage return");
  if (pending.length) fail("the stream does not end with a newline");
  if (header === null) fail("the stream has no header");
  if (deferred === null) fail("the stream does not end with a trailer");
  if (lines < 2) fail("the stream has no trailer line");

  const trailer = parseLine(deferred.line, deferred.where);
  validate(trailer, schema, schema, deferred.where);
  if (trailer.trailer !== FORMAT) fail(`${deferred.where}: the last line is not a trailer`);
  if (trailer.facts !== facts) {
    fail(`the trailer counts ${trailer.facts} facts and the stream carries ${facts}`);
  }
  for (const family of FAMILIES) {
    if (trailer.counts[family] !== counts[family]) {
      fail(`the trailer counts ${trailer.counts[family]} ${family} lines and the stream carries ${counts[family]}`);
    }
  }
  const digest = `sha256:${hash.digest("hex")}`;
  if (trailer.payloadDigest !== digest) {
    fail(`the trailer's payloadDigest does not match the fact lines: ${trailer.payloadDigest} against ${digest}`);
  }
  return { facts, counts };
}

function checkFile(path, schema, options) {
  return checkStream(path, schema, options);
}

// The pins are the acceptance control: a reader change that quietly stops
// counting a family would still validate every line and still match the
// trailer it produced itself.
const PIN_COUNTS = {
  "csharp.ndjson": 86,
  "rust.ndjson": 24,
  "transport.ndjson": 35,
  "typescript.ndjson": 19,
};

// A fixture directory and its table must name the same files: a file with no
// entry is never read, and an entry with no file is a pin that left without
// the reader seeing it.
function tableMismatches(names, table, label) {
  const files = new Set(names);
  const entries = new Set(Object.keys(table));
  const mismatches = [];
  for (const name of files) {
    if (!entries.has(name)) mismatches.push([name, `${name} has no entry in ${label}`]);
  }
  for (const name of entries) {
    if (!files.has(name)) mismatches.push([name, `${name} is in ${label} and is not on disk`]);
  }
  return mismatches
    .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0))
    .map(([, message]) => message);
}

function assertTable(names, table, label) {
  const mismatches = tableMismatches(names, table, label);
  if (mismatches.length) fail(mismatches.join("\n"));
}

async function selftest(schema) {
  tableSelftest();
  const pins = readdirSync(PIN_DIR)
    .filter((name) => name.endsWith(".ndjson"))
    .sort();
  assertTable(pins, PIN_COUNTS, "PIN_COUNTS");
  for (const name of pins) {
    const summary = await checkFile(join(PIN_DIR, name), schema);
    const expected = PIN_COUNTS[name];
    if (expected !== undefined && summary.facts !== expected) {
      fail(`${name}: carries ${summary.facts} facts and the pin records ${expected}`);
    }
    process.stdout.write(`${name}: ok (${summary.facts} facts)\n`);
  }
  let refused = 0;
  const negatives = readdirSync(NEGATIVE_DIR)
    .filter((name) => name.endsWith(".ndjson"))
    .sort();
  assertTable(negatives, NEGATIVES, "NEGATIVES");
  for (const [name, reason] of Object.entries(NEGATIVES)) {
    const path = join(NEGATIVE_DIR, name);
    try {
      await checkFile(path, schema);
    } catch (error) {
      if (!String(error.message).includes(reason)) {
        fail(`${name}: refused for the wrong reason: ${error.message}`);
      }
      refused += 1;
      continue;
    }
    fail(`${name}: was accepted and must be refused`);
  }
  process.stdout.write(`negatives: ${refused} refused, each for its own reason\n`);
  const utf8 = await runUtf8Selftest({
    schema,
    fail,
    checkStream,
    pinPath: join(PIN_DIR, pins[0]),
    cliPath: fileURLToPath(import.meta.url),
  });
  process.stdout.write(`utf8: ${utf8.refused} malformed and ${utf8.accepted} well-formed streams checked\n`);
  inheritedNameSelftest(schema, readFileSync(join(PIN_DIR, pins[0]), "utf8"));
  await runDiagnosticSelftest({
    schema,
    validate,
    closestFailure,
    checkStream,
    pinPath: join(PIN_DIR, "csharp.ndjson"),
    cliPath: fileURLToPath(import.meta.url),
  });
}

// Every name the running Node puts on `Object.prototype`, not a fixed list: a
// name a later runtime adds is exactly the one a hand-written list would miss.
function inheritedNames() {
  return Object.getOwnPropertyNames(Object.prototype).sort();
}

function expectRefusal(check, expected, label) {
  try {
    check();
  } catch (error) {
    if (!String(error.message).includes(expected)) {
      fail(`${label}: refused for the wrong reason: ${error.message}`);
    }
    return;
  }
  fail(`${label}: was accepted and must be refused`);
}

// Each half of the comparison is proved by a name only it can refuse, and a
// prototype name proves the table is read by its own keys.
function tableSelftest() {
  for (const label of ["PIN_COUNTS", "NEGATIVES"]) {
    const table = { "alpha.ndjson": 1, "beta.ndjson": 2, "gamma.ndjson": 3 };
    const cases = [
      {
        names: ["alpha.ndjson", "beta.ndjson", "gamma.ndjson", "extra.ndjson"],
        expected: [`extra.ndjson has no entry in ${label}`],
      },
      {
        names: ["alpha.ndjson", "beta.ndjson"],
        expected: [`gamma.ndjson is in ${label} and is not on disk`],
      },
      {
        names: ["alpha.ndjson", "beta.ndjson", "delta.ndjson"],
        expected: [
          `delta.ndjson has no entry in ${label}`,
          `gamma.ndjson is in ${label} and is not on disk`,
        ],
      },
      {
        names: ["zulu.ndjson", "alpha.ndjson", "yankee.ndjson", "beta.ndjson"],
        expected: [
          `gamma.ndjson is in ${label} and is not on disk`,
          `yankee.ndjson has no entry in ${label}`,
          `zulu.ndjson has no entry in ${label}`,
        ],
      },
      {
        names: ["constructor", "alpha.ndjson", "beta.ndjson", "gamma.ndjson"],
        expected: [`constructor has no entry in ${label}`],
      },
      {
        names: ["alpha.ndjson", "beta.ndjson", "gamma.ndjson"],
        expected: [],
      },
    ];
    for (const { names, expected } of cases) {
      const actual = tableMismatches(names, table, label);
      const same = actual.length === expected.length
        && actual.every((message, index) => message === expected[index]);
      if (!same) {
        fail(`table comparison ${label}: expected ${JSON.stringify(expected)} and got ${JSON.stringify(actual)}`);
      }
    }
  }
}

// A plain assignment of `__proto__` sets the prototype instead of adding a
// key, so the key is defined and the line re-read from its JSON text, as a
// stream line would arrive.
function withKey(line, path, name) {
  const value = JSON.parse(line);
  const target = path.reduce((node, key) => node[key], value);
  Object.defineProperty(target, name, { value: 7, enumerable: true, writable: true, configurable: true });
  return parseLine(JSON.stringify(value), "selftest");
}

function inheritedNameSelftest(schema, pinned) {
  const lines = pinned.trimEnd().split("\n");
  const last = lines.length;
  const positions = [
    { label: "header", number: 1, path: [] },
    { label: "header provenance", number: 1, path: ["provenance"] },
    { label: "fact line", number: 2, path: [] },
    { label: "trailer", number: last, path: [] },
    { label: "trailer counts", number: last, path: ["counts"] },
  ];
  const names = inheritedNames();
  let refused = 0;
  for (const name of [...names, "extra"]) {
    for (const { label, number, path } of positions) {
      const where = `line ${number}`;
      const value = withKey(lines[number - 1], path, name);
      expectRefusal(
        () => validate(value, schema, schema, where),
        `${[where, ...path].join(".")}: \`${name}\` is not a declared key`,
        `\`${name}\` in the ${label}`,
      );
      if (name !== "extra") refused += 1;
    }
  }
  process.stdout.write(
    `inherited names: ${refused} refused (${names.length} names at ${positions.length} positions), each as an undeclared key\n`,
  );

  const header = JSON.parse(lines[0]);
  for (const name of names) {
    const copy = structuredClone(schema);
    copy.$defs.header.properties.provenance = { $ref: `#/$defs/${name}` };
    expectRefusal(
      () => validate(header, copy, copy, "line 1"),
      `\`#/$defs/${name}\` names no definition`,
      `\`#/$defs/${name}\` as the header provenance`,
    );
  }
  process.stdout.write(`inherited $ref names: ${names.length} refused, each as naming no definition\n`);
}

async function main(argv) {
  const schema = JSON.parse(readFileSync(SCHEMA_PATH, "utf8"));
  assertSubset(schema, "schema");
  if (argv.includes("--selftest")) {
    await withTestTemps(() => selftest(schema));
    return 0;
  }
  if (!argv.length) {
    process.stderr.write("usage: node tools/fact-export/check.mjs <export.ndjson> ... | --selftest\n");
    return 2;
  }
  for (const path of argv) {
    const summary = await checkFile(path, schema);
    process.stdout.write(`${path}: ok (${summary.facts} facts)\n`);
  }
  return 0;
}

main(process.argv.slice(2)).then(
  (code) => {
    process.exitCode = code;
  },
  (error) => {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 1;
  },
);
