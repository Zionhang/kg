// B3: 把 deep/*.md 五栏目按 gid 合并进各卷题目 md（## 来源 之前），并做覆盖校验
const fs = require('node:fs');
const path = require('node:path');
const Vault = 'E:\\考公全库_v3.46_明文';
const qRoot = path.join(Vault, '02-地区', '全国', '2027');
const groups = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\deep_groups.json', 'utf8'));
const deepDir = 'd:\\TK\\trae\\kg\\tools\\2027\\deep';
const SECTIONS = ['题干抓手', '完整推理链', '最快且稳妥的解法', '选项复盘', '举一反三'];

// 解析 deep 文件
const deep = new Map();
for (const f of fs.readdirSync(deepDir).filter(x => x.startsWith('deep_') && x.endsWith('.md'))) {
  const t = fs.readFileSync(path.join(deepDir, f), 'utf8');
  for (const blk of t.split(/^## gid=/m).slice(1)) {
    const gid = blk.slice(0, 5);
    const sec = {};
    // 按 `### ` 节切分，避免末栏目的块尾匹配问题
    for (const p of blk.split(/^### /m).slice(1)) {
      const nl = p.indexOf('\n');
      if (nl < 0) continue;
      const name = p.slice(0, nl).trim();
      if (SECTIONS.includes(name)) sec[name] = p.slice(nl + 1).trim();
    }
    deep.set(gid, sec);
  }
}
console.log(`解析 deep 组数: ${deep.size}/${groups.length}`);

// 定位题目文件
const fileOf = new Map();
const walk = (d) => {
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name);
    if (e.isDirectory()) walk(p);
    else if (e.name.endsWith('.md')) fileOf.set(path.basename(p, '.md'), p);
  }
};
walk(qRoot);

let merged = 0, miss = [];
const missingSec = [];
for (const g of groups) {
  const sec = deep.get(g.gid);
  if (!sec) { miss.push(g.gid); continue; }
  for (const s of SECTIONS) if (!sec[s]) missingSec.push(`${g.gid} 缺 ${s}`);
  const insert = SECTIONS.map(s => `### ${s}\n\n${sec[s]}\n`).join('\n');
  for (const qid of g.members) {
    const f = fileOf.get(qid);
    if (!f) { console.log(`!! 题目文件不存在 ${qid}`); continue; }
    let t = fs.readFileSync(f, 'utf8');
    const srcIdx = t.indexOf('## 来源');
    if (srcIdx < 0) { console.log(`!! ${qid} 缺 ## 来源`); continue; }
    const oldStart = t.indexOf('### 题干抓手');
    if (oldStart >= 0 && oldStart < srcIdx) {
      // 已合并过：移除旧五栏目段后重新插入（幂等）
      t = t.slice(0, oldStart) + t.slice(srcIdx);
    }
    const i = t.indexOf('## 来源');
    t = t.slice(0, i) + insert + '\n' + t.slice(i);
    fs.writeFileSync(f, t, 'utf8');
    merged++;
  }
}
console.log(`合并题目数: ${merged}`);
if (miss.length) console.log(`缺 deep 的组: ${miss.join(',')}`);
if (missingSec.length) console.log(`栏目不完整: ${missingSec.slice(0, 20).join('；')}`);

// 覆盖校验
let noDeep = 0, ok = 0;
for (const [qid, f] of fileOf) {
  const t = fs.readFileSync(f, 'utf8');
  // 每栏目必须有实质内容（>10 字），以 `### `/`## ` 标题为节边界
  const has = SECTIONS.every(s => {
    const m = t.match(new RegExp(`^### ${s}\\s*\\n([\\s\\S]*?)(?=^### |^## )`, 'm'));
    return m && m[1].trim().length > 10;
  });
  if (has) ok++;
  else { noDeep++; if (noDeep <= 10) console.log(`深度解析不完整: ${qid}`); }
}
console.log(`\n覆盖校验: ${ok}/${fileOf.size} 题五栏目齐全，缺 ${noDeep}`);
console.log(miss.length === 0 && missingSec.length === 0 && noDeep === 0 ? '深度解析合并：全部通过' : '深度解析合并：存在缺口');
