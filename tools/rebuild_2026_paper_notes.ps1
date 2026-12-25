# 按实际题目文件重建 2026 试卷笔记的 question_ids / question_count
$Vault='E:\考公全库_v3.46_明文'
$modOrder=@{'ZZLL'=0;'CS'=1;'YY'=2;'SL'=3;'PD'=4;'ZL'=5}

# 题目索引：paper_id -> 题目ID列表
$byPaper=@{}
Get-ChildItem (Join-Path $Vault '02-地区') -Recurse -Filter '*.md' | Where-Object { $_.FullName -match '\\2026\\省考\\行测\\' } | ForEach-Object {
  $t=[IO.File]::ReadAllText($_.FullName,[Text.Encoding]::UTF8)
  if($t -match '(?m)^paper_id: ([^\r\n]+)'){
    $p=$Matches[1].Trim()
    if(-not $byPaper.ContainsKey($p)){ $byPaper[$p]=@() }
    $byPaper[$p] += $_.BaseName
  }
}

Get-ChildItem (Join-Path $Vault '05-试卷') -Recurse -Filter 'PAPER-*-2026-SK-XC*.md' | ForEach-Object {
  $lines=[IO.File]::ReadAllLines($_.FullName,[Text.Encoding]::UTF8)
  $pid2=''
  foreach($l in $lines){ if($l -match '^paper_id: (.+)$'){ $pid2=$Matches[1].Trim(); break } }
  if(-not $pid2 -or -not $byPaper.ContainsKey($pid2)){ return }
  $ids=$byPaper[$pid2] | Sort-Object { $p=($_ -split '-'); if($modOrder.ContainsKey($p[3])){ $modOrder[$p[3]] } else { 9 } }, { [int]($_ -split '-')[-1] }
  $fmEnd=1
  for($i=1;$i -lt $lines.Count;$i++){ if($lines[$i] -eq '---'){ $fmEnd=$i; break } }
  $head=@(); for($i=0;$i -lt $fmEnd;$i++){ $head += $lines[$i] }
  $tail=@(); for($i=$fmEnd;$i -lt $lines.Count;$i++){ $tail += $lines[$i] }
  $final=@(); $skipQ=$false
  foreach($l in $head){
    if($skipQ){ if($l -match '^- '){ continue } else { $skipQ=$false } }
    if($l -match '^question_ids:'){ $skipQ=$true; continue }
    if($l -match '^question_count: '){ $final += ("question_count: " + $ids.Count) } else { $final += $l }
  }
  $final += 'question_ids:'
  foreach($x in $ids){ $final += "- $x" }
  $final += $tail
  [IO.File]::WriteAllText($_.FullName,($final -join "`r`n"),(New-Object Text.UTF8Encoding($false)))
  "$($_.Name) 题数=$($ids.Count)"
}
"完成"
