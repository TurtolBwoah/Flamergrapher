import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { Profile } from './index.js';

test('encodes and the viewer reads it', async () => {
  const p = new Profile('js test', 'all steps');
  const n = p.addStack(['app', 'main.js'], 1_500_000_000);
  p.setDetail(n, 'node main.js');
  p.setCategory(p.child(n, 'fs'), 'io');
  p.span('sync', () => 1);
  await p.span('async', async () => 2);
  const bytes = p.toBytes();
  assert.deepEqual([...bytes.slice(0, 6)], [0x46, 0x4c, 0x4d, 0x47, 1, 0]);
  const cli = process.env.FLAMEGRAPHER;
  if (!cli) return;
  const d = mkdtempSync(join(tmpdir(), 'fg-'));
  await p.write(join(d, 't.flamegraph'));
  execFileSync(cli, ['convert', join(d, 't.flamegraph'), 'json', '-o', join(d, 't.json')]);
  const doc = JSON.parse(readFileSync(join(d, 't.json'), 'utf8'));
  assert.equal(doc.title, 'js test');
  assert.equal(doc.root.steps, 3);
});
