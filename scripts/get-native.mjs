import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../packages/rove-native/', import.meta.url));
const { version, files } = JSON.parse(readFileSync(join(root, 'prebuilt.json'), 'utf8'));
const platforms = process.argv.slice(2);

if (!platforms.length || platforms.some((p) => !Object.hasOwn(files, p))) {
  console.error(`Usage: npm run native <${Object.keys(files).join('|')}>`);
  process.exit(1);
}
for (const platform of platforms) {
  const name = `rove-core-${platform}.tar.gz`;
  const url = `https://github.com/triniwiz/rove/releases/download/core-v${version}/${name}`;
  console.log(`Downloading ${url}`);
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`${url}: ${response.status}`);
  }
  const data = Buffer.from(await response.arrayBuffer());
  if (createHash('sha256').update(data).digest('hex') !== files[platform]) {
    throw new Error(`${name} isn't the file this version of Rove expects.`);
  }
  const folder = mkdtempSync(join(tmpdir(), 'rove-'));
  try {
    writeFileSync(join(folder, name), data);
    execFileSync('tar', ['-xzf', name, '-C', root], { cwd: folder, stdio: 'inherit' });
  } finally {
    rmSync(folder, { recursive: true });
  }
  console.log(`Installed ${platform} ${version}`);
}
