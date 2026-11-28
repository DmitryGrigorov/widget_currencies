// Копирует результаты `tauri build` в папку ./release в корне проекта,
// чтобы готовый .exe и установщики лежали на виду.
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
// tauri запускает cargo из src-tauri, поэтому относительный CARGO_TARGET_DIR считается от неё.
const targetDir = process.env.CARGO_TARGET_DIR
  ? resolve(root, 'src-tauri', process.env.CARGO_TARGET_DIR)
  : join(root, 'src-tauri', 'target');
const releaseDir = join(targetDir, 'release');
const out = join(root, 'release');

const files = [
  [join(releaseDir, 'quotes-widget.exe'), 'QuotesWidget-portable.exe'],
];
for (const kind of ['nsis', 'msi']) {
  const dir = join(releaseDir, 'bundle', kind);
  if (!existsSync(dir)) continue;
  for (const name of readdirSync(dir)) {
    if (/\.(exe|msi)$/i.test(name)) files.push([join(dir, name), name]);
  }
}

const found = files.filter(([src]) => existsSync(src));
if (!found.length) {
  console.error(`Нет файлов сборки в ${releaseDir}. Сначала выполните: npm run app:build`);
  process.exit(1);
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
for (const [src, name] of found) {
  copyFileSync(src, join(out, name));
  const mb = (statSync(src).size / 1048576).toFixed(1);
  console.log(`  release/${name}  (${mb} МБ)`);
}
console.log(`Готово: ${out}`);
