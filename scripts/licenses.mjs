import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

const { packages, resolve } = JSON.parse(
  execFileSync('cargo', ['metadata', '--format-version', '1', '--locked'], { maxBuffer: 1 << 28 }),
);
const byId = new Map(packages.map((p) => [p.id, p]));
const nodes = new Map(resolve.nodes.map((n) => [n.id, n]));
const used = new Set();
const visit = (id) => {
  if (used.has(id)) return;
  used.add(id);
  for (const { pkg, dep_kinds } of nodes.get(id).deps) {
    if (dep_kinds.some(({ kind }) => kind === null)) visit(pkg);
  }
};
packages.filter((p) => ['rove-napi', 'rove-bridge'].includes(p.name)).forEach((p) => visit(p.id));

const texts = new Map();
for (const id of used) {
  const p = byId.get(id);
  const dir = dirname(p.manifest_path);
  const files = p.source ? readdirSync(dir).filter((f) => /^(licen[cs]e|copying|copyright|notice|unlicense)/i.test(f)) : [];
  const vendored = p.manifest_path.includes('vendor') ? ['LICENSE'] : [];
  const text = [...files, ...vendored]
    .map((f) => { try { return readFileSync(join(dir, f), 'utf8').trim(); } catch { return ''; } })
    .filter(Boolean).join('\n\n');
  if (!p.source && !vendored.length) continue;
  const body = text || `License: ${p.license}\n${p.repository ?? ''}`;
  texts.set(body, [...(texts.get(body) ?? []), `${p.name} ${p.version} (${p.license})`]);
}
const out = [...texts].map(([body, names]) => `${names.sort().join('\n')}\n\n${body}\n`).join(`\n${'-'.repeat(80)}\n\n`);
writeFileSync(process.argv[2], `Rove's native library contains these packages.\n\n${out}`);
