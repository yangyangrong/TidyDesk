// 仅当 source.png 内容变化时才重新生成图标。
//
// 为什么需要这个：`tauri icon` 会原地重写 icons/ 下的 png/icns/ico，
// 而 src-tauri/build.rs 对这些文件声明了 rerun-if-changed。
// 结果是每次 `npm run dev` 都会把图标重写一遍 → mtime 变化 → cargo 认为
// bin crate 过期 → 重编 + 重新链接整个二进制（含推理库，几十秒起）。
// 这里用内容哈希做判断，图标没变就跳过，避免无谓的重编译。
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {createReadStream} from 'node:fs';
import {readFile, writeFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import path from 'node:path';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const source = path.join(root, 'src-tauri/icons/source.png');
const stamp = path.join(root, 'src-tauri/icons/.source-hash');

function sha256(file) {
  return new Promise((resolve, reject) => {
    const hash = createHash('sha256');
    createReadStream(file)
      .on('error', reject)
      .on('data', (chunk) => hash.update(chunk))
      .on('end', () => resolve(hash.digest('hex')));
  });
}

const current = await sha256(source);
let previous = '';
try {
  previous = (await readFile(stamp, 'utf8')).trim();
} catch {
  previous = '';
}

if (current === previous) {
  console.log('[icon] source.png 未变化，跳过图标生成');
  process.exit(0);
}

// Windows 下 node_modules/.bin/tauri 是 sh 脚本，spawnSync 无法直接执行（ENOENT）。
// 统一用当前 Node 跑 CLI 的 JS 入口，macOS / Windows 都可用。
const cli = path.join(root, 'node_modules/@tauri-apps/cli/tauri.js');
const res = spawnSync(process.execPath, [cli, 'icon', 'src-tauri/icons/source.png'], {
  cwd: root,
  stdio: 'inherit',
});
if (res.error) {
  console.error('[icon] 图标生成失败:', res.error.message);
  process.exit(1);
}
if (res.status !== 0) {
  console.error('[icon] 图标生成失败，退出码:', res.status);
  process.exit(res.status ?? 1);
}

await writeFile(stamp, current + '\n', 'utf8');
console.log('[icon] 已重新生成图标');
