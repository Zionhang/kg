# 导出「标为言语、实为图形题」清单
$out = 'd:\TK\trae\kg\tools\yy_graph_list.txt'
$cache = Get-ChildItem "$env:APPDATA\com.akaogong.desktop\vault-cache\*.json" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$t = Get-Content -Raw -Encoding UTF8 -LiteralPath $cache.FullName
$i = $t.IndexOf('"questions":[')
$j = $t.IndexOf('"papers":', $i)
$parts = $t.Substring($i, $j - $i).Split([string[]]@('{"question_id":"'), [StringSplitOptions]::None)
$rows = @()
foreach ($x in $parts) {
  if ($x.Length -lt 80) { continue }
  $qid = $x.Substring(0, $x.IndexOf('"'))
  if ($qid -notmatch '^[A-Z0-9\-]+$') { continue }
  $subj = [regex]::Match($x, '"subject":"([^"]*)"').Groups[1].Value
  if ($subj -ne '言语理解与表达') { continue }
  $stem = [regex]::Match($x, '"stem":"((?:[^"\\]|\\.)*)"').Groups[1].Value
  if ($stem -notmatch '图形|立体|所给图形|问号处|左侧') { continue }
  $pid2 = [regex]::Match($x, '"paper_id":"([^"]*)"').Groups[1].Value
  $s = ($stem -replace '\\n', ' ' -replace '\s+', ' ').Trim()
  if ($s.Length -gt 28) { $s = $s.Substring(0, 28) }
  $rows += [pscustomobject]@{ Paper = $pid2; Qid = $qid; Stem = $s }
}
$lines = @("共 {0} 道" -f $rows.Count)
$grp = $rows | Group-Object Paper | Sort-Object Count -Descending
foreach ($g in $grp) {
  $lines += ("--- {0} ({1}) ---" -f $g.Name, $g.Count)
  foreach ($r in $g.Group) { $lines += ("  {0}  {1}" -f $r.Qid, $r.Stem) }
}
[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding($true)))
Write-Output ("rows=" + $rows.Count + " papers=" + $grp.Count)
