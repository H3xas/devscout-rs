import {readFileSync, writeFileSync, mkdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {hash, read, requireThat} from './schema.mjs';

const root = fileURLToPath(new URL('.', import.meta.url));
const manifest = read(root + 'corpus/manifest.json');
const destinations = {
  'sources/binding_spec.ts': `angular/angular/${manifest.revisions.angular}/packages/compiler/test/render3/view/binding_spec.ts`,
  'sources/material-select.html': `angular/components/${manifest.revisions.material}/src/material/select/select.html`,
  'sources/zorro-select.ts': `NG-ZORRO/ng-zorro-antd/${manifest.revisions.zorro}/components/select/select.component.ts`,
  'LICENSES/material.txt': `angular/components/${manifest.revisions.material}/LICENSE`,
  'LICENSES/zorro.txt': `NG-ZORRO/ng-zorro-antd/${manifest.revisions.zorro}/LICENSE`,
};
const output = process.argv[2];
requireThat(output, 'supply a fresh acquisition destination; comparison never acquires');
mkdirSync(output, {recursive: false});
for (const source of manifest.sources) {
  const url = destinations[source.path];
  const bytes = url ? Buffer.from(await (await fetch('https://raw.githubusercontent.com/' + url)).arrayBuffer()) : readFileSync(source.path === 'LICENSES/angular.txt' ? root + 'node_modules/@angular/compiler/LICENSE' : root + 'corpus/' + source.path);
  requireThat(hash(bytes) === source.sha256, 'acquired source digest: ' + source.path);
  mkdirSync(output + '/' + source.path.split('/')[0], {recursive: true});
  writeFileSync(output + '/' + source.path, bytes);
}
console.log('PASS immutable acquisition hashes');
