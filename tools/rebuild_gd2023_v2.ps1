# 修正版：按正文（frontmatter 之后）重判题型，科学推理并入判断推理
$vault  = 'E:\考公全库_v3.46_明文\02-地区\广东\2023\省考\行测'
$out    = 'd:\TK\trae\kg\tools\gd2023_rebuild2.txt'
$plans = @(
  @{ Dir='乡镇卷'; Paper='PAPER-GD-2023-SK-XC-XZ'; Ranges=@(
      @{S=1;E=10;Name='言语理解与表达';Code='YY';Mod='言语'},
      @{S=11;E=30;Name='常识判断';Code='CS';Mod='常识'},
      @{S=31;E=45;Name='数量关系';Code='SL';Mod='数量'},
      @{S=46;E=65;Name='判断推理';Code='PD';Mod='判断'},
      @{S=66;E=85;Name='判断推理';Code='PD';Mod='科学'},
      @{S=86;E=100;Name='资料分析';Code='ZL';Mod='资料'} ) },
  @{ Dir='县级卷'; Paper='PAPER-GD-2023-SK-XC-XJ'; Ranges=@(
      @{S=1;E=15;Name='常识判断';Code='CS';Mod='常识'},
      @{S=16;E=25;Name='言语理解与表达';Code='YY';Mod='言语'},
      @{S=26;E=40;Name='数量关系';Code='SL';Mod='数量'},
      @{S=41;E=75;Name='判断推理';Code='PD';Mod='判断'},
      @{S=76;E=85;Name='判断推理';Code='PD';Mod='科学'},
      @{S=86;E=100;Name='资料分析';Code='ZL';Mod='资料'} ) }
)
$report = @()
foreach ($p in $plans) {
  $files = Get-ChildItem (Join-Path $vault $p.Dir) -Recurse -File -Filter '*.md'
  $stat = @{}
  foreach ($f in $files) {
    $c = [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8)
    if ($c -notmatch [regex]::Escape($p.Paper)) { continue }
    $no = [int]([regex]::Match($c, '(?m)^question_no:\s*(\d+)').Groups[1].Value)
    if ($no -lt 1) { continue }
    $rng = $p.Ranges | Where-Object { $no -ge $_.S -and $no -le $_.E } | Select-Object -First 1
    if (-not $rng) { continue }
    # 正文：去掉第一个 frontmatter 块
    $body = $c
    if ($body.StartsWith('---')) {
      $k = $body.IndexOf("`n---", 3)
      if ($k -gt 0) { $body = $body.Substring($k + 5) }
    }
    $body = ($body -replace '!\[\[[^\]]*\]\]', '') -replace '(?s)<!--.*?-->', ''
    $t = ($body -replace '\s+', ' ').Trim()
    $hasImg = ($c -match 'question_asset_refs:\r?\n- ') -or ($body -match '!\[\[\S+\.(png|jpe?g|webp|gif)')
    $sub = switch ($rng.Mod) {
      '常识' { '常识判断' }
      '资料' { '资料分析' }
      '科学' { '科学推理' }
      '数量' { $startNo = ($p.Ranges | Where-Object { $_.Mod -eq '数量' }).S; if ($no -lt $startNo + 5) { '数字推理' } else { '数学运算' } }
      '言语' { if ($t -match '填入画横线|依次填入|依次填入画横线|最恰当的一项是\s*（\s*）') { '逻辑填空' } else { '片段阅读' } }
      '判断' {
        if ($t -match '^\S{1,12}[：:]\S{1,12}') { '类比推理' }
        elseif ($t -match '图形|立体|问号处|左侧|折叠|所给') { '图形推理' }
        elseif ($hasImg -and $t.Length -lt 30) { '图形推理' }
        else { '逻辑判断' }
      }
    }
    if (-not $stat.ContainsKey($sub)) { $stat[$sub] = 0 }; $stat[$sub]++
    $nl = if ($c.Contains("`r`n")) { "`r`n" } else { "`n" }
    $n = $c
    $n = [regex]::Replace($n, '(?m)^subject: .*$', "subject: $($rng.Name)")
    $n = [regex]::Replace($n, '(?m)^subject_code: .*$', "subject_code: $($rng.Code)")
    $n = [regex]::Replace($n, '(?m)^subtype: .*$', "subtype: $sub")
    $n = [regex]::Replace($n, '(?m)^knowledge_points:\r?\n(?:- .*\r?\n)*', "knowledge_points:$nl- $($rng.Name)/$sub$nl")
    $n = [regex]::Replace($n, '(?m)^- 科目/.*$', "- 科目/$($rng.Name)")
    $n = [regex]::Replace($n, '(?m)^- 题型/.*$', "- 题型/$sub")
    if ($n -ne $c) { [IO.File]::WriteAllText($f.FullName, $n, (New-Object Text.UTF8Encoding($false))) }
  }
  $report += "=== $($p.Dir) ==="
  foreach ($k in ($stat.Keys | Sort-Object)) { $report += ("{0,-12} {1}" -f $k, $stat[$k]) }
}
[IO.File]::WriteAllLines($out, $report, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
