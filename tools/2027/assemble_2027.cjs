// 将 2027 国考 records 合成为题库 md（题目 + 材料 + 试卷）
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');

const Vault = 'E:\\考公全库_v3.46_明文';
const all = JSON.parse(fs.readFileSync('d:\\TK\\trae\\kg\\tools\\2027\\records.json', 'utf8'));
const CODE = { 政治理论: 'ZZLL', 常识判断: 'CS', 言语理解与表达: 'YY', 数量关系: 'SL', 判断推理: 'PD', 资料分析: 'ZL' };
const sha = (s) => crypto.createHash('sha256').update(s, 'utf8').digest('hex');
const pad4 = (n) => String(n).padStart(4, '0');
const write = (p, t) => { fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, t, 'utf8'); };

// subtype 推断：考点关键词优先，判断推理用题号区间兜底（每卷前10图形、次10定义、其余逻辑）
const PD_GRAPH = /样式规律|属性规律|数量规律|特殊规律|空间类|黑白块类|位置规律|截面图/;
const PD_DEF = /单定义|多定义/;
const PD_ANA = /语义关系|语法关系|全同关系|并列关系|包容关系|交叉关系|拆词/;
const YY_FILL = /实词填空|成语填空|混搭填空/;
const YY_TITLE = /标题填入/;
const YY_STMT = /确定顺序|确定捆绑|接语选择|横线在/;
function subtypeOf(r, pdRecs) {
  const kp = r.kp.join('|');
  if (r.mod === '判断推理') {
    if (PD_GRAPH.test(kp)) return '图形推理';
    if (PD_ANA.test(kp)) return '类比推理';
    if (PD_DEF.test(kp)) return '定义判断';
    const idx = pdRecs.findIndex(x => x.no === r.no);
    if (idx >= 0 && idx < 10) return '图形推理';
    if (idx >= 10 && idx < 20) return '定义判断';
    return '逻辑判断';
  }
  if (r.mod === '言语理解与表达') {
    if (r.mat) return '文章阅读';
    if (YY_FILL.test(kp)) return '逻辑填空';
    if (YY_TITLE.test(kp)) return '标题填入';
    if (YY_STMT.test(kp)) return '语句表达';
    return '片段阅读';
  }
  if (r.mod === '数量关系') return '数学运算';
  return r.mod;
}

let nQ = 0, nM = 0, nP = 0;
const subStat = {};

for (const { paper, recs, mats } of all) {
  const { batch, bc, file } = paper;
  const paperId = `PAPER-CN-2027-GK-XC-${bc}`;
  const qIds = [], mIds = [];

  // 材料
  for (const m of mats) {
    const mid = `MAT-CN-2027-XC${bc}-${pad4(m.idx)}`;
    m.id = mid; mIds.push(mid);
    const users = recs.filter(r => r.mat === m.idx);
    const mod = users.length ? users[0].mod : '综合';
    const body = `---
schema_version: 1
material_id: ${mid}
paper_id: ${paperId}
region: 全国/国考
region_code: CN
year: 2027
source_file: ${file}
extraction_method: text_layer
asset_refs: []
review_status: approved
review_reasons: []
content_hash: ${sha(m.body)}
tags:
- 材料/国考
- 年份/2027
- 卷型/${batch}
distribution_status: approved
---

# 2027 国考行测${batch}${mod}材料 ${pad4(m.idx)}

## 材料正文

${m.body}

## 关联题目

${users.map(r => `- CN-2027-XC${bc}-${CODE[r.mod]}-${pad4(r.no)}`).join('\n')}

## 来源

${file}（粉笔网友回忆版）
`;
    write(path.join(Vault, '04-材料', '全国', '2027', paperId, mid + '.md'), body);
    nM++;
  }

  // 题目
  const pdRecs = recs.filter(r => r.mod === '判断推理');
  for (const r of recs) {
    const sc = CODE[r.mod];
    const qid = `CN-2027-XC${bc}-${sc}-${pad4(r.no)}`;
    qIds.push(qid);
    const mid = r.mat ? mats[r.mat - 1].id : null;
    r.subtype = subtypeOf(r, pdRecs);
    const kpPath = `${r.mod}/${r.subtype}`;
    subStat[`${batch}/${kpPath}`] = (subStat[`${batch}/${kpPath}`] || 0) + 1;
    const stemOut = (mid ? `![[${mid}]]\n\n` : '') + r.stem;
    const opts = r.opts.map((o, i) => `- ${'ABCDEF'[i]}. ${o.replace(/\n/g, ' ')}`).join('\n');
    const body = `---
schema_version: 1
question_id: ${qid}
paper_id: ${paperId}
region: 全国/国考
region_code: CN
year: 2027
exam_type: 国考
exam_code: GK
paper_type: 行测
paper_code: XC
batch: ${batch}
batch_code: ${bc}
subject: ${r.mod}
subject_code: ${sc}
question_type: 单选题
subtype: ${r.subtype || r.mod}
question_no: ${r.no}
material_id: ${mid || 'null'}
correct_answer: ${r.ans}
difficulty: 3
knowledge_points:
- ${kpPath}
source_file: ${file}
source_origin: 粉笔网友回忆版
extraction_method: text_layer
answer_authority: non_official_public_recall
review_status: approved
review_reasons: []
distribution_status: approved
duplicate_of: null
related_questions: []
asset_refs: []
content_hash: ${sha(r.stem + r.opts.join('') + r.ans)}
tags:
- 题库/国考
- 年份/2027
- 卷型/${batch}
- 科目/${r.mod}
---

# 2027 国考行测${batch}第 ${r.no} 题

## 题干

${stemOut}

## 选项

${opts}

## 正确答案

${r.ans}

## 解析

### 标准解析

${r.expl}

### 考点定位

${r.kp.join(' / ')}

## 来源

${r.src}（粉笔网友回忆版）
`;
    write(path.join(Vault, '02-地区', '全国', '2027', '国考', '行测', batch, r.mod, qid + '.md'), body);
    nQ++;
  }

  // 试卷
  const pbody = `---
schema_version: 1
paper_id: ${paperId}
title: 2027年国家公务员考试行测（${batch}）
region: 全国
year: 2027
exam_type: 国考
paper_type: 行测
batch: ${batch}
question_count: ${qIds.length}
review_status: approved
question_ids:
${qIds.map(q => '- ' + q).join('\n')}
material_ids:
${mIds.length ? mIds.map(m => '- ' + m).join('\n') : '[]'}
---

# 2027年国家公务员考试行测（${batch}）

共 ${qIds.length} 题。网友回忆版（粉笔），答案与解析为回忆版参考口径。
`;
  write(path.join(Vault, '05-试卷', '全国', '2027', paperId + '.md'), pbody);
  nP++;
  console.log(`[${bc}] ${batch}: 题 ${qIds.length}，材料 ${mIds.length}`);
}
console.log(`\n合计: 题目 ${nQ}，材料 ${nM}，试卷 ${nP}`);
console.log('\nsubtype 分布:');
for (const [k, v] of Object.entries(subStat)) console.log(`  ${k}: ${v}`);
