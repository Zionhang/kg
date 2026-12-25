# 恢复被隔离的图形推理题：选项改为「见图A」，并回填试卷题号
$Vault='E:\考公全库_v3.46_明文'
$QDir=Join-Path $Vault '99-待补全\2026-图形推理-缺选项图'
$code2region=@{'SH'='上海';'YN'='云南';'NM'='内蒙古';'JL'='吉林';'SC'='四川';'TJ'='天津';'NX'='宁夏';'AH'='安徽';'SX'='山西';'GD'='广东';'GX'='广西';'XJ'='新疆';'JX'='江西';'HE'='河北';'HA'='河南';'ZJ'='浙江';'HI'='海南';'HB'='湖北';'HN'='湖南';'GS'='甘肃';'FJ'='福建';'GZ'='贵州';'LN'='辽宁';'CQ'='重庆';'SN'='陕西';'QH'='青海';'HL'='黑龙江'}
$modOrder=@{'ZZLL'=0;'CS'=1;'YY'=2;'SL'=3;'PD'=4;'ZL'=5;'KX'=4}

$restored=@{}
Get-ChildItem $QDir -File -Filter '*.md' | ForEach-Object {
  $id=$_.BaseName
  $code=($id -split '-')[0]
  $region=$code2region[$code]
  $seg=($id -split '-')[2]
  $batch=''
  if($seg -match '^XC([ABC])$'){ $batch="$($Matches[1])卷" }
  elseif($region -eq '上海'){ $batch='上海卷' }
  else {
    $base=Join-Path $Vault ("02-地区\{0}\2026\省考\行测" -f $region)
    if(Test-Path (Join-Path $base '选调\判断推理')){ $batch='选调' }
  }
  $base=Join-Path $Vault ("02-地区\{0}\2026\省考\行测" -f $region)
  $target = if($batch -ne ''){ Join-Path $base "$batch\判断推理" } else { Join-Path $base '判断推理' }
  if(-not (Test-Path $target)){ "$id 目标目录不存在: $target"; return }

  $t=[IO.File]::ReadAllText($_.FullName,[Text.Encoding]::UTF8)
  $t=[regex]::Replace($t,'(?m)^- ([A-D])\. ?([A-D])$','- $1. 见图$1')
  [IO.File]::WriteAllText((Join-Path $target ($id + '.md')),$t,(New-Object Text.UTF8Encoding($false)))
  Remove-Item $_.FullName -Force
  if(-not $restored.ContainsKey($region)){ $restored[$region]=@{} }
  if(-not $restored[$region].ContainsKey($batch)){ $restored[$region][$batch]=@() }
  $restored[$region][$batch] += $id
  "恢复 $id -> $region/$batch"
}

foreach($region in $restored.Keys){
  foreach($batch in $restored[$region].Keys){
    $ids=$restored[$region][$batch]
    $noteDir=Join-Path $Vault ("05-试卷\{0}\2026" -f $region)
    if(-not (Test-Path $noteDir)){ continue }
    foreach($n in (Get-ChildItem $noteDir -Filter 'PAPER-*.md')){
      $h=Get-Content -Encoding UTF8 $n.FullName -TotalCount 12
      $b=(($h | Where-Object { $_ -match '^batch: ' }) -replace '^batch: ','').Trim()
      if($b -ne $batch){ continue }
      $lines=[IO.File]::ReadAllLines($n.FullName,[Text.Encoding]::UTF8)
      $out=@(); $state=0; $inQ=$false; $qids=@(); $qStart=-1; $qEnd=-1
      for($i=0;$i -lt $lines.Count;$i++){
        $l=$lines[$i]
        if($state -eq 0 -and $l -eq '---'){ $state=1; continue }
        if($state -eq 1 -and $l -eq '---'){ $state=2 }
        if($state -eq 1){
          if($l -match '^question_ids:'){ $inQ=$true; $qStart=$i; continue }
          if($inQ){
            if($l -match '^- (.+)$'){ $qids += $Matches[1].Trim(); continue }
            $inQ=$false; $qEnd=$i
          }
        }
      }
      foreach($x in $ids){ if($qids -notcontains $x){ $qids += $x } }
      $sorted=$qids | Sort-Object { $p=($_ -split '-'); if($modOrder.ContainsKey($p[3])){ $modOrder[$p[3]] } else { 9 } }, { [int]($_ -split '-')[-1] }
      # 重建：删除旧 question_ids 块，在闭括号前插入排序后的列表
      $fmEnd=1
      for($i=1;$i -lt $lines.Count;$i++){ if($lines[$i] -eq '---'){ $fmEnd=$i; break } }
      $head=@(); $tail=@()
      $skipQ=$false
      for($i=0;$i -lt $fmEnd;$i++){
        $l=$lines[$i]
        if($skipQ){ if($l -match '^- '){ continue } else { $skipQ=$false } }
        if($l -match '^question_ids:'){ $skipQ=$true; continue }
        $head += $l
      }
      $tail = $lines[($fmEnd)..($lines.Count-1)]
      $final=@()
      foreach($l in $head){
        if($l -match '^question_count: '){ $final += ("question_count: " + $sorted.Count) } else { $final += $l }
      }
      $final += 'question_ids:'
      foreach($x in $sorted){ $final += "- $x" }
      $final += $tail
      [IO.File]::WriteAllText($n.FullName,($final -join "`r`n"),(New-Object Text.UTF8Encoding($false)))
      "更新 $($n.Name) 题数=$($sorted.Count)"
    }
  }
}
"完成"
