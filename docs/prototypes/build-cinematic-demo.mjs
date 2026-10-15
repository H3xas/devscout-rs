import { readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const directory = dirname(fileURLToPath(import.meta.url));
const recording = JSON.parse(await readFile(join(directory, 'cinematic-run.json'), 'utf8'));
if (!recording.fixture_source_unchanged || recording.steps.some(step => !step.observation)) {
  throw new Error('The recording must be complete and preserve the fixture source.');
}
for (const step of recording.steps) {
  for (const call of step.calls) {
    if (call.status !== 'completed' || Date.parse(step.decision_recorded_at) > Date.parse(call.started_at)
      || Date.parse(call.finished_at) > Date.parse(step.observation_recorded_at)) {
      throw new Error(`Incomplete or out-of-order evidence in ${step.id}`);
    }
  }
}
let fragment = await readFile(join(directory, 'cinematic-demo.fragment.html'), 'utf8');
const data = JSON.stringify(recording).replaceAll('<', '\\u003c');
fragment = fragment.replace(/(<script id="sc-cinematic-run" type="application\/json">)[\s\S]*?(<\/script>)/,
  (_, start, end) => start + data + end);
if (!fragment.includes('"run_id":"' + recording.run_id + '"')) throw new Error('Recording slot missing');
await writeFile(join(directory, 'cinematic-demo.fragment.html'), fragment);
const wrapper = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="color-scheme" content="light dark"><meta name="description" content="A cinematic devscout 0.9.0 demonstration: a real guided agent recording turns a task into an evidence-backed change plan.">
<title>devscout 0.9.0 · From task to change</title>
<style>html{color-scheme:light dark}body{margin:0;padding:24px;background:light-dark(#eef3ef,#0b1210)}main{max-width:1180px;margin:auto}.cursor-interaction{cursor:pointer}button:focus-visible,select:focus-visible,summary:focus-visible,a:focus-visible{outline:3px solid light-dark(#29664e,#9bdbb8);outline-offset:3px}@media(max-width:620px){body{padding:8px}}</style>
</head><body><main>${fragment}</main><noscript>Enable JavaScript to explore the embedded recorded investigation. No network connection or API key is required.</noscript></body></html>
`;
await writeFile(join(directory, 'cinematic-demo.html'), wrapper);
console.log(`Built cinematic-demo.html from ${recording.run_id}: ${recording.steps.length} decisions, ${recording.steps.reduce((n, step) => n + step.calls.length, 0)} calls.`);
