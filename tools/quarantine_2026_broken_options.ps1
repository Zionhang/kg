# 隔离「选项图为占位字母」的图形推理题（源卷缺选项图，导致练习无法作答）
$Vault='E:\考公全库_v3.46_明文'
$RegionRoot=Join-Path $Vault '02-地区'
$Quarantine=Join-Path $Vault '99-待补全\2026-图形推理-缺选项图'
New-Item -ItemType Directory -Force -Path $Quarantine | Out-Null

$removed=@()
Get-ChildItem $RegionRoot -Recurse -Filter '*.md' | Where-Object { $_.FullName -match '\\2026\\省考\\行测\\' } | ForEach-Object {
  $t=[IO.File]::ReadAllText($_.FullName,[Text.Encoding]::UTF8)
  $ms=[regex]::Matches($t,"(?m)^- ([A-D])\. ?(.*)$")
  if($ms.Count -eq 4){
    $ph=0
    foreach($m in $ms){ $L=$m.Groups[1].Value; $txt=$m.Groups[2].Value.Trim(); if($txt -eq '' -or $txt -eq $L){ $ph++ } }
    if($ph -ge 1){
      $id=$_.BaseName
      if($t -match '(?m)^question_id: ([^\r\n]+)'){ $id=$Matches[1].Trim() }
      $dest=Join-Path $Quarantine ($id + '.md')
      Move-Item -LiteralPath $_.FullName -Destination $dest -Force
      $removed += $id
      "隔离 $id"
    }
  }
}
"共隔离 $($removed.Count) 题"

# 从试卷笔记中移除这些题号并重算 question_count
Get-ChildItem (Join-Path $Vault '05-试卷') -Recurse -Filter 'PAPER-*.md' | ForEach-Object {
  $lines=[IO.File]::ReadAllLines($_.FullName,[Text.Encoding]::UTF8)
  $hit=$false
  foreach($id in $removed){ foreach($l in $lines){ if($l.Trim() -eq "- $id"){ $hit=$true; break } } }
  if(-not $hit){ return }
  $out=@(); $state=0; $qcount=0; $inQ=$false
  foreach($l in $lines){
    if($state -eq 0 -and $l -eq '---'){ $state=1; $out+=$l; continue }
    if($state -eq 1 -and $l -eq '---'){ $state=2; $out+=$l; $inQ=$false; continue }
    if($state -eq 1){
      if($l -match '^question_ids:'){ $inQ=$true; $out+=$l; continue }
      if($inQ){
        if($l -match '^- (.+)$'){
          $qid=$Matches[1].Trim()
          if($removed -contains $qid){ continue }
          $qcount++
          $out+=$l
          continue
        } else { $inQ=$false }
      }
      if($l -match '^question_count: '){ $out+=("question_count: " + "@@QCOUNT@@"); continue }
    }
    $out+=$l
  }
  $final=@()
  foreach($l in $out){ if($l -eq 'question_count: @@QCOUNT@@'){ $final+=("question_count: $qcount") } else { $final+=$l } }
  [IO.File]::WriteAllText($_.FullName,($final -join "`r`n"),(New-Object Text.UTF8Encoding($false)))
  "更新 $($_.Name) question_count=$qcount"
}
"完成"
