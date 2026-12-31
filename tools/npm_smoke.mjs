// Package-level Node smoke test: pack the npm directory, install the tarball into a temporary
// project and run tools/npm_smoke_test.mjs + tools/npm_smoke_cjs.cjs against it.
//
// Usage: node tools/npm_smoke.mjs [dist/npm] [--keep]

import { spawnSync } from 'node:child_process';
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const packageDir = resolve(process.argv[2] && !process.argv[2].startsWith('--') ? process.argv[2] : join(here, '..', 'dist', 'npm'));
const keep = process.argv.includes('--keep');
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
const useShell = process.platform === 'win32';

function run(cmd, args, cwd, { capture = false } = {}) {
  const result = spawnSync(cmd, args, {
    cwd,
    encoding: 'utf8',
    shell: useShell,
    stdio: capture ? ['ignore', 'pipe', 'pipe'] : 'inherit',
  });
  if (result.error) {
    throw new Error(`failed to run ${cmd} ${args.join(' ')}: ${result.error.message}`);
  }
  if (result.status !== 0) {
    const detail = capture ? `\n--- stdout ---\n${result.stdout}\n--- stderr ---\n${result.stderr}` : '';
    throw new Error(`command failed (${result.status}): ${cmd} ${args.join(' ')}${detail}`);
  }
  return result;
}

const work = mkdtempSync(join(tmpdir(), 'symbolgen-npm-smoke-'));
let failed = false;
try {
  const packResult = run(npm, ['pack', packageDir, '--pack-destination', work, '--json'], work, { capture: true });
  let tgzName = null;
  try {
    const parsed = JSON.parse(packResult.stdout);
    if (Array.isArray(parsed) && parsed[0] && parsed[0].filename) tgzName = parsed[0].filename;
  } catch (e) {
    // fall back to directory scan below
  }
  if (!tgzName) {
    const found = readdirSync(work).find((name) => name.endsWith('.tgz'));
    if (!found) throw new Error(`npm pack produced no tarball in ${work}: ${packResult.stdout}`);
    tgzName = found;
  }
  const tgzPath = join(work, tgzName);
  console.log(`packed ${tgzName}`);

  const appDir = join(work, 'app');
  mkdirSync(appDir, { recursive: true });
  writeFileSync(
    join(appDir, 'package.json'),
    JSON.stringify({ name: 'symbolgen-npm-smoke', private: true, type: 'module' }, null, 2) + '\n',
  );
  run(npm, ['install', '--no-audit', '--no-fund', '--ignore-scripts', '--no-package-lock', tgzPath], appDir, { capture: true });

  copyFileSync(join(here, 'npm_smoke_test.mjs'), join(appDir, 'test.mjs'));
  copyFileSync(join(here, 'npm_smoke_cjs.cjs'), join(appDir, 'test.cjs'));

  run(process.execPath, ['test.mjs'], appDir);
  run(process.execPath, ['test.cjs'], appDir);
  console.log(`npm package smoke OK: ${packageDir}`);
} catch (e) {
  failed = true;
  console.error(e && e.stack ? e.stack : e);
  process.exitCode = 1;
} finally {
  if (keep) {
    console.log(`kept temporary directory: ${work}`);
  } else {
    rmSync(work, { recursive: true, force: true });
  }
}
if (failed) process.exit(1);
