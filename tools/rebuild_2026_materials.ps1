# 重建 2026 省考行测「资料分析」材料：按源卷材料块切分，回填 material_id 并在题干嵌入材料
$Vault='E:\考公全库_v3.46_明文'
$src='E:\有望\123\123\2026年省考行测卷子'
$imgDir=Join-Path $Vault '09-附件\省考\2026\网络图'
New-Item -ItemType Directory -Force -Path $imgDir | Out-Null

$regMap=@{'上海'='SH';'云南'='YN';'内蒙古'='NM';'吉林'='JL';'四川'='SC';'天津'='TJ';'宁夏'='NX';'安徽'='AH';'山西'='SX';'广东'='GD';'广西'='GX';'新疆'='XJ';'江西'='JX';'河北'='HE';'河南'='HA';'浙江'='ZJ';'海南'='HI';'湖北'='HB';'湖南'='HN';'甘肃'='GS';'福建'='FJ';'贵州'='GZ';'辽宁'='LN';'重庆'='CQ';'陕西'='SN';'青海'='QH';'黑龙江'='HL'}
$mods=@('政治理论','常识判断','言语理解与表达','数量关系','判断推理','资料分析','科学推理')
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

# 清空旧的 2026 行测材料
Get-ChildItem (Join-Path $Vault '04-材料') -Recurse -Filter 'MAT-*-2026-XC*-*.md' -ErrorAction SilentlyContinue |
  Where-Object { $_.FullName -match '\\2026\\省考\\行测\\' } | Remove-Item -Force
"已清空旧材料"

$totalMat=0; $summary=@()
foreach($f in (Get-ChildItem $src -File -Filter '*.md')){
  $name=$f.BaseName
  $region=$regMap.Keys | Where-Object { $name -match $_ } | Select-Object -First 1
  if(-not $region){ continue }
  $code=$regMap[$region]
  "PAPER $name => $region/$code"
  $bc=''; if($name -match '（([ABC])类）'){ $bc=$Matches[1] }
  $batch= if($bc){"$($bc)卷"} elseif($name -match '选调'){'选调'} elseif($region -eq '上海'){'上海卷'} else {''}
  $seg= if($bc){"XC$bc"} else {'XC'}

  # 题目目录
  $qbase=Join-Path $Vault ("02-地区\{0}\2026\省考\行测" -f $region)
  $qdir=Join-Path $qbase '资料分析'; $matDir=Join-Path $Vault ("04-材料\{0}\2026\省考\行测" -f $region)
  if($batch -ne '' -and (Test-Path (Join-Path $qbase "$batch\资料分析"))){
    $qdir=Join-Path $qbase "$batch\资料分析"
    $matDir=Join-Path $Vault ("04-材料\{0}\2026\省考\行测\{1}" -f $region,$batch)
  }
  if(-not (Test-Path $qdir)){ continue }

  # 试卷笔记
  $paperId=''; $paperPath=''
  $fallbackSuffix=''; if($bc){$fallbackSuffix="-$bc"} elseif($batch -eq '选调'){$fallbackSuffix='-XD'}
  $paperId="PAPER-$($code)-2026-SK-XC$($fallbackSuffix)"
  $noteDir=Join-Path $Vault ("05-试卷\{0}\2026" -f $region)
  if(Test-Path $noteDir){
    foreach($n in (Get-ChildItem $noteDir -Filter 'PAPER-*.md')){
      $h=Get-Content -Encoding UTF8 $n.FullName -TotalCount 12
      $b=(($h | Where-Object { $_ -match '^batch: ' }) -replace '^batch: ','').Trim()
      if($b -eq $batch){ $paperId=(($h | Where-Object { $_ -match '^paper_id: ' }) -replace '^paper_id: ','').Trim(); $paperPath=$n.FullName; break }
    }
  }

  $lines=[IO.File]::ReadAllLines($f.FullName,[Text.Encoding]::UTF8)
  $start=-1
  for($i=0;$i -lt $lines.Count;$i++){ if($lines[$i].Trim() -eq '资料分析'){ $start=$i; break } }
  if($start -lt 0){ continue }
  $end=$lines.Count
  for($i=$start+1;$i -lt $lines.Count;$i++){
    $t=$lines[$i].Trim()
    if($mods -contains $t){ $end=$i; break }
  }

  $blocks=@(); $cur=$null
  for($i=$start+1;$i -lt $end;$i++){
    $t=$lines[$i].Trim()
    if($t -eq '材料'){ if($cur){$blocks+=$cur}; $cur=[pscustomobject]@{Text=@();Qs=@()}; continue }
    if($t -match '^(\d+题)+$'){ if($cur){ $cur.Qs=[regex]::Matches($t,'\d+') | ForEach-Object { [int]$_.Value } }; continue }
    if($cur -and $cur.Qs.Count -eq 0 -and $t -ne ''){ $cur.Text += $t }
  }
  if($cur){ $blocks+=$cur }

  New-Item -ItemType Directory -Force -Path $matDir | Out-Null
  $idx=0; $paperMids=@()
  foreach($b in $blocks){
    $idx++
    if($b.Qs.Count -eq 0){ continue }
    $mid="MAT-$($code)-2026-$($seg)-{0:d4}" -f $idx
    $ids=@(); $refs=@()
    foreach($q in $b.Qs){
      $qid="$($code)-2026-$($seg)-ZL-{0:d4}" -f $q
      $qpath=Join-Path $qdir "$qid.md"
      if(-not (Test-Path $qpath)){ continue }
      $ids += $qid
      $qt=[IO.File]::ReadAllText($qpath,[Text.Encoding]::UTF8)
      $qt=$qt.TrimStart([char]0xFEFF)
      # 重写 frontmatter 的 material_id
      $m=[regex]::Match($qt,'(?s)^(---\r?\n)(.*?)(\r?\n---)')
      if($m.Success){
        $fm=$m.Groups[2].Value
        $fm=[regex]::Replace($fm,'(?m)^material_id: .*\r?\n','')
        if($fm -match '(?m)^review_status: '){
          $fm=[regex]::Replace($fm,'(?m)^(review_status: )',"material_id: $mid`r`n`$1",1)
        } else {
          $fm=$fm+"`r`n"+"material_id: $mid"
        }
        $qt=$m.Groups[1].Value+$fm+$m.Groups[3].Value+$qt.Substring($m.Index+$m.Length)
      }
      # 题干顶部嵌入材料
      $qt=[regex]::Replace($qt,'(?m)^(## 题干)(?:\r?\n)+(?:!\[\[MAT-[^\]]+\]\](?:\r?\n)+)?', "`$1`r`n`r`n![[$mid]]`r`n`r`n",1)
      [IO.File]::WriteAllText($qpath,$qt,(New-Object Text.UTF8Encoding($false)))
    }
    if($ids.Count -eq 0){ continue }

    $body=New-Object Text.StringBuilder
    foreach($line in $b.Text){
      $ms=[regex]::Matches($line,'!\[[^\]]*\]\((https?://[^)\s]+)\)')
      foreach($mm in $ms){
        $local=SaveImg $mm.Groups[1].Value
        if($local){ $line=$line.Replace($mm.Value,"![[$local]]"); if($refs -notcontains $local){$refs+=$local} }
      }
      [void]$body.AppendLine($line)
      [void]$body.AppendLine('')
    }

    $sb=New-Object Text.StringBuilder
    [void]$sb.AppendLine('---')
    [void]$sb.AppendLine('schema_version: 1')
    [void]$sb.AppendLine("material_id: $mid")
    [void]$sb.AppendLine("paper_id: $paperId")
    [void]$sb.AppendLine("region: $region")
    [void]$sb.AppendLine("region_code: $code")
    [void]$sb.AppendLine('year: 2026')
    [void]$sb.AppendLine("source_file: $($f.Name)")
    [void]$sb.AppendLine("batch: $batch")
    [void]$sb.AppendLine('extraction_method: text_layer')
    [void]$sb.AppendLine('asset_refs:')
    foreach($r in $refs){ [void]$sb.AppendLine("- $r") }
    [void]$sb.AppendLine('review_status: approved')
    [void]$sb.AppendLine('distribution_status: approved')
    [void]$sb.AppendLine('question_ids:')
    foreach($qq in $ids){ [void]$sb.AppendLine("- $qq") }
    [void]$sb.AppendLine('tags:')
    [void]$sb.AppendLine("- 材料/$region")
    [void]$sb.AppendLine('- 年份/2026')
    [void]$sb.AppendLine('- 科目/资料分析')
    [void]$sb.AppendLine('---')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine("# 2026年$($region)$($batch)资料分析材料$idx")
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 材料正文')
    [void]$sb.AppendLine('')
    [void]$sb.Append($body.ToString())
    [void]$sb.AppendLine('## 关联题目')
    [void]$sb.AppendLine('')
    foreach($qq in $ids){ [void]$sb.AppendLine("- [[$qq]]") }
    [IO.File]::WriteAllText((Join-Path $matDir "$mid.md"),$sb.ToString(),(New-Object Text.UTF8Encoding($false)))
    $paperMids += $mid
    $totalMat++
    if($ids.Count -lt 2){ $summary += "$mid 只关联 $($ids.Count) 题" }
  }

  # 回填试卷笔记：material_ids + 标题
  if($paperPath -ne ''){
    $examWord = if($region -match '^(上海|北京|天津|重庆)$'){'市考'}else{'省考'}
    $batchLabel = if($batch -ne ''){$batch}else{"$($region)卷"}
    $title="2026年$($region)$($examWord)《行测》$($batchLabel)"
    $pl=[IO.File]::ReadAllLines($paperPath,[Text.Encoding]::UTF8)
    $out=@(); $state=0; $skipMat=$false; $insertedMat=$false; $titleFixed=$false
    foreach($l in $pl){
      if($state -eq 0 -and $l -eq '---'){ $state=1; $out+=$l; continue }
      if($state -eq 1 -and $l -eq '---'){
        if(-not $insertedMat){ $out+='material_ids:'; foreach($pm in $paperMids){ $out+="- $pm" }; $insertedMat=$true }
        $out+=$l; $state=2; continue
      }
      if($state -eq 1){
        if($skipMat){ if($l -match '^- '){ continue } else { $skipMat=$false } }
        if($l -match '^material_ids:'){ $skipMat=$true; continue }
        if($l -match '^title: '){ $out+="title: $title"; continue }
        $out+=$l; continue
      }
      if($state -eq 2 -and -not $titleFixed -and $l -match '^# '){ $out+="# $title"; $titleFixed=$true; continue }
      $out+=$l
    }
    [IO.File]::WriteAllText($paperPath,($out -join "`r`n"),(New-Object Text.UTF8Encoding($false)))
  }
}
"生成材料 $totalMat 份"
$summary | ForEach-Object { "  注意: $_" }
