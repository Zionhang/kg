# 重建 2026 题号与试卷笔记
$Vault='E:\考公全库_v3.46_明文'
$files=Get-ChildItem "$Vault\02-地区" -Recurse -File -Filter '*-2026-XC*.md'
$regMap=@{'SH'='上海';'YN'='云南';'NM'='内蒙古';'JL'='吉林';'SC'='四川';'TJ'='天津';'NX'='宁夏';'AH'='安徽';'SX'='山西';'GD'='广东';'GX'='广西';'XJ'='新疆';'JX'='江西';'HE'='河北';'HA'='河南';'ZJ'='浙江';'HI'='海南';'HB'='湖北';'HN'='湖南';'GS'='甘肃';'FJ'='福建';'GZ'='贵州';'LN'='辽宁';'CQ'='重庆';'SN'='陕西';'QH'='青海';'HL'='黑龙江'}

$renamed=0
foreach($f in $files){
  $t=[IO.File]::ReadAllText($f.FullName,[Text.Encoding]::UTF8)
  $paper=[regex]::Match($t,'(?m)^paper_id: (.+)$').Groups[1].Value.Trim()
  if($paper -notmatch '^PAPER-([A-Z]{2})-2026-SK-XC'){ continue }
  $reg=$Matches[1]
  $sc=[regex]::Match($t,'(?m)^subject_code: (.+)$').Groups[1].Value.Trim()
  $no=[int][regex]::Match($t,'(?m)^question_no: (\d+)$').Groups[1].Value
  $batch=[regex]::Match($t,'(?m)^batch: (.+)$').Groups[1].Value.Trim()
  $bc=''
  if($batch -match '^([ABC])'){ $bc=$Matches[1] }
  $nid=if($bc){ "{0}-2026-XC{1}-{2}-{3:d4}" -f $reg,$bc,$sc,$no } else { "{0}-2026-XC-{1}-{2:d4}" -f $reg,$sc,$no }
  $old=[regex]::Match($t,'(?m)^question_id: (.+)$').Groups[1].Value.Trim()
  $np=Join-Path $f.Directory.FullName "$nid.md"
  if($nid -ne $old -or $np -ne $f.FullName){
    $t2=[regex]::Replace($t,'(?m)^question_id: .+$',"question_id: $nid")
    [IO.File]::WriteAllText($np,$t2,(New-Object Text.UTF8Encoding($false)))
    if($np -ne $f.FullName -and (Test-Path $f.FullName)){ Remove-Item $f.FullName -Force }
    $renamed++
  }
}
"重命名/修正 $renamed 篇"

# 重建试卷笔记
$files=Get-ChildItem "$Vault\02-地区" -Recurse -File -Filter '*-2026-XC*.md'
$papers=@{}
foreach($f in $files){
  $t=[IO.File]::ReadAllText($f.FullName,[Text.Encoding]::UTF8)
  $paper=[regex]::Match($t,'(?m)^paper_id: (.+)$').Groups[1].Value.Trim()
  if($paper -notmatch '^PAPER-([A-Z]{2})-2026-SK-XC'){ continue }
  $reg=$Matches[1]
  $qid=[regex]::Match($t,'(?m)^question_id: (.+)$').Groups[1].Value.Trim()
  $no=[int][regex]::Match($t,'(?m)^question_no: (\d+)$').Groups[1].Value
  $batch=[regex]::Match($t,'(?m)^batch: (.+)$').Groups[1].Value.Trim()
  if(-not $papers.ContainsKey($paper)){ $papers[$paper]=New-Object System.Collections.ArrayList }
  [void]$papers[$paper].Add([pscustomobject]@{id=$qid;no=$no;batch=$batch;reg=$reg})
}

# 清掉旧的 2026 试卷笔记
Get-ChildItem "$Vault\05-试卷" -Recurse -File -Filter 'PAPER-*-2026-*.md' | Remove-Item -Force

foreach($k in $papers.Keys){
  $items=$papers[$k] | Sort-Object no,id
  $reg=$items[0].reg; $cn=$regMap[$reg]; if(-not $cn){$cn=$reg}
  $batch=$items[0].batch
  $pdir=Join-Path $Vault ("05-试卷\{0}\2026" -f $cn)
  New-Item -ItemType Directory -Force -Path $pdir | Out-Null
  $sb=New-Object Text.StringBuilder
  [void]$sb.AppendLine('---')
  [void]$sb.AppendLine('schema_version: 1')
  [void]$sb.AppendLine("paper_id: $k")
  [void]$sb.AppendLine("title: 2026年$cn省考行测（$batch）")
  [void]$sb.AppendLine("region: $cn")
  [void]$sb.AppendLine('year: 2026')
  [void]$sb.AppendLine('exam_type: 省考')
  [void]$sb.AppendLine('paper_type: 行测')
  [void]$sb.AppendLine("batch: $batch")
  [void]$sb.AppendLine("question_count: $($items.Count)")
  [void]$sb.AppendLine('review_status: approved')
  [void]$sb.AppendLine('question_ids:')
  foreach($i in $items){ [void]$sb.AppendLine("- $($i.id)") }
  [void]$sb.AppendLine('material_ids: []')
  [void]$sb.AppendLine('---')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine("# 2026年$cn省考行测（$batch）")
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine("共 $($items.Count) 题。")
  [IO.File]::WriteAllText((Join-Path $pdir "$k.md"),$sb.ToString(),(New-Object Text.UTF8Encoding($false)))
}
"试卷笔记 $($papers.Count) 份"

$all=Get-ChildItem "$Vault\02-地区" -Recurse -File -Filter '*-2026-XC*.md'
$dup=$all | Group-Object BaseName | Where-Object Count -gt 1
"题目总数 $($all.Count)，重名 $($dup.Count)"
if($dup.Count -gt 0){ $dup | Select-Object -First 5 | ForEach-Object { "  $($_.Name)" } }
