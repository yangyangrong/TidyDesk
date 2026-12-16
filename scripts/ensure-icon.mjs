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

/**
 * 启动前清掉占用 1420 端口的残留 Vite 进程。
 *
 * tauri.conf.json 的 devUrl 固定为 http://localhost:1420，而 vite.config.ts 设了
 * strictPort: true —— 端口被占就直接报错退出，不会自动换端口。上一次 dev server
 * 若是被 Ctrl+C / 关窗口中断，npm→sh→node 子进程链经常回收不干净，留下一个仍在
 * 监听 1420 的孤儿进程，下次启动必然撞车。
 *
 * 放在 predev（npm run dev 的必经钩子）里：双击启动脚本、终端手敲 npm run dev
 * 都会先走这里。务必放在下面图标哈希的 process.exit(0) 之前，否则跳过图标生成时
 * 这段清理也一起被跳过了。
 */
async function clearStaleDevServer() {
  const port = 1420;
  const pids = new Set();

  if (process.platform === 'win32') {
    const out = spawnSync('netstat', ['-ano', '-p', 'TCP'], {encoding: 'utf8', windowsHide: true}).stdout || '';
    for (const line of out.split(/\r?\n/)) {
      const m = line.match(new RegExp(`:${port}\\s+.*?\\s+LISTENING\\s+(\\d+)`));
      if (m) pids.add(m[1]);
    }
  } else {
    const out = spawnSync('lsof', [`-tiTCP:${port}`, '-sTCP:LISTEN'], {encoding: 'utf8'}).stdout || '';
    for (const pid of out.trim().split(/\s+/)) {
      if (/^\d+$/.test(pid)) pids.add(pid);
    }
  }

  if (!pids.size) return;
  console.log(`[dev] 清理占用端口 ${port} 的残留进程: ${[...pids].join(', ')}`);
  for (const pid of pids) {
    try { process.kill(Number(pid), 'SIGTERM'); } catch { /* 已退出 */ }
  }
  // 给 Vite 一点优雅退出的时间，仍存活则强制结束
  await new Promise(resolve => setTimeout(resolve, 300));
  for (const pid of pids) {
    try { process.kill(Number(pid), 'SIGKILL'); } catch { /* 已退出 */ }
  }
}

await clearStaleDevServer();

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
