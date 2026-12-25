const fs = require('node:fs');
const all = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\records.json', 'utf8'));
const { recs } = all[0];
const seen = {};
for (const r of recs) {
  if (r.mod !== '判断推理' && r.mod !== '数量关系' && r.mod !== '言语理解与表达') continue;
  const key = r.kp.join('|');
  if (!seen[key]) { seen[key] = 1; console.log(`${r.mod} 第${r.no}题 kp=[${r.kp.join(' , ')}]`); }
}
