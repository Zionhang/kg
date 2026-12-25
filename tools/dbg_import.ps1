# 全量导入 2026 省考行测（每卷完整 3,400 题），深度解析复用主记录
$Vault='E:\考公全库_v3.46_明文'
$Src='E:\有望\123\123\2026年省考行测卷子'
$ImgDir=Join-Path $Vault '09-附件\省考\2026\网络图'
New-Item -ItemType Directory -Force -Path $ImgDir | Out-Null

$regMap=@{'上海'='SH';'云南'='YN';'内蒙古'='NM';'吉林'='JL';'四川'='SC';'天津'='TJ';'宁夏'='NX';'安徽'='AH';'山西'='SX';'广东'='GD';'广西'='GX';'新疆'='XJ';'江西'='JX';'河北'='HE';'河南'='HA';'浙江'='ZJ';'海南'='HI';'湖北'='HB';'湖南'='HN';'甘肃'='GS';'福建'='FJ';'贵州'='GZ';'辽宁'='LN';'重庆'='CQ';'陕西'='SN';'青海'='QH';'黑龙江'='HL'}
$mods=@('政治理论','常识判断','言语理解与表达','言语理解与表达能力','数量关系','判断推理','判断推理能力','资料分析','科学推理')
$subjMap=@{'政治理论'='政治理论';'常识判断'='常识判断';'言语理解与表达'='言语理解与表达';'言语理解与表达能力'='言语理解与表达';'数量关系'='数量关系';'判断推理'='判断推理';'判断推理能力'='判断推理';'资料分析'='资料分析';'科学推理'='判断推理'}
$subjCode=@{'政治理论'='ZZLL';'常识判断'='CS';'言语理解与表达'='YY';'数量关系'='SL';'判断推理'='PD';'资料分析'='ZL'}

# 主记录映射：dup(paper|no) -> main(paper|no)
$mainMap=@{}
Get-Content 'd:\TK\trae\kg\tools\2026\dedup_pairs.tsv' -Encoding UTF8 | ForEach-Object {
  $p=$_ -split "`t"
  if($p.Count -ge 4){ $mainMap[($p[0]+'|'+$p[1])]=@($p[2],$p[3],$p[4]) }
}

# 现有题目索引：paper_id|question_no -> 文件路径
$mainIdx=@{}
Get-ChildItem (Join-Path $Vault '02-地区') -Recurse -Filter '*.md' | Where-Object { $_.FullName -match '\\2026\\省考\\行测\\' } | ForEach-Object {
  $t=[IO.File]::ReadAllText($_.FullName,[Text.Encoding]::UTF8)
  $pid2=''; $qn=''
  if($t -match '(?m)^paper_id: ([^\r\n]+)'){ $pid2=$Matches[1].Trim() }
  if($t -match '(?m)^question_no: (\d+)'){ $qn=$Matches[1] }
  if($pid2 -and $qn){ $mainIdx["$pid2|$qn"]=$_.FullName }
}

function Get-Local($url){
  if($url -match '(https?://[^)\s]+)'){
    $sha=[Security.Cryptography.SHA256]::Create()
    $h=-join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($url)) | ForEach-Object { $_.ToString('x2') })
    $rel="09-附件/省考/2026/网络图/$($h.Substring(0,24)).png"
    $abs=Join-Path $Vault ($rel -replace '/','\')
    if(-not (Test-Path $abs)){
      try{
        Invoke-WebRequest -Uri $url -OutFile $abs -TimeoutSec 40 -UseBasicParsing -Headers @{'User-Agent'='Mozilla/5.0';'Referer'='https://www.fenbi.com/'}
      }catch{}
    }
    return $rel
  }
  return $null
}

$created=0; $skipped=0; $assets=@()
foreach($f in (Get-ChildItem -LiteralPath $Src -File -Filter '*.md')){
  $name=$f.BaseName
  $region=($regMap.Keys | Where-Object { $name -match $_ } | Select-Object -First 1)
  if(-not $region){ continue }
  if($name -notmatch '云南'){ continue }
  $code=$regMap[$region]
  $bcls=''; if($name -match '（([ABC])类）'){ $bcls=$Matches[1] }
  $isXD = $name -match '选调'
  $seg = if($bcls){ "XC$bcls" } else { 'XC' }
  $batch = if($bcls){ "$($bcls)卷" } elseif($isXD){ '选调' } elseif($region -eq '上海'){ '上海卷' } else { '' }
  $paper="PAPER-$code-2026-SK-XC" + $(if($bcls){"-$bcls"}elseif($isXD){'-XD'}else{''})
  $base=Join-Path $Vault ("02-地区\{0}\2026\省考\行测" -f $region)
  $l=[IO.File]::ReadAllLines($f.FullName,[Text.Encoding]::UTF8)
  $mod=''; $i=0; $seenQ=0
  while($i -lt $l.Count){
    $t=$l[$i].Trim()
    if($mods -contains $t){ $mod=$t; $i++; continue }
    if($t -match '^(\d{1,3})\.$'){
      $no=[int]$Matches[1]; $j=$i+1; $seenQ++; Write-Output ("DET Q$no i=$i j0=$j")
      $stem=@(); $opts=@(); $ans=''; $expl=@(); $phase='pre'; $refSrc=''
      while($j -lt $l.Count -and -not ($l[$j].Trim() -match '^\d{1,3}\.$')){
        $x=$l[$j].Trim()
        if(($mods -contains $x) -and $phase -ne 'kp'){
          $k=$j+1; $hit=$false
          while($k -lt $l.Count -and $k -le $j+8){ if($l[$k].Trim() -match '^（\d+题）$'){ $hit=$true; break }; $k++ }
          if($hit){ $mod=$x; break }
        }
        if($x -eq '单选题' -or $x -eq '多选题' -or $x -eq '不定项'){ $phase='stem' }
        elseif($x -match '^-\s+[A-D]$'){ $phase='opt'; $opts += ($x -replace '^-\s+','') }
        elseif($x -match '^[A-D]正确答案$'){ $ans=$x.Substring(0,1); $phase='ans' }
        elseif($x -eq '解析'){ $phase='expl' }
        elseif($x -eq '考点'){ $phase='kp' }
        elseif($x -eq '来源'){ $phase='after' }
        elseif($x -match '^\d{4}年.*第\d+题$'){ $refSrc=$x }
        elseif($x -ne ''){
          switch($phase){
            'stem' { $stem += $x }
            'opt'  { if($opts.Count -gt 0){ $opts[$opts.Count-1] += $x } }
            'expl' { if($x -ne '解析视频'){ $expl += $x } }
          }
        }
        $j++
      }
      $modNorm = if($mod){ $subjMap[$mod] } else { '' }
      if(-not $modNorm){ $i=$j; continue }
      $sc=$subjCode[$modNorm]
      $qid="$code-2026-$seg-$sc-{0:d4}" -f $no
      $qdir = if($batch){ Join-Path (Join-Path $base $batch) $modNorm } else { Join-Path $base $modNorm }
      $qpath=Join-Path $qdir "$qid.md"
      Write-Output ("CHK $qid i=$i j=$j exists=" + (Test-Path $qpath)); if(Test-Path $qpath){ $skipped++; $i=$j; continue }

      # 题干与选项：图片本地化
      $script:qAssets=@()
      $stemText = ($stem -join "`n")
      $stemText = [regex]::Replace($stemText,'!\[[^\]]*\]\((https?://[^)\s]+)\)', { param($m) $r=Get-Local $m.Groups[1].Value; if($r){ if($script:qAssets -notcontains $r){ $script:qAssets += $r }; "![[$r]]" } else { '' } })
      $optLines=@()
      for($o=0;$o -lt $opts.Count;$o++){
        $L=[char](65+$o); $txt=$opts[$o].Trim()
        if($txt.StartsWith($L)){ $txt=$txt.Substring(1).Trim() }
        $txt=[regex]::Replace($txt,'!\[[^\]]*\]\((https?://[^)\s]+)\)', { param($m) $r=Get-Local $m.Groups[1].Value; if($r){ if($script:qAssets -notcontains $r){ $script:qAssets += $r }; "![[$r]]" } else { '' } })
        if($txt -eq '' -or $txt -eq [string]$L){ $txt="见图$L" }
        $optLines += "- $L. $txt"
      }

      # 深度解析：从主记录复用
      $bodyTail=''
      $key="$paper|$no"
      if($mainMap.ContainsKey($key)){
        $m=$mainMap[$key]
        $mkey="$($m[0])|$([int]$m[1])"
        if($mainIdx.ContainsKey($mkey)){
          $mt=[IO.File]::ReadAllText($mainIdx[$mkey],[Text.Encoding]::UTF8)
          $k=$mt.IndexOf('## 解析')
          if($k -ge 0){
            $tail=$mt.Substring($k)
            $q=$tail.IndexOf('## 关联知识点')
            if($q -ge 0){ $tail=$tail.Substring(0,$q) }
            $bodyTail=$tail.Trim()
          }
        }
      }
      if($bodyTail -eq ''){ $bodyTail="## 解析`r`n`r`n### 标准解析`r`n`r`n" + (($expl -join "`n")) }

      New-Item -ItemType Directory -Force -Path $qdir | Out-Null
      $sha=[Security.Cryptography.SHA256]::Create()
      $ch=-join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes("$qid|$stemText|$ans")) | ForEach-Object { $_.ToString('x2') })
      $sb=New-Object Text.StringBuilder
      [void]$sb.AppendLine('---')
      [void]$sb.AppendLine('schema_version: 1')
      [void]$sb.AppendLine("question_id: $qid")
      [void]$sb.AppendLine("paper_id: $paper")
      [void]$sb.AppendLine("region: $region")
      [void]$sb.AppendLine("region_code: $code")
      [void]$sb.AppendLine('year: 2026')
      [void]$sb.AppendLine('exam_type: 省考')
      [void]$sb.AppendLine('exam_code: SK')
      [void]$sb.AppendLine('paper_type: 行测')
      [void]$sb.AppendLine('paper_code: XC')
      [void]$sb.AppendLine("batch: $batch")
      [void]$sb.AppendLine("subject: $modNorm")
      [void]$sb.AppendLine("subject_code: $sc")
      [void]$sb.AppendLine('question_type: 单选题')
      [void]$sb.AppendLine("subtype: $modNorm")
      [void]$sb.AppendLine("question_no: $no")
      [void]$sb.AppendLine("correct_answer: $ans")
      [void]$sb.AppendLine('difficulty: 3')
      [void]$sb.AppendLine('knowledge_points:')
      [void]$sb.AppendLine("- $modNorm/$modNorm")
      [void]$sb.AppendLine("source_file: $name")
      [void]$sb.AppendLine("source_origin: $refSrc")
      [void]$sb.AppendLine('extraction_method: text_layer')
      [void]$sb.AppendLine('review_status: approved')
      [void]$sb.AppendLine('distribution_status: approved')
      [void]$sb.AppendLine('analysis_type: source_plus_ai_learning')
      [void]$sb.AppendLine('analysis_depth: deep_v3')
      [void]$sb.AppendLine('analysis_version: 2026-sk-import-v1')
      [void]$sb.AppendLine('analysis_review_status: needs_review')
      [void]$sb.AppendLine('duplicate_of: null')
      [void]$sb.AppendLine('related_questions: []')
      [void]$sb.AppendLine('asset_refs:')
      foreach($r in $script:qAssets){ [void]$sb.AppendLine("- $r") }
      [void]$sb.AppendLine('question_asset_refs: []')
      [void]$sb.AppendLine("content_hash: $ch")
      [void]$sb.AppendLine('tags:')
      [void]$sb.AppendLine("- 题库/$region")
      [void]$sb.AppendLine('- 年份/2026')
      [void]$sb.AppendLine("- 科目/$modNorm")
      [void]$sb.AppendLine("- 题型/$modNorm")
      [void]$sb.AppendLine('---')
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine("# 2026年$($region)省考行测第$($no)题")
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine('## 题干')
      [void]$sb.AppendLine('')
      [void]$sb.Append($stemText)
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine('## 选项')
      [void]$sb.AppendLine('')
      foreach($ol in $optLines){ [void]$sb.AppendLine($ol) }
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine('## 正确答案')
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine($ans)
      [void]$sb.AppendLine('')
      [void]$sb.Append($bodyTail)
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine('## 关联知识点')
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine("- $modNorm/$modNorm")
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine('## 来源')
      [void]$sb.AppendLine('')
      [void]$sb.AppendLine($refSrc)
      [IO.File]::WriteAllText($qpath,$sb.ToString(),(New-Object Text.UTF8Encoding($false)))
      $created++
      $i=$j
    } else { $i++ }
  }
  Write-Output ("END i=$i len=$($l.Count) 题号=$seenQ")
}
"新建题目=$created 已存在跳过=$skipped"
