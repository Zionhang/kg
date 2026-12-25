# 为 2026 资料分析生成材料并回填到题目
$Vault='E:\考公全库_v3.46_明文'
$src='E:\有望\123\123\2026年省考行测卷子'
$imgDir=Join-Path $Vault '09-附件\省考\2026\网络图'
New-Item -ItemType Directory -Force -Path $imgDir | Out-Null

$regMap=@{'上海'='SH';'云南'='YN';'内蒙古'='NM';'吉林'='JL';'四川'='SC';'天津'='TJ';'宁夏'='NX';'安徽'='AH';'山西'='SX';'广东'='GD';'广西'='GX';'新疆'='XJ';'江西'='JX';'河北'='HE';'河南'='HA';'浙江'='ZJ';'海南'='HI';'湖北'='HB';'湖南'='HN';'甘肃'='GS';'福建'='FJ';'贵州'='GZ';'辽宁'='LN';'重庆'='CQ';'陕西'='SN';'青海'='QH';'黑龙江'='HL'}
$imgCache=@{}

function SaveImg($url){
  if($imgCache.ContainsKey($url)){ return $imgCache[$url] }
  try{
    $ext='png'; if($url -match '\.(jpg|jpeg|png|gif|webp)'){ $ext=$Matches[1] }
    $sha=[Security.Cryptography.SHA256]::Create()
    $h=-join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($url)) | ForEach-Object { $_.ToString('x2') })
    $name="$($h.Substring(0,24)).$ext"
    $path=Join-Path $imgDir $name
    if(-not (Test-Path $path)){
      Invoke-WebRequest -Uri $url -OutFile $path -TimeoutSec 40 -UseBasicParsing -Headers @{'User-Agent'='Mozilla/5.0';'Referer'='https://www.fenbi.com/'}
    }
    $imgCache[$url]="09-附件/省考/2026/网络图/$name"
    return $imgCache[$url]
  }catch{ $imgCache[$url]=$null; return $null }
}

$totalMat=0
foreach($f in (Get-ChildItem $src -File -Filter '*.md')){
  $name=$f.BaseName
  $region=($regMap.Keys | Where-Object { $name -match $_ } | Select-Object -First 1)
  if(-not $region){ continue }
  $rc=$regMap[$region]
  $bc=''; if($name -match '（([ABC])类）'){ $bc=$Matches[1] }
  $batch= if($bc){"$bc卷"} elseif($name -match '选调'){'选调'} elseif($region -eq '上海'){'上海卷'} else {"$region卷"}
  $paperId="PAPER-$rc-2026-SK-XC" + $(if($bc){"-$bc"}else{''})

  $lines=[IO.File]::ReadAllLines($f.FullName,[Text.Encoding]::UTF8)
  $start=-1
  for($i=0;$i -lt $lines.Count;$i++){ if($lines[$i].Trim() -eq '资料分析'){ $start=$i; break } }
  if($start -lt 0){ continue }

  $blocks=@(); $cur=$null
  for($i=$start+1;$i -lt $lines.Count;$i++){
    $t=$lines[$i].Trim()
    if($t -eq '材料'){ if($cur){$blocks+=$cur}; $cur=[pscustomobject]@{Text=@();Qs=@()}; continue }
    if($t -match '^(\d+题)+$'){ if($cur){ $cur.Qs=[regex]::Matches($t,'\d+') | ForEach-Object { [int]$_.Value } } ; continue }
    if($cur -and $cur.Qs.Count -eq 0 -and $t -ne ''){ $cur.Text += $t }
  }
  if($cur){$blocks+=$cur}

  $matDir=Join-Path $Vault ("04-材料\{0}\2026\省考\行测\{1}" -f $region,$batch)
  New-Item -ItemType Directory -Force -Path $matDir | Out-Null

  $idx=0
  foreach($b in $blocks){
    if($b.Qs.Count -eq 0){ continue }
    $idx++
    $mid="MAT-$rc-2026-XC-{0:d4}" -f $idx
    $ids=@(); $refs=@()
    foreach($q in $b.Qs){
      $qid=if($bc){"$rc-2026-XC$bc-ZL-$('{0:d4}' -f $q)"}else{"$rc-2026-XC-ZL-$('{0:d4}' -f $q)"}
      $qpath=Join-Path $Vault ("02-地区\{0}\2026\省考\行测\{1}\资料分析\{2}.md" -f $region,$batch,$qid)
      if(Test-Path $qpath){
        $ids += $qid
        $qt=[IO.File]::ReadAllText($qpath,[Text.Encoding]::UTF8)
        if($qt -notmatch 'material_id: '){
          $qt=[regex]::Replace($qt,'(?m)^(review_status: )',"material_id: $mid`r`n`$1",1)
          [IO.File]::WriteAllText($qpath,$qt,(New-Object Text.UTF8Encoding($false)))
        }
      }
    }
    if($ids.Count -eq 0){ continue }

    # 正文与图片
    $body=New-Object Text.StringBuilder
    foreach($line in $b.Text){
      $ms=[regex]::Matches($line,'!\[[^\]]*\]\((https?://[^)\s]+)\)')
      foreach($m in $ms){
        $local=SaveImg $m.Groups[1].Value
        if($local){ $line=$line.Replace($m.Value,"![[$local]]"); if($refs -notcontains $local){$refs+=$local} }
      }
      [void]$body.AppendLine($line)
    }

    $sb=New-Object Text.StringBuilder
    [void]$sb.AppendLine('---')
    [void]$sb.AppendLine('schema_version: 1')
    [void]$sb.AppendLine("material_id: $mid")
    [void]$sb.AppendLine("paper_id: $paperId")
    [void]$sb.AppendLine("region: $region")
    [void]$sb.AppendLine("region_code: $rc")
    [void]$sb.AppendLine('year: 2026')
    [void]$sb.AppendLine("source_file: $($f.Name)")
    [void]$sb.AppendLine("batch: $batch")
    [void]$sb.AppendLine('extraction_method: text_layer')
    [void]$sb.AppendLine('asset_refs:')
    foreach($r in $refs){ [void]$sb.AppendLine("- $r") }
    [void]$sb.AppendLine('review_status: approved')
    [void]$sb.AppendLine('distribution_status: approved')
    [void]$sb.AppendLine('question_ids:')
    foreach($q in $ids){ [void]$sb.AppendLine("- $q") }
    [void]$sb.AppendLine('tags:')
    [void]$sb.AppendLine("- 材料/$region")
    [void]$sb.AppendLine('- 年份/2026')
    [void]$sb.AppendLine('- 科目/资料分析')
    [void]$sb.AppendLine('---')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine("# 2026年$region$batch资料分析材料$idx")
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 材料原文')
    [void]$sb.AppendLine('')
    $sb.Append($body.ToString())
    [void]$sb.AppendLine('## 关联题目')
    [void]$sb.AppendLine('')
    foreach($q in $ids){ [void]$sb.AppendLine("- [[$q]]") }
    [IO.File]::WriteAllText((Join-Path $matDir "$mid.md"),$sb.ToString(),(New-Object Text.UTF8Encoding($false)))
    $totalMat++
    if($ids.Count -lt 2){ "  注意 $mid 只关联 $($ids.Count) 题" }
  }
}
"生成材料 $totalMat 份"
