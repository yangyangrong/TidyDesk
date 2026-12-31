// 主题色门禁：Vue 组件的样式里禁止出现硬编码色值，必须使用语义 Token（var(--xxx)）。
// 例外情况在同行用 `/* theme-ok: 原因 */` 标注，便于审计。
// 用法：node scripts/check-colors.mjs
import fs from 'node:fs'
import path from 'node:path'

const root = path.resolve(import.meta.dirname, '..')
const srcDir = path.join(root, 'src')
const HEX = /#[0-9a-fA-F]{3,8}\b/g

function walk(dir) {
  let out = []
  for (const name of fs.readdirSync(dir)) {
    const p = path.join(dir, name)
    if (fs.statSync(p).isDirectory()) out = out.concat(walk(p))
    else if (name.endsWith('.vue')) out.push(p)
  }
  return out
}

const violations = []

for (const file of walk(srcDir)) {
  const rel = path.relative(root, file).replace(/\\/g, '/')
  const src = fs.readFileSync(file, 'utf8')
  const lines = src.split(/\r?\n/)

  // 标记 <style> 块与模板内联 style="..." 所在行
  const styleLine = new Set()
  let inStyle = false
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]
    if (/<style\b/i.test(line)) inStyle = true
    if (inStyle) styleLine.add(i)
    if (/<\/style>/i.test(line)) inStyle = false
  }

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]
    const inStyleBlock = styleLine.has(i)
    const inlineStyle = /\sstyle\s*=\s*["'][^"']*#[0-9a-fA-F]{3,8}/i.test(line)
    if (!inStyleBlock && !inlineStyle) continue
    if (/\/\*\s*theme-ok\b/.test(line)) continue

    HEX.lastIndex = 0
    const hits = [...line.matchAll(HEX)].map(m => m[0])
    if (!hits.length) continue
    violations.push({ rel, line: i + 1, hits, text: line.trim().slice(0, 120) })
  }
}

if (violations.length) {
  console.error(`\n✖ 发现 ${violations.length} 处样式硬编码色值（请改用 src/style.css 的语义 Token）：\n`)
  for (const v of violations) {
    console.error(`  ${v.rel}:${v.line}  ${v.hits.join(', ')}`)
    console.error(`      ${v.text}`)
  }
  console.error('\n规则：组件样式只能使用 var(--xxx)；确需固定色值时在同行加 /* theme-ok: 原因 */。\n')
  process.exit(1)
}

console.log('✓ 样式色值检查通过：Vue 组件未发现硬编码色值')
