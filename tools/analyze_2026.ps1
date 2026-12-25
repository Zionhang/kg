# 只读分析：2026 省考 29 卷的重复率与考点映射可行性
$d = 'E:\有望\123\123\2026年省考行测卷子'
$out = 'd:\TK\trae\kg\tools\gd2026_analysis.txt'
$log = @()

# 现有知识点标题
$kpTitles = New-Object 'System.Collections.Generic.HashSet[string]'
Get-ChildItem 'E:\考公全库_v3.46_明文\03-知识点' -Recurse -File -Filter '*.md' -ErrorAction SilentlyContinue | ForEach-Object {
  $t = [IO.File]::ReadAllText($_.FullName, [Text.Encoding]::UTF8)
  $m = [regex]::Match($t, '(?m)^title:\s*(.+)$')
  if ($m.Success) { [void]$kpTitles.Add($m.Groups[1].Value.Trim().Trim('"')) }
}
$log += "现有知识点标题数: $($kpTitles.Count)"

$total = 0
$kpTerms = @{}
$stemHash = @{}
$crossSrc = 0
$paperStats = @()
$dupGroups = @{}

foreach ($f in (Get-ChildItem -LiteralPath $d -File | Where-Object { $_.Extension -eq '.md' })) {
  $l = [IO.File]::ReadAllLines($f.FullName, [Text.Encoding]::UTF8)
  $qCount = 0; $qDup = 0; $srcIn = 0; $kpMiss = 0
  $i = 0
  while ($i -lt $l.Count) {
    if ($l[$i].Trim() -match '^(\d{1,3})\.$') {
      $qCount++; $total++
      $j = $i + 1; $stem = @(); $kp = ''; $src = ''
      $seenSingle = $false
      while ($j -lt $l.Count -and -not ($l[$j].Trim() -match '^(\d{1,3})\.$')) {
        $t = $l[$j].Trim()
        if ($t -eq '单选题') { $seenSingle = $true }
        elseif ($seenSingle -and $t -match '^-\s+[A-D]$') { break }
        elseif ($seenSingle -and $t -ne '') { $stem += $t }
        if ($t -eq '考点' -and $j + 1 -lt $l.Count) { $kp = $l[$j + 1].Trim() }
        if ($t -match '^\d{4}年.*第\d+题$') { $src = $t }
        $j++
      }
      $s = (($stem -join '') -replace '[\s，。、；：""''（）()]', '')
      if ($s.Length -gt 60) { $s = $s.Substring(0, 60) }
      if ($s.Length -gt 5) {
        if ($stemHash.ContainsKey($s)) { $stemHash[$s]++; $qDup++ } else { $stemHash[$s] = 1 }
      }
      if ($kp) { if ($kpTerms.ContainsKey($kp)) { $kpTerms[$kp]++ } else { $kpTerms[$kp] = 1 } }
      if ($kp -and -not $kpTitles.Contains($kp)) { $kpMiss++ }
      if ($src) { $srcIn++ }
      $i = $j
    } else { $i++ }
  }
  $crossSrc += $srcIn
  $paperStats += ("{0,-34} 题{1,3} 卷内重{2,2} 带来源{3,3} 考点未命中{4,3}" -f $f.BaseName.Substring(0, [Math]::Min(34, $f.BaseName.Length)), $qCount, $qDup, $srcIn, $kpMiss)
}

$dupTotal = 0
foreach ($kv in $stemHash.GetEnumerator()) { if ($kv.Value -gt 1) { $dupTotal += ($kv.Value - 1) } }

$log += "总题数: $total"
$log += "唯一题干: $($stemHash.Count)"
$log += "重复（同题干多卷出现）: $dupTotal"
$log += "带跨卷来源标注: $crossSrc"
$log += "唯一考点词: $($kpTerms.Count)"
$log += ""
$log += "== 每卷 =="
$log += $paperStats
$log += ""
$log += "== 高频考点 TOP20（能否命中现有知识点标题）=="
foreach ($kv in ($kpTerms.GetEnumerator() | Sort-Object { $_.Value } -Descending | Select-Object -First 20)) {
  $hit = if ($kpTitles.Contains($kv.Key)) { '命中' } else { '未命中' }
  $log += ("{0,-24} {1,4}  {2}" -f $kv.Key, $kv.Value, $hit)
}
[IO.File]::WriteAllLines($out, $log, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
