# 将 2026 省考主记录 + 深度解析合成为题库 md
$Vault = 'E:\考公全库_v3.46_明文'
$Work  = 'd:\TK\trae\kg\tools\2026'
$recs = Get-Content "$Work\batches\main_records.json" -Encoding UTF8 -Raw | ConvertFrom-Json

# 考点映射表
$map = @{}
foreach ($line in (Get-Content "$Work\kp_mapping.tsv" -Encoding UTF8 | Select-Object -Skip 1)) {
  $p = $line -split "`t"
  if ($p.Count -ge 5 -and $p[4] -ne '—') { $map[$p[0]] = $p[4] }
}

# 深度解析：seq -> 五个栏目
$deep = @{}
foreach ($f in (Get-ChildItem "$Work\deep" -Filter 'deep_*.md' | Sort-Object Name)) {
  $t = [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8)
  foreach ($blk in ($t -split '(?m)^## seq=')) {
    if ($blk -notmatch '^\d+') { continue }
    $seq = [int]([regex]::Match($blk, '^(\d+)').Groups[1].Value)
    $sec = @{}
    foreach ($m in [regex]::Matches($blk, '(?ms)^### (.+?)\r?\n(.*?)(?=^### |\z)')) {
      $sec[$m.Groups[1].Value.Trim()] = $m.Groups[2].Value.Trim()
    }
    $deep[$seq] = $sec
  }
}

$codeMap = @{ '政治理论'='ZZLL'; '常识判断'='CS'; '言语理解与表达'='YY'; '数量关系'='SL'; '判断推理'='PD'; '资料分析'='ZL' }
$folder  = @{ '政治理论'='政治理论'; '常识判断'='常识判断'; '言语理解与表达'='言语理解与表达'; '数量关系'='数量关系'; '判断推理'='判断推理'; '资料分析'='资料分析' }

function BatchName($src, $region) {
  if ($src -match '（([ABC])类）') { return "$($Matches[1])卷" }
  if ($src -match '选调') { return '选调' }
  if ($region -eq '上海') { return '上海卷' }
  return "$region卷"
}

$made = 0; $papers = @{}; $missDeep = @()
foreach ($r in $recs) {
  $sc = $codeMap[$r.mod]; if (-not $sc) { $sc = 'QT' }
  $id = "{0}-2026-XC-{1}-{2:d4}" -f $r.region_code_fix, $sc, $r.no
  $id = "{0}-2026-XC-{1}-{2:d4}" -f ($r.paper -replace '^PAPER-(\w+)-2026.*$','$1'), $sc, $r.no
  $bname = BatchName $r.source $r.region
  $dir = Join-Path $Vault ("02-地区\{0}\2026\省考\行测\{1}\{2}" -f $r.region, $bname, $folder[$r.mod])
  New-Item -ItemType Directory -Force -Path $dir | Out-Null

  # 知识点
  $kps = New-Object System.Collections.ArrayList
  foreach ($k in ($r.kp -split '/')) {
    $k = $k.Trim(); if ($k -eq '') { continue }
    if ($map.ContainsKey($k)) { if (-not $kps.Contains($map[$k])) { [void]$kps.Add($map[$k]) } }
  }
  if ($kps.Count -eq 0) { [void]$kps.Add("$($r.mod)/$($r.mod)") }

  $d = $deep[[int]$r.seq]; if (-not $d) { $missDeep += $r.seq; $d = @{} }

  $hash = [Security.Cryptography.SHA256]::Create()
  $bytes = [Text.Encoding]::UTF8.GetBytes(($r.stem + ($r.opts -join '') + $r.ans))
  $sha = -join ($hash.ComputeHash($bytes) | ForEach-Object { $_.ToString('x2') })

  $sb = New-Object Text.StringBuilder
  [void]$sb.AppendLine('---')
  [void]$sb.AppendLine('schema_version: 1')
  [void]$sb.AppendLine("question_id: $id")
  [void]$sb.AppendLine("paper_id: $($r.paper)")
  [void]$sb.AppendLine("region: $($r.region)")
  [void]$sb.AppendLine("year: 2026")
  [void]$sb.AppendLine('exam_type: 省考')
  [void]$sb.AppendLine('exam_code: SK')
  [void]$sb.AppendLine('paper_type: 行测')
  [void]$sb.AppendLine('paper_code: XC')
  [void]$sb.AppendLine("batch: $bname")
  [void]$sb.AppendLine("subject: $($r.mod)")
  [void]$sb.AppendLine("subject_code: $sc")
  [void]$sb.AppendLine('question_type: 单选题')
  [void]$sb.AppendLine("subtype: $($r.subtype)")
  [void]$sb.AppendLine("question_no: $($r.no)")
  [void]$sb.AppendLine("correct_answer: $($r.ans)")
  [void]$sb.AppendLine('difficulty: 3')
  [void]$sb.AppendLine('knowledge_points:')
  foreach ($k in $kps) { [void]$sb.AppendLine("- $k") }
  [void]$sb.AppendLine("source_file: $($r.source)")
  [void]$sb.AppendLine("source_origin: $($r.ref_src)")
  [void]$sb.AppendLine('extraction_method: text_layer')
  [void]$sb.AppendLine('review_status: approved')
  [void]$sb.AppendLine('distribution_status: approved')
  [void]$sb.AppendLine('analysis_type: source_plus_ai_learning')
  [void]$sb.AppendLine('analysis_depth: deep_v3')
  [void]$sb.AppendLine('analysis_version: 2026-sk-import-v1')
  [void]$sb.AppendLine('analysis_review_status: needs_review')
  [void]$sb.AppendLine('duplicate_of: null')
  [void]$sb.AppendLine('related_questions: []')
  [void]$sb.AppendLine('asset_refs: []')
  [void]$sb.AppendLine('question_asset_refs: []')
  [void]$sb.AppendLine("content_hash: $sha")
  [void]$sb.AppendLine('tags:')
  [void]$sb.AppendLine("- 题库/$($r.region)")
  [void]$sb.AppendLine('- 年份/2026')
  [void]$sb.AppendLine("- 科目/$($r.mod)")
  [void]$sb.AppendLine("- 题型/$($r.subtype)")
  [void]$sb.AppendLine('---')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine("# 2026年$($r.region)省考行测第$($r.no)题")
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('## 题干')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine($r.stem)
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('## 选项')
  [void]$sb.AppendLine('')
  $letters = @('A','B','C','D','E','F')
  for ($i=0; $i -lt $r.opts.Count; $i++) {
    [void]$sb.AppendLine("- $($letters[$i])")
    [void]$sb.AppendLine("  $($r.opts[$i])")
  }
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('## 正确答案')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine($r.ans)
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('## 解析')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('### 标准解析')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine($r.expl)
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('### 考点定位')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine($r.kp)
  [void]$sb.AppendLine('')
  foreach ($s in @('题干抓手','完整推理链','最快且稳妥的解法','选项复盘','举一反三')) {
    [void]$sb.AppendLine("### $s")
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine([string]$d[$s])
    [void]$sb.AppendLine('')
  }
  [void]$sb.AppendLine('## 关联知识点')
  [void]$sb.AppendLine('')
  foreach ($k in $kps) { [void]$sb.AppendLine("- $k") }
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('## 来源')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine($r.ref_src)

  [IO.File]::WriteAllText((Join-Path $dir "$id.md"), $sb.ToString(), (New-Object Text.UTF8Encoding($false)))
  $made++

  if (-not $papers.ContainsKey($r.paper)) { $papers[$r.paper] = New-Object System.Collections.ArrayList }
  if (-not $papers[$r.paper].Contains($id)) { [void]$papers[$r.paper].Add($id) }
}
Write-Output "写入题目 $made 篇，试卷 $($papers.Count) 份，缺解析 $($missDeep.Count) 条"

# 试卷笔记
foreach ($pid2 in $papers.Keys) {
  $ids = $papers[$pid2]
  $sample = $recs | Where-Object { $_.paper -eq $pid2 } | Select-Object -First 1
  $bname = BatchName $sample.source $sample.region
  $pdir = Join-Path $Vault ("05-试卷\{0}\2026" -f $sample.region)
  New-Item -ItemType Directory -Force -Path $pdir | Out-Null
  $sb = New-Object Text.StringBuilder
  [void]$sb.AppendLine('---')
  [void]$sb.AppendLine('schema_version: 1')
  [void]$sb.AppendLine("paper_id: $pid2")
  [void]$sb.AppendLine("title: 2026年$($sample.region)省考行测（$bname）")
  [void]$sb.AppendLine("region: $($sample.region)")
  [void]$sb.AppendLine('year: 2026')
  [void]$sb.AppendLine('exam_type: 省考')
  [void]$sb.AppendLine('paper_type: 行测')
  [void]$sb.AppendLine("batch: $bname")
  [void]$sb.AppendLine("question_count: $($ids.Count)")
  [void]$sb.AppendLine('review_status: approved')
  [void]$sb.AppendLine('question_ids:')
  foreach ($q in $ids) { [void]$sb.AppendLine("- $q") }
  [void]$sb.AppendLine('material_ids: []')
  [void]$sb.AppendLine('---')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine("# 2026年$($sample.region)省考行测（$bname）")
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine("共 $($ids.Count) 题。")
  [IO.File]::WriteAllText((Join-Path $pdir "$pid2.md"), $sb.ToString(), (New-Object Text.UTF8Encoding($false)))
}
Write-Output "试卷笔记完成"
