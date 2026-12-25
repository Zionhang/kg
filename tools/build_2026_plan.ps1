# 2026 省考 29 卷：解析 + 去重清单 + 考点映射候选（只读，不写题库）
$src = 'E:\有望\123\123\2026年省考行测卷子'
$outDir = 'd:\TK\trae\kg\tools\2026'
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
  if ($name -match '（([ABC])类）') { $batch = $Matches[1] }
  elseif ($name -match '选调') { $batch = 'XD' }
  $pid2 = "PAPER-$code-2026-SK-XC" + $(if ($batch) { "-$batch" } else { '' })

  $l = [IO.File]::ReadAllLines($f.FullName, [Text.Encoding]::UTF8)
  $mod = ''
  $i = 0
  while ($i -lt $l.Count) {
    $t = $l[$i].Trim()
    if ($mods -contains $t) { $mod = $t; $i++; continue }
    if ($t -match '^(\d{1,3})\.$') {
      $no = [int]$Matches[1]
      $j = $i + 1; $stem = @(); $opts = @(); $ans = ''; $expl = @(); $kp = ''; $refSrc = ''
      $phase = 'pre'; $expectAns = $false
      while ($j -lt $l.Count -and -not ($l[$j].Trim() -match '^\d{1,3}\.$')) {
        $x = $l[$j].Trim()
        # 模块标题：单独一行、且后面紧跟题号；考点取值同名的行不算
        if (($mods -contains $x) -and $phase -ne 'kp') {
          $k = $j + 1; $hit = $false
          while ($k -lt $l.Count -and $k -le $j + 8) {
            if ($l[$k].Trim() -match '^（\d+题）$') { $hit = $true; break }
            $k++
          }
          if ($hit) { $mod = $x; break }
        }
        if ($x -eq '单选题') { $phase = 'stem' }
        elseif ($x -match '^-\s+[A-D]$') { $phase = 'opt'; $opts += ($x -replace '^-\s+', '') }
        elseif ($x -match '^[A-D]正确答案$') { $ans = $x.Substring(0, 1); $phase = 'ans' }
        elseif ($x -eq '解析') { $phase = 'expl' }
        elseif ($x -eq '考点') { $phase = 'kp' }
        elseif ($x -eq '来源') { $phase = 'after' }
        elseif ($x -match '^\d{4}年.*第\d+题$') { $refSrc = $x }
        elseif ($x -ne '') {
          switch ($phase) {
            'stem' { $stem += $x }
            'opt'  { if ($opts.Count -gt 0) { $opts[$opts.Count - 1] += $x } }
            'expl' { if ($x -ne '解析视频') { $expl += $x } }
            'kp'   { if ($kp -eq '') { $kp = $x } else { $kp += "/$x" } }
          }
        }
        $j++
      }
      $s = (($stem -join '') -replace '[\s，。、；：""''（）()【】]', '')
      [void]$all.Add([pscustomobject]@{
        Paper=$pid2; File=$name; Region=$region; Mod=$mod; No=$no
        Stem=($stem -join "`n"); Key=($(if($s.Length -gt 60){$s.Substring(0,60)}else{$s}))
        Opts=($opts -join ' | '); Ans=$ans; Expl=($expl -join "`n"); Kp=$kp; RefSrc=$refSrc
      })
      $i = $j
    } else { $i++ }
  }
}

# 去重：解析最完整 > 题干最完整 > 省份名序
$groups = $all | Group-Object Key | Where-Object { $_.Name -ne '' }
$main = New-Object System.Collections.ArrayList
$dup  = New-Object System.Collections.ArrayList
foreach ($g in $groups) {
  $sorted = $g.Group | Sort-Object @{E={$_.Expl.Length};Descending=$true}, @{E={$_.Stem.Length};Descending=$true}, Region
  $m = $sorted | Select-Object -First 1
  [void]$main.Add($m)
  foreach ($d in ($sorted | Select-Object -Skip 1)) {
    [void]$dup.Add([pscustomobject]@{ Key=$m.Key; MainPaper=$m.Paper; MainNo=$m.No; DupPaper=$d.Paper; DupNo=$d.No; Region=$d.Region })
  }
}

# 汇总
$lines = @()
$lines += "源题数: $($all.Count)  唯一题干: $($main.Count)  重复: $($dup.Count)"
$lines += ""
$lines += "== 每卷 =="
foreach ($g in ($all | Group-Object Paper | Sort-Object Name)) {
  $mN = ($main | Where-Object { $_.Paper -eq $g.Name }).Count
  $lines += ("{0,-28} 题{1,4}  主记录{2,4}" -f $g.Name, $g.Count, $mN)
}
$lines += ""
$lines += "== 各科目主记录分布 =="
foreach ($g in ($main | Group-Object Mod | Sort-Object Count -Descending)) { $lines += ("{0,-16} {1,4}" -f $g.Name, $g.Count) }
[IO.File]::WriteAllLines("$outDir\dedup_summary.txt", $lines, (New-Object Text.UTF8Encoding($true)))

# 主记录清单
$csv = $main | Sort-Object Paper, No | ForEach-Object { "{0}`t{1}`t{2}`t{3}`t{4}`t{5}" -f $_.Paper,$_.Mod,$_.No,$_.Kp,($_.Stem -replace "`n",' ').Substring(0,[Math]::Min(40,($_.Stem -replace "`n",' ').Length)),$_.Ans }
[IO.File]::WriteAllLines("$outDir\dedup_main.tsv", $csv, (New-Object Text.UTF8Encoding($true)))
$csv2 = $dup | ForEach-Object { "{0}`t{1}`t{2}`t{3}`t{4}" -f $_.MainPaper,$_.MainNo,$_.DupPaper,$_.DupNo,$_.Region }
[IO.File]::WriteAllLines("$outDir\dedup_pairs.tsv", $csv2, (New-Object Text.UTF8Encoding($true)))

# 考点映射候选
$kpList = @()
Get-ChildItem 'E:\考公全库_v3.46_明文\03-知识点' -Recurse -File -Filter 'KP-*.md' | ForEach-Object {
  $t = [IO.File]::ReadAllText($_.FullName, [Text.Encoding]::UTF8)
  $kpList += [pscustomobject]@{
    Name = [regex]::Match($t,'(?m)^name:\s*(.+)$').Groups[1].Value.Trim()
    Path = [regex]::Match($t,'(?m)^path:\s*(.+)$').Groups[1].Value.Trim()
  }
}
$rule = @(
  @{K='法律|法条|宪法|刑法|民事|行政';P='法'},
  @{K='党史|会议|讲话|文件|政策|时政';P='政策'},
  @{K='经济|通货|财政|货币';P='经济'},
  @{K='地理|气候|地球';P='地理'},
  @{K='物理|电路|光学|热|力学';P='物理'},
  @{K='化学';P='化学'},
  @{K='生物|生命';P='生命'},
  @{K='科技|航天';P='科技'}
)
$map = @{}
$modOf = @{}
foreach ($q in $main) {
  $terms = @()
  if ($q.Kp) { $terms = $q.Kp -split '/' | ForEach-Object { $_.Trim() } | Where-Object { $_ -ne '' } | Select-Object -Unique }
  if ($terms.Count -eq 0) { $terms = @('(空)') }
  foreach ($k in $terms) {
    if (-not $map.ContainsKey($k)) { $map[$k] = 0; $modOf[$k] = @{} }
    $map[$k]++
    if (-not $modOf[$k].ContainsKey($q.Mod)) { $modOf[$k][$q.Mod] = 0 }
    $modOf[$k][$q.Mod]++
  }
}
$mout = @("原子考点`t题量`t模块分布`t候选知识点")
foreach ($k in ($map.Keys | Sort-Object { $map[$_] } -Descending)) {
  $modStr = (($modOf[$k].GetEnumerator() | Sort-Object Value -Descending | ForEach-Object { "$($_.Key):$($_.Value)" }) -join ' ')
  $cand = '(待映射)'
  foreach ($r in $rule) { if ($k -match $r.K) { $hit = $kpList | Where-Object { $_.Name -match $r.P -or $_.Path -match $r.P } | Select-Object -First 1; if ($hit) { $cand = "$($hit.Name)|$($hit.Path)"; break } } }
  $mout += ("{0}`t{1}`t{2}`t{3}" -f $k, $map[$k], $modStr, $cand)
}
[IO.File]::WriteAllLines("$outDir\kp_mapping_candidates.tsv", $mout, (New-Object Text.UTF8Encoding($true)))
Write-Output ("parsed=" + $all.Count + " unique=" + $main.Count + " dup=" + $dup.Count + " kpTerms=" + $map.Count)
