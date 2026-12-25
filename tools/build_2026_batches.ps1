# 提取 1060 条主记录全文，按 50 题一批切分，供深度解析生成
$src = 'E:\有望\123\123\2026年省考行测卷子'
$outDir = 'd:\TK\trae\kg\tools\2026\batches'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$regionMap = @{
 '上海'='SH';'云南'='YN';'内蒙古'='NM';'吉林'='JL';'四川'='SC';'天津'='TJ';'宁夏'='NX';'安徽'='AH';'山西'='SX';
 '广东'='GD';'广西'='GX';'新疆'='XJ';'江西'='JX';'河北'='HE';'河南'='HA';'浙江'='ZJ';'海南'='HI';'湖北'='HB';
 '湖南'='HN';'甘肃'='GS';'福建'='FJ';'贵州'='GZ';'辽宁'='LN';'重庆'='CQ';'陕西'='SN';'青海'='QH';'黑龙江'='HL'
}
$mods = @('政治理论','常识判断','言语理解与表达','言语理解与表达能力','数量关系','判断推理','判断推理能力','资料分析','科学推理')

$all = New-Object System.Collections.ArrayList
foreach ($f in (Get-ChildItem -LiteralPath $src -File -Filter '*.md')) {
  $name = $f.BaseName
  $region = ($regionMap.Keys | Where-Object { $name -match $_ } | Select-Object -First 1)
  $code = if ($region) { $regionMap[$region] } else { 'XX' }
  $batch = ''
  if ($name -match '（([ABC])类）') { $batch = $Matches[1] } elseif ($name -match '选调') { $batch = 'XD' }
  $pid2 = "PAPER-$code-2026-SK-XC" + $(if ($batch) { "-$batch" } else { '' })

  $l = [IO.File]::ReadAllLines($f.FullName, [Text.Encoding]::UTF8)
  $mod = ''; $i = 0
  while ($i -lt $l.Count) {
    $t = $l[$i].Trim()
    if ($mods -contains $t) { $mod = $t; $i++; continue }
    if ($t -match '^(\d{1,3})\.$') {
      $no = [int]$Matches[1]
      $j = $i + 1; $stem = @(); $opts = @(); $ans = ''; $expl = @(); $kp = ''; $refSrc = ''
      $phase = 'pre'
      while ($j -lt $l.Count -and -not ($l[$j].Trim() -match '^\d{1,3}\.$')) {
        $x = $l[$j].Trim()
        if (($mods -contains $x) -and $phase -ne 'kp') {
          $k = $j + 1; $hit = $false
          while ($k -lt $l.Count -and $k -le $j + 8) { if ($l[$k].Trim() -match '^（\d+题）$') { $hit = $true; break }; $k++ }
          if ($hit) { $mod = $x; break }
        }
        if ($x -eq '单选题') { $phase = 'stem' }
        elseif ($x -match '^-\s+[A-D]$') { $phase = 'opt'; $opts += ($x -replace '^-\s+', '') }
        elseif ($x -match '^[A-D]正确答案$') { $ans = $x.Substring(0,1); $phase = 'ans' }
        elseif ($x -eq '解析') { $phase = 'expl' }
        elseif ($x -eq '考点') { $phase = 'kp' }
        elseif ($x -eq '来源') { $phase = 'after' }
        elseif ($x -match '^\d{4}年.*第\d+题$') { $refSrc = $x }
        elseif ($x -ne '') {
          switch ($phase) {
            'stem' { $stem += $x }
            'opt'  { if ($opts.Count -gt 0) { $opts[$opts.Count-1] += $x } }
            'expl' { if ($x -ne '解析视频') { $expl += $x } }
            'kp'   { if ($kp -eq '') { $kp = $x } else { $kp += "/$x" } }
          }
        }
        $j++
      }
      $s = (($stem -join '') -replace '[\s，。、；：""''（）()【】]', '')
      $key = if ($s.Length -gt 60) { $s.Substring(0,60) } else { $s }
      [void]$all.Add([pscustomobject]@{
        Paper=$pid2; File=$name; Region=$region; Mod=$mod; No=$no; Key=$key
        Stem=($stem -join "`n"); Opts=$opts; Ans=$ans; Expl=($expl -join "`n"); Kp=$kp; RefSrc=$refSrc
      })
      $i = $j
    } else { $i++ }
  }
}

# 去重：解析最完整 > 题干最完整 > 省份名序
$main = New-Object System.Collections.ArrayList
foreach ($g in ($all | Group-Object Key | Where-Object { $_.Name -ne '' })) {
  $m = $g.Group | Sort-Object @{E={$_.Expl.Length};Descending=$true}, @{E={$_.Stem.Length};Descending=$true}, Region | Select-Object -First 1
  [void]$main.Add($m)
}

# 模块归一
$norm = @{ '判断推理能力'='判断推理'; '言语理解与表达能力'='言语理解与表达'; '科学推理'='判断推理' }
$seq = 0
$records = foreach ($q in ($main | Sort-Object Paper, No)) {
  $seq++
  $m = $q.Mod; if ($norm.ContainsKey($m)) { $m = $norm[$m] }
  $sub = if ($q.Mod -eq '科学推理') { '科学推理' } else { $m }
  [pscustomobject]@{
    seq=$seq; paper=$q.Paper; source=$q.File; region=$q.Region; no=$q.No
    mod=$m; mod_orig=$q.Mod; subtype=$sub
    kp=$q.Kp; ans=$q.Ans; stem=$q.Stem; opts=$q.Opts; expl=$q.Expl; ref_src=$q.RefSrc
  }
}
$records | ConvertTo-Json -Depth 6 -Compress | Set-Content -LiteralPath "$outDir\main_records.json" -Encoding UTF8

# 按 50 题一批
$i = 0; $b = 0
while ($i -lt $records.Count) {
  $b++
  $slice = $records[$i..([Math]::Min($i+49, $records.Count-1))]
  $slice | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath ("$outDir\batch_{0:d2}.json" -f $b) -Encoding UTF8
  $i += 50
}
Write-Output ("records=" + $records.Count + " batches=" + $b)
Write-Output ("sizes=" + (($records | Group-Object mod | ForEach-Object { "$($_.Name):$($_.Count)" }) -join ' '))
