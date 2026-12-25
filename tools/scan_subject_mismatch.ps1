# 全库扫描：科目与内容明显不符（只读，不改数据）
$cache = Get-ChildItem "$env:APPDATA\com.akaogong.desktop\vault-cache\*.json" |
         Sort-Object LastWriteTime -Descending | Select-Object -First 1
$out = 'd:\TK\trae\kg\tools\subject_mismatch_report.txt'
$lines = @()
$lines += "缓存文件: $($cache.Name)"
$t = Get-Content -Raw -Encoding UTF8 -LiteralPath $cache.FullName
$i = $t.IndexOf('"questions":[')
$j = $t.IndexOf('"papers":', $i)
$seg = $t.Substring($i, $j - $i)
$parts = $seg.Split([string[]]@('{"question_id":"'), [StringSplitOptions]::None)

$total = 0
$empty = 0
$numInYy = 0
$graphInYy = 0
$textInSl = 0
$byPaper = @{}

foreach ($x in $parts) {
  if ($x.Length -lt 80) { continue }
  $qid = $x.Substring(0, $x.IndexOf('"'))
  if ($qid -notmatch '^[A-Z0-9\-]+$') { continue }
  $pid2  = [regex]::Match($x, '"paper_id":"([^"]*)"').Groups[1].Value
  $subj  = [regex]::Match($x, '"subject":"([^"]*)"').Groups[1].Value
  $stem  = [regex]::Match($x, '"stem":"((?:[^"\\]|\\.)*)"').Groups[1].Value
  $total++
  $cn    = ([regex]::Matches($stem, '[\u4e00-\u9fa5]')).Count
  $dg    = ([regex]::Matches($stem, '\d')).Count
  $len   = $stem.Length
  $tag   = ''
  if ($len -lt 12) { $empty++; $tag = '空题干' }
  elseif ($subj -eq '言语理解与表达') {
    if ($cn -lt 8 -and $dg -ge 10) { $numInYy++; $tag = '言语-数字序列' }
    elseif ($stem -match '图形|立体|所给图形|问号处|左侧') { $graphInYy++; $tag = '言语-图形题' }
  }
  elseif ($subj -eq '数量关系') {
    if ($dg -eq 0 -and $cn -gt 40) { $textInSl++; $tag = '数量-纯文字' }
  }
  if ($tag -ne '') {
    if (-not $byPaper.ContainsKey($pid2)) { $byPaper[$pid2] = @{ n = 0; tags = @{} } }
    $byPaper[$pid2].n++
    if ($byPaper[$pid2].tags.ContainsKey($tag)) { $byPaper[$pid2].tags[$tag]++ } else { $byPaper[$pid2].tags[$tag] = 1 }
  }
}

$lines += ("总题数: {0}" -f $total)
$lines += ("空题干: {0}" -f $empty)
$lines += ("言语却像数字序列: {0}" -f $numInYy)
$lines += ("言语却是图形题: {0}" -f $graphInYy)
$lines += ("数量却是纯文字: {0}" -f $textInSl)
$lines += ("涉及试卷数: {0}" -f $byPaper.Count)
$lines += ""
$lines += "== 问题最多的 25 份卷 =="
foreach ($kv in ($byPaper.GetEnumerator() | Sort-Object { $_.Value.n } -Descending | Select-Object -First 25)) {
  $det = (($kv.Value.tags.GetEnumerator() | ForEach-Object { "$($_.Key)$($_.Value)" }) -join ' ')
  $lines += ("{0,-40} {1,3}   {2}" -f $kv.Key, $kv.Value.n, $det)
}
[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
