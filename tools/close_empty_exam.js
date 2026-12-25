const { DatabaseSync } = require('node:sqlite');
const db = new DatabaseSync('C:\\Users\\10784\\AppData\\Roaming\\com.akaogong.desktop\\user.sqlite');
const rows = db.prepare("SELECT session_id, state_json FROM sessions WHERE mode='exam' AND completed_at IS NULL").all();
const now = new Date().toISOString();
let closed = 0;
for (const r of rows) {
  let s = {};
  try { s = JSON.parse(r.state_json); } catch {}
  if (!Array.isArray(s.questions) || s.questions.length === 0) {
    db.prepare('UPDATE sessions SET completed_at = ?, updated_at = ? WHERE session_id = ?').run(now, now, r.session_id);
    closed++;
    console.log('已关闭空模考会话', r.session_id);
  }
}
console.log('关闭数=', closed);
