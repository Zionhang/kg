const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync('C:\\Users\\10784\\AppData\\Roaming\\com.akaogong.desktop\\user.sqlite', { readOnly: true });
const rows = db.prepare('SELECT session_id, mode, started_at, updated_at, completed_at, state_json FROM sessions ORDER BY updated_at DESC').all();
for (const r of rows) {
  let s = {};
  try { s = JSON.parse(r.state_json); } catch {}
  const q = s.questions || [];
  console.log([
    r.session_id.slice(0, 8),
    r.mode,
    r.completed_at ? 'done' : 'ACTIVE',
    r.updated_at,
    'paper=' + (s.paperId || s.paper_id || '-'),
    'q=' + q.length,
    'answered=' + Object.keys(s.selectedAnswers || s.answers || {}).length,
    'title=' + (s.paperTitle || s.title || '-')
  ].join(' | '));
}
