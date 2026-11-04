// Regressions for the checker's strict UTF-8 refusal.
//
// Every case starts from a stream the checker already accepts and changes only
// the bytes under test, so a refusal cannot come from a digest or schema fault
// that a corrupt byte happened to cause. The same stream runs again through
// several chunk partitions, because a sequence the reader splits across two
// reads is the one a whole-file decoder would never see.

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const LF = Buffer.from("\n");
const REFUSAL = "not valid UTF-8";
const HEAD_VALUE = Buffer.from('"indexedHead":"');
const FACT_VALUE = Buffer.from('"name":"');
const DIGEST_VALUE = Buffer.from('"payloadDigest":"sha256:');

export async function runUtf8Selftest({ schema, fail, checkStream, pinPath, cliPath }) {
  const pin = splitLines(readFileSync(pinPath));
  const header = pin[0];
  const trailer = pin[pin.length - 1];
  const counts = Object.keys(JSON.parse(trailer.toString("utf8")).counts);
  const facts = pin.slice(1, 3);

  const valid = rebuild(header, facts, counts);
  const unicode = rebuild(
    editLine(header, (value) => {
      value.provenance.index.generation = "é中😀";
    }),
    [
      editLine(facts[0], (value) => {
        value.name = "é中😀";
      }),
    ],
    counts,
  );

  let accepted = 0;
  let refused = 0;

  const accept = async (chunks, where) => {
    try {
      await checkStream("(memory)", schema, { chunks });
    } catch (error) {
      fail(`${where}: a well-formed stream was refused: ${error.message}`);
    }
    accepted += 1;
  };

  const refuse = async (chunks, where) => {
    try {
      await checkStream("(memory)", schema, { chunks });
    } catch (error) {
      if (!String(error.message).includes(REFUSAL)) {
        fail(`${where}: refused for the wrong reason: ${error.message}`);
      }
      refused += 1;
      return;
    }
    fail(`${where}: a malformed stream was accepted`);
  };

  const expect = async (chunks, reason, where) => {
    try {
      await checkStream("(memory)", schema, { chunks });
    } catch (error) {
      if (!String(error.message).includes(reason)) {
        fail(`${where}: refused for the wrong reason: ${error.message}`);
      }
      refused += 1;
      return;
    }
    fail(`${where}: was accepted and must be refused`);
  };

  // Controls first: the untouched stream and the split points are what make
  // every refusal below attributable to the bytes and not to the partition.
  await accept([valid], "the rebuilt pin");
  await accept(oneByteChunks(valid), "the pin in one-byte chunks");
  await accept(
    splitAt(valid, [1, Math.floor(valid.length / 3), Math.floor((2 * valid.length) / 3)]),
    "the pin across four chunks",
  );
  await accept(cyclicChunks(valid, [1, 2, 3, 5, 7]), "the pin across cycling chunk sizes");

  for (let index = 1; index < unicode.length; index += 1) {
    await accept(splitAt(unicode, [index]), `the unicode stream split at byte ${index}`);
  }

  await accept(
    [rebuild(header, [editLine(facts[0], (value) => { value.name = "a\uFFFDb"; })], counts)],
    "a literal replacement character in a fact",
  );
  await accept(
    [rebuild(header, [editLine(facts[0], (value) => { value.name = "a\uFEFFb"; })], counts)],
    "a zero-width no-break space inside a fact string",
  );

  await expect([Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), valid])], "is not JSON", "a leading byte order mark");
  await expect(
    [Buffer.concat([valid.subarray(0, valid.length - 1), Buffer.from("\r\n")])],
    "carriage return",
    "a CRLF line ending",
  );
  await expect([valid.subarray(0, valid.length - 1)], "does not end with a newline", "a stream with no final newline");

  const corruptHead = (byte) => {
    const copy = Buffer.from(valid);
    copy[copy.indexOf(HEAD_VALUE) + HEAD_VALUE.length] = byte;
    return copy;
  };
  const insertHead = (bytes) => {
    const at = valid.indexOf(HEAD_VALUE) + HEAD_VALUE.length;
    return Buffer.concat([valid.subarray(0, at), Buffer.from(bytes), valid.subarray(at)]);
  };
  const insertFact = (bytes) => {
    const at = valid.indexOf(FACT_VALUE) + FACT_VALUE.length;
    return Buffer.concat([valid.subarray(0, at), Buffer.from(bytes), valid.subarray(at)]);
  };
  const insertTrailer = (bytes) => {
    const at = valid.indexOf(DIGEST_VALUE) + DIGEST_VALUE.length;
    return Buffer.concat([valid.subarray(0, at), Buffer.from(bytes), valid.subarray(at)]);
  };

  // The header is outside the payload digest, so this corruption leaves the
  // trailer exactly as the valid stream wrote it.
  await refuse([corruptHead(0xff)], "a 0xff byte in the header value");
  await refuse([insertHead([0x80])], "an isolated continuation byte in the header");
  await refuse([insertFact([0x80])], "an isolated continuation byte in a fact");
  await refuse([insertTrailer([0x80])], "an isolated continuation byte in the trailer");
  await refuse([insertHead([0xe2, 0x28, 0xa1])], "a wrong continuation byte");
  await refuse([insertHead([0xc0, 0xaf])], "an overlong two-byte sequence");
  await refuse([insertHead([0xe0, 0x80, 0xaf])], "an overlong three-byte sequence");
  await refuse([insertHead([0xf0, 0x80, 0x80, 0xaf])], "an overlong four-byte sequence");
  await refuse([insertHead([0xed, 0xa0, 0x80])], "a surrogate code point");
  await refuse([insertHead([0xf4, 0x90, 0x80, 0x80])], "a value above the last code point");
  await refuse([insertHead([0xf5, 0x80, 0x80, 0x80])], "a lead byte of no encoding");
  await refuse([insertHead([0xc3])], "a truncated two-byte sequence in the stream");
  await refuse([insertFact([0xe2, 0x82])], "a truncated three-byte sequence in a fact");
  await refuse([insertTrailer([0xf0, 0x9f, 0x98])], "a truncated four-byte sequence in the trailer");
  await refuse([Buffer.concat([valid, Buffer.from([0xe2, 0x82])])], "a truncated sequence at the end of the stream");

  const splitSequence = insertHead([0xe2, 0x28, 0xa1]);
  const pivot = splitSequence.indexOf(HEAD_VALUE) + HEAD_VALUE.length;
  await refuse(splitAt(splitSequence, [pivot + 1, pivot + 2]), "a malformed sequence split across chunks");
  await refuse(
    splitAt(Buffer.concat([valid, Buffer.from([0xf0, 0x9f])]), [valid.length + 1]),
    "a truncated sequence split across chunks",
  );

  const scratch = mkdtempSync(join(tmpdir(), "fact-export-utf8-"));
  try {
    const headerPath = join(scratch, "header.ndjson");
    writeFileSync(headerPath, corruptHead(0xff));
    const head = cli(cliPath, headerPath);
    if (head.status !== 1) fail(`the cli exited ${head.status} on a corrupted header and expects 1`);
    if (!head.stderr.includes(REFUSAL)) fail(`the cli refused a corrupted header without the encoding reason: ${head.stderr}`);
    if (head.stdout.includes(": ok (")) fail("the cli printed a success summary for a refused file");

    const eofPath = join(scratch, "eof.ndjson");
    writeFileSync(eofPath, Buffer.concat([valid, Buffer.from([0xe2, 0x82])]));
    const eof = cli(cliPath, eofPath);
    if (eof.status !== 1) fail(`the cli exited ${eof.status} on a truncated tail and expects 1`);
    if (!eof.stderr.includes(REFUSAL)) fail(`the cli refused a truncated tail without the encoding reason: ${eof.stderr}`);

    const usage = cli(cliPath);
    if (usage.status !== 2) fail(`the cli exited ${usage.status} with no argument and expects 2`);
    if (!usage.stderr.startsWith("usage: ")) fail(`the cli answered no argument with ${usage.stderr}`);

    const good = cli(cliPath, pinPath);
    if (good.status !== 0) fail(`the cli exited ${good.status} on a pinned export and expects 0`);
    if (!good.stdout.includes(`${pinPath}: ok (`)) fail(`the cli accepted a pinned export without its summary: ${good.stdout}`);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }

  return { accepted, refused };
}

function cli(cliPath, ...args) {
  const result = spawnSync(process.execPath, [cliPath, ...args], { encoding: "utf8" });
  if (result.error) throw result.error;
  return result;
}

function splitLines(bytes) {
  const lines = [];
  let start = 0;
  for (let index = 0; index < bytes.length; index += 1) {
    if (bytes[index] !== 0x0a) continue;
    lines.push(Buffer.from(bytes.subarray(start, index)));
    start = index + 1;
  }
  if (start !== bytes.length) throw new Error("the pinned export does not end with a newline");
  return lines;
}

function editLine(line, edit) {
  const value = JSON.parse(line.toString("utf8"));
  edit(value);
  return Buffer.from(JSON.stringify(value));
}

// The trailer is recomputed from the fact bytes that follow it, so a changed
// fact stays a valid stream and only the encoding under test can refuse it.
function rebuild(header, facts, counts) {
  const digest = createHash("sha256");
  const tally = Object.fromEntries(counts.map((family) => [family, 0]));
  const lines = [header];
  for (const fact of facts) {
    digest.update(fact).update(LF);
    tally[JSON.parse(fact.toString("utf8")).family] += 1;
    lines.push(fact);
  }
  lines.push(
    Buffer.from(
      JSON.stringify({
        trailer: "devscout-facts",
        counts: tally,
        facts: facts.length,
        payloadDigest: `sha256:${digest.digest("hex")}`,
      }),
    ),
  );
  return Buffer.concat(lines.flatMap((line) => [line, LF]));
}

function splitAt(bytes, cuts) {
  const chunks = [];
  let start = 0;
  for (const cut of cuts) {
    chunks.push(bytes.subarray(start, cut));
    start = cut;
  }
  chunks.push(bytes.subarray(start));
  return chunks;
}

function oneByteChunks(bytes) {
  const chunks = [];
  for (let index = 0; index < bytes.length; index += 1) {
    chunks.push(bytes.subarray(index, index + 1));
  }
  return chunks;
}

function cyclicChunks(bytes, sizes) {
  const chunks = [];
  let start = 0;
  let index = 0;
  while (start < bytes.length) {
    const size = sizes[index % sizes.length];
    chunks.push(bytes.subarray(start, start + size));
    start += size;
    index += 1;
  }
  return chunks;
}
