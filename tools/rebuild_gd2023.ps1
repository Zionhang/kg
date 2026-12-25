# 重建广东 2023 行测两卷（乡镇卷/县级卷）的科目、题型、知识点、标签
$vault  = 'E:\考公全库_v3.46_明文\02-地区\广东\2023\省考\行测'
$backup = 'E:\考公全库_备份_广东2023重建_20261119'
$out    = 'd:\TK\trae\kg\tools\gd2023_rebuild_result.txt'
New-Item -ItemType Directory -Force -Path $backup | Out-Null

# 模块区间（按原卷结构）
$plans = @(
  @{ Dir='乡镇卷'; Paper='PAPER-GD-2023-SK-XC-XZ'; Ranges=@(
      @{S=1;E=10;Name='言语理解与表达';Code='YY'},
      @{S=11;E=30;Name='常识判断';Code='CS'},
      @{S=31;E=45;Name='数量关系';Code='SL'},
      @{S=46;E=65;Name='判断推理';Code='PD'},
      @{S=66;E=85;Name='科学推理';Code='PD'},
      @{S=86;E=100;Name='资料分析';Code='ZL'} ) },
  @{ Dir='县级卷'; Paper='PAPER-GD-2023-SK-XC-XJ'; Ranges=@(
      @{S=1;E=15;Name='常识判断';Code='CS'},
      @{S=16;E=25;Name='言语理解与表达';Code='YY'},
      @{S=26;E=40;Name='数量关系';Code='SL'},
      @{S=41;E=75;Name='判断推理';Code='PD'},
      @{S=76;E=85;Name='科学推理';Code='PD'},
      @{S=86;E=100;Name='资料分析';Code='ZL'} ) }
)

function Get-Subtype([string]$mod, [int]$no, [string]$body, [int]$numStart) {
  switch ($mod) {
    '常识判断'       { return '常识判断' }
    '资料分析'       { return '资料分析' }
    '科学推理'       { return '科学推理' }
    '数量关系'       { if ($no -lt $numStart + 5) { return '数字推理' } else { return '数学运算' } }
    '言语理解与表达' { if ($body -match '填入画横线|依次填入|最恰当的一项是（\s*）') { return '逻辑填空' } else { return '片段阅读' } }
    '判断推理' {
      if ($body -match '图形|立体|问号处|左侧|折叠|所给') { return '图形推理' }
      if ($body -match '^\s*\S{1,10}[：:]\S{1,10}\s*$') { return '类比推理' }
      return '逻辑判断'
    }
  }
  return $mod
}

$log = @()
foreach ($p in $plans) {
  $files = Get-ChildItem (Join-Path $vault $p.Dir) -Recurse -File -Filter '*.md'
  $done = 0
  foreach ($f in $files) {
    $c = [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8)
    if ($c -notmatch [regex]::Escape($p.Paper)) { continue }
    $no = [int]([regex]::Match($c, '(?m)^question_no:\s*(\d+)').Groups[1].Value)
    if ($no -lt 1) { continue }
    $rng = $p.Ranges | Where-Object { $no -ge $_.S -and $no -le $_.E } | Select-Object -First 1
    if (-not $rng) { continue }
    $j = $c.LastIndexOf('-->'); $body = if ($j -gt 0) { $c.Substring($j + 3, [Math]::Min(600, $c.Length - $j - 3)) } else { '' }
    $numStart = ($p.Ranges | Where-Object { $_.Name -eq '数量关系' }).S
    $sub = Get-Subtype $rng.Name $no $body $numStart
    $nl = if ($c.Contains("`r`n")) { "`r`n" } else { "`n" }
    Copy-Item $f.FullName (Join-Path $backup $f.Name) -Force
    $n = $c
    $n = [regex]::Replace($n, '(?m)^subject: .*$', "subject: $($rng.Name)")
    $n = [regex]::Replace($n, '(?m)^subject_code: .*$', "subject_code: $($rng.Code)")
    $n = [regex]::Replace($n, '(?m)^subtype: .*$', "subtype: $sub")
    $n = [regex]::Replace($n, '(?m)^knowledge_points:\r?\n(?:- .*\r?\n)*', "knowledge_points:$nl- $($rng.Name)/$sub$nl")
    $n = [regex]::Replace($n, '(?m)^- 科目/.*$', "- 科目/$($rng.Name)")
    $n = [regex]::Replace($n, '(?m)^- 题型/.*$', "- 题型/$sub")
    if ($n -ne $c) { [IO.File]::WriteAllText($f.FullName, $n, (New-Object Text.UTF8Encoding($false))); $done++ }
  }
  $log += "$($p.Dir): 修改 $done 道"
}
[IO.File]::WriteAllLines($out, $log, (New-Object Text.UTF8Encoding($true)))
Write-Output ($log -join ' | ')
