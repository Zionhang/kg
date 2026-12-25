// 把批次 JSON 转成分行文本，供逐批阅读（避免单行截断）
const fs = require('node:fs');
const path = require('node:path');
const dir = 'd:\\TK\\trae\\kg\\tools\\2027\\batches';
const out = 'd:\\TK\\trae\\kg\\tools\\2027\\batches_txt';
fs.mkdirSync(out, { recursive: true });
for (const f of fs.readdirSync(dir).filter(x => x.endsWith('.json'))) {
  const arr = JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8'));
  const text = arr.map(g => {
    const r = g.rep;
    return `=== ${g.gid} ｜ ${g.mod} ｜ ${r.batch}第${r.no}题 ｜ 答案${r.ans} ｜ 复用${g.members.length}卷\n`
      + `【考点】${g.kp.join('/')}\n【题干】${r.stem}\n【选项】${r.opts.map((o, i) => 'ABCDEF'[i] + '.' + o).join(' ｜ ')}\n【卷内解析】${r.expl}\n`;
  }).join('\n');
  fs.writeFileSync(path.join(out, f.replace('.json', '.txt')), text, 'utf8');
}
console.log('转换完成 ' + fs.readdirSync(out).length + ' 批');
