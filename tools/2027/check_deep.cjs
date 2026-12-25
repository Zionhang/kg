// 校验 deep 文件：gid 覆盖、答案与 deep_groups 一致、五栏目完整
const fs = require('node:fs');
const path = require('node:path');
const deepDir = 'd:\\TK\\trae\\kg\\tools\\2027\\deep';
const groups = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\deep_groups.json', 'utf8'));
const ansOf = new Map(groups.map(g => [g.gid, g.rep.ans]));
const SECTIONS = ['题干抓手', '完整推理链', '最快且稳妥的解法', '选项复盘', '举一反三'];
let bad = 0, total = 0;
const seen = new Set();
for (const f of fs.readdirSync(deepDir).filter(x => x.startsWith('deep_') && x.endsWith('.md')).sort()) {
  const t = fs.readFileSync(path.join(deepDir, f), 'utf8');
  const blocks = t.split(/^## gid=/m).slice(1);
  let fileBad = 0;
  for (const blk of blocks) {
    const gid = blk.slice(0, 5);
    total++;
    if (seen.has(gid)) { console.log(`!! ${gid} 重复出现 (${f})`); bad++; }
    seen.add(gid);
    const am = blk.match(/\*\*答案\*\*：([A-E]{1,2})/);
    if (!am) { console.log(`!! ${gid} (${f}) 无答案行`); bad++; fileBad++; }
    else if (ansOf.get(gid) && am[1] !== ansOf.get(gid)) { console.log(`!! ${gid} (${f}) 答案 ${am[1]} ≠ 给定 ${ansOf.get(gid)}`); bad++; fileBad++; }
    for (const s of SECTIONS) if (!blk.includes(`### ${s}`)) { console.log(`!! ${gid} (${f}) 缺栏目 ${s}`); bad++; fileBad++; }
  }
  console.log(`${f}: ${blocks.length} 组${fileBad ? '，异常 ' + fileBad : '，OK'}`);
}
const missing = groups.filter(g => !seen.has(g.gid)).map(g => g.gid);
console.log(`\n已覆盖 ${seen.size}/${groups.length} 组；未生成: ${missing.length ? missing.join(',') : '无'}`);
console.log(bad === 0 ? '校验通过' : `异常 ${bad} 处`);
