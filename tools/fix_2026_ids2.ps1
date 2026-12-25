# 按行解析，修正浙江 A/B/C 卷题号冲突并重建试卷笔记
$Vault='E:\考公全库_v3.46_明文'
$regMap=@{'SH'='上海';'YN'='云南';'NM'='内蒙古';'JL'='吉林';'SC'='四川';'TJ'='天津';'NX'='宁夏';'AH'='安徽';'SX'='山西';'GD'='广东';'GX'='广西';'XJ'='新疆';'JX'='江西';'HE'='河北';'HA'='河南';'ZJ'='浙江';'HI'='海南';'HB'='湖北';'HN'='湖南';'GS'='甘肃';'FJ'='福建';'GZ'='贵州';'LN'='辽宁';'CQ'='重庆';'SN'='陕西';'QH'='青海';'HL'='黑龙江'}

function Field($lines,$key){
  foreach($l in $lines){ if($l.StartsWith($key+': ')){ return $l.Substring($key.Length+2).Trim() } }
  return ''
}

$files=Get-ChildItem "$Vault\02-地区" -Recurse -File -Filter '*-2026-XC-*.md'
$renamed=0
$papers=@{}
foreach($f in $files){
  $lines=[IO.File]::ReadAllLines($f.FullName,[Text.Encoding]::UTF8)
  $paper=Field $lines 'paper_id'
  if($paper -notmatch '^PAPER-([A-Z]{2})-2026-SK-XC'){ continue }
  $reg=$Matches[1]
  $sc=Field $lines 'subject_code'
  $no=[int](Field $lines 'question_no')
  $batch=Field $lines 'batch'
  $bc=''; if($batch -match '^([ABC])'){ $bc=$Matches[1] }
  $nid = if($bc){ "{0}-2026-XC{1}-{2}-{3:d4}" -f $reg,$bc,$sc,$no } else { "{0}-2026-XC-{1}-{2:d4}" -f $reg,$sc,$no }
  $old=Field $lines 'question_id'
  if($nid -ne $old -or $f.BaseName -ne $nid){
    for($i=0;$i -lt $lines.Count;$i++){ if($lines[$i].StartsWith('question_id: ')){ $lines[$i]='question_id: '+$nid } }
    $np=Join-Path $f.Directory.FullName "$nid.md"
    [IO.File]::WriteAllLines($np,$lines,(New-Object Text.UTF8Encoding($false)))
    if($np -ne $f.FullName){ Remove-Item $f.FullName -Force }
    $renamed++
  }
  if(-not $papers.ContainsKey($paper)){ $papers[$paper]=New-Object System.Collections.ArrayList }
  [void]$papers[$paper].Add([pscustomobject]@{id=$nid;no=$no;batch=$batch;reg=$reg})
}
"重命名 $renamed 篇"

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
"总数 $($all.Count)，重名 $($dup.Count)"
$badId=$all | Where-Object { $_.BaseName -match '-0000$' }
"0000 异常: $($badId.Count)"
