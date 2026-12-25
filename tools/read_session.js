const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync('C:\\Users\\10784\\AppData\\Roaming\\com.akaogong.desktop\\user.sqlite', { readOnly: true });
const rows = db.prepare("SELECT session_id, mode, updated_at, state_json FROM sessions ORDER BY updated_at DESC LIMIT 6").all();
for (const r of rows) {
  let s = {};
  try { s = JSON.parse(r.state_json); } catch (e) {}
  const qs = Array.isArray(s.questions) ? s.questions : [];
  console.log('===', r.mode, r.updated_at, 'questions=' + qs.length);
  console.log(qs.map(q => (typeof q === 'string' ? q : q.questionId)).join(','));
}
