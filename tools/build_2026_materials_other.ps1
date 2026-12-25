# 为 2026 省考中「资料分析以外」的材料题组（政治理论/言语篇章/判断一拖多）补建材料并回填
$Vault='E:\考公全库_v3.46_明文'
$src='E:\有望\123\123\2026年省考行测卷子'
$regMap=@{'上海'='SH';'云南'='YN';'内蒙古'='NM';'吉林'='JL';'四川'='SC';'天津'='TJ';'宁夏'='NX';'安徽'='AH';'山西'='SX';'广东'='GD';'广西'='GX';'新疆'='XJ';'江西'='JX';'河北'='HE';'河南'='HA';'浙江'='ZJ';'海南'='HI';'湖北'='HB';'湖南'='HN';'甘肃'='GS';'福建'='FJ';'贵州'='GZ';'辽宁'='LN';'重庆'='CQ';'陕西'='SN';'青海'='QH';'黑龙江'='HL'}
$allMods=@('政治理论','常识判断','言语理解与表达','言语理解与表达能力','数量关系','判断推理','判断推理能力','资料分析','科学推理')
$codeMap=@{'政治理论'='ZZLL';'常识判断'='CS';'言语理解与表达'='YY';'言语理解与表达能力'='YY';'数量关系'='SL';'判断推理'='PD';'判断推理能力'='PD';'科学推理'='PD'}
$dirMap=@{'言语理解与表达能力'='言语理解与表达';'判断推理能力'='判断推理';'科学推理'='判断推理'}
$imgDir=Join-Path $Vault '09-附件\省考\2026\网络图'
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

$total=0
foreach($f in (Get-ChildItem $src -File -Filter '*.md')){
  $name=$f.BaseName
  $region=$regMap.Keys | Where-Object { $name -match $_ } | Select-Object -First 1
  if(-not $region){ continue }
  $code=$regMap[$region]
  $bc=''; if($name -match '（([ABC])类）'){ $bc=$Matches[1] }
  $batch= if($bc){"$($bc)卷"} elseif($name -match '选调'){'选调'} elseif($region -eq '上海'){'上海卷'} else {''}
  $seg= if($bc){"XC$bc"} else {'XC'}

  $qbase=Join-Path $Vault ("02-地区\{0}\2026\省考\行测" -f $region)
  $matRoot=Join-Path $Vault ("04-材料\{0}\2026\省考\行测" -f $region)
  if($batch -ne ''){
    if(Test-Path (Join-Path $qbase $batch)){ $qbase=Join-Path $qbase $batch }
    if(Test-Path (Join-Path $matRoot $batch)){ $matRoot=Join-Path $matRoot $batch }
  }
  if(-not (Test-Path $qbase)){ continue }

  # 现有材料的最大编号
  $maxIdx=0
  Get-ChildItem $matRoot -Filter "MAT-$($code)-2026-$($seg)-*.md" -ErrorAction SilentlyContinue | ForEach-Object {
    if($_.BaseName -match '-(\d{4})$' -and [int]$Matches[1] -gt $maxIdx){ $maxIdx=[int]$Matches[1] }
  }

  $lines=[IO.File]::ReadAllLines($f.FullName,[Text.Encoding]::UTF8)
  $paperAdded=@()
  for($s=0;$s -lt $lines.Count;$s++){
    $mod=$lines[$s].Trim()
    if($allMods -notcontains $mod){ continue }
    if($mod -eq '资料分析'){ continue }
    $modDir = if($dirMap.ContainsKey($mod)){$dirMap[$mod]}else{$mod}
    $subjCode=$codeMap[$mod]
    $qdir=Join-Path $qbase $modDir
    if(-not (Test-Path $qdir)){ continue }

    $end=$lines.Count
    for($i=$s+1;$i -lt $lines.Count;$i++){ if($allMods -contains $lines[$i].Trim()){ $end=$i; break } }

    $blocks=@(); $cur=$null
    for($i=$s+1;$i -lt $end;$i++){
      $t=$lines[$i].Trim()
      if($t -eq '材料'){ if($cur){$blocks+=$cur}; $cur=[pscustomobject]@{Text=@();Qs=@()}; continue }
      if($t -match '^(\d+题)+$'){ if($cur -and $cur.Qs.Count -eq 0){ $cur.Qs=[regex]::Matches($t,'\d+') | ForEach-Object { [int]$_.Value } }; continue }
      if($cur -and $cur.Qs.Count -eq 0 -and $t -ne ''){ $cur.Text += $t }
    }
    if($cur){ $blocks+=$cur }
    $s=$end-1

    foreach($b in $blocks){
      if($b.Qs.Count -eq 0){ continue }
      $existing=@()
      foreach($q in $b.Qs){
        $qid="$($code)-2026-$($seg)-$($subjCode)-{0:d4}" -f $q
        if(Test-Path (Join-Path $qdir "$qid.md")){ $existing += $qid }
      }
      if($existing.Count -eq 0){ continue }
      $maxIdx++
      $mid="MAT-$($code)-2026-$($seg)-{0:d4}" -f $maxIdx
      $refs=@()
      foreach($qid in $existing){
        $qpath=Join-Path $qdir "$qid.md"
        $qt=[IO.File]::ReadAllText($qpath,[Text.Encoding]::UTF8).TrimStart([char]0xFEFF)
        $m=[regex]::Match($qt,'(?s)^(---\r?\n)(.*?)(\r?\n---)')
        if($m.Success){
          $fm=$m.Groups[2].Value
          $fm=[regex]::Replace($fm,'(?m)^material_id: .*\r?\n','')
          if($fm -match '(?m)^review_status: '){ $fm=[regex]::Replace($fm,'(?m)^(review_status: )',"material_id: $mid`r`n`$1",1) }
          else { $fm=$fm+"`r`n"+"material_id: $mid" }
          $qt=$m.Groups[1].Value+$fm+$m.Groups[3].Value+$qt.Substring($m.Index+$m.Length)
        }
        $qt=[regex]::Replace($qt,'(?m)^(## 题干)(?:\r?\n)+(?:!\[\[MAT-[^\]]+\]\](?:\r?\n)+)?', "`$1`r`n`r`n![[$mid]]`r`n`r`n",1)
        [IO.File]::WriteAllText($qpath,$qt,(New-Object Text.UTF8Encoding($false)))
      }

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
      New-Item -ItemType Directory -Force -Path $matRoot | Out-Null
      $sb=New-Object Text.StringBuilder
      [void]$sb.AppendLine('---')
      [void]$sb.AppendLine("material_id: $mid")
      [void]$sb.AppendLine("region: $region")
      [void]$sb.AppendLine("region_code: $code")
      [void]$sb.AppendLine('year: 2026')
      [void]$sb.AppendLine("source_file: $($f.Name)")
      [void]$sb.AppendLine("batch: $batch")
      [void]$sb.AppendLine("subject: $mod")
      [void]$sb.AppendLine('extraction_method: text_layer')
      [void]$sb.AppendLine('asset_refs:')
      foreach($r in $refs){ [void]$sb.AppendLine("- $r") }
      [void]$sb.AppendLine('review_status: approved')
      [void]$sb.AppendLine('distribution_status: approved')
      [void]$sb.AppendLine('question_ids:')
      foreach($qid in $existing){ [void]$sb.AppendLine("- $qid") }
      [void]$sb.AppendLine('tags:')
      [void]$sb.AppendLine("- 材料/$region")
      [void]$sb.AppendLine('- 年份/2026')
      [void]$sb.AppendLine("- 科目/$($dirMap[$mod])")
      [void]$sb.AppendLine('---')
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine("# 2026年$($region)$($batch)$($modDir)材料")
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine('## 材料正文')
      [void]$sb.AppendLine('')
      [void]$sb.Append($body.ToString())
      [void]$sb.AppendLine('## 关联题目')
      [void]$sb.AppendLine('')
      foreach($qid in $existing){ [void]$sb.AppendLine("- [[$qid]]") }
      [IO.File]::WriteAllText((Join-Path $matRoot "$mid.md"),$sb.ToString(),(New-Object Text.UTF8Encoding($false)))
      $paperAdded += $mid
      $total++
      "生成 $mid ($mod) -> $($existing -join ', ')"
    }
  }

  if($paperAdded.Count -gt 0){
    $noteDir=Join-Path $Vault ("05-试卷\{0}\2026" -f $region)
    if(Test-Path $noteDir){
      foreach($n in (Get-ChildItem $noteDir -Filter 'PAPER-*.md')){
        $h=Get-Content -Encoding UTF8 $n.FullName -TotalCount 12
        $b=(($h | Where-Object { $_ -match '^batch: ' }) -replace '^batch: ','').Trim()
        if($b -ne $batch){ continue }
        $pl=[IO.File]::ReadAllLines($n.FullName,[Text.Encoding]::UTF8)
        $out=@(); $state=0; $skip=$false; $mids=@()
        foreach($l in $pl){
          if($state -eq 0 -and $l -eq '---'){ $state=1; $out+=$l; continue }
          if($state -eq 1 -and $l -eq '---'){
            $out+='material_ids:'
            foreach($x in ($mids + $paperAdded | Select-Object -Unique)){ $out+="- $x" }
            $out+=$l; $state=2; continue
          }
          if($state -eq 1){
            if($skip){
              if($l -match '^- '){ if($l -match '^- (MAT-[^\r\n]+)'){ $mids+=$Matches[1] }; continue }
              else { $skip=$false }
            }
            if($l -match '^material_ids:'){ $skip=$true; continue }
            if($l -match '^- (MAT-[^\r\n]+)'){ $mids+=$Matches[1]; continue }
          }
          $out+=$l
        }
        [IO.File]::WriteAllText($n.FullName,($out -join "`r`n"),(New-Object Text.UTF8Encoding($false)))
        "更新试卷笔记 $($n.Name) 材料=$((($mids + $paperAdded) | Select-Object -Unique).Count)"
      }
    }
  }
}
"补充生成材料 $total 份"
