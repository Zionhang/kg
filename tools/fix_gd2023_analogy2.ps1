# 按「## 题干」小节判定类比推理
$vault = 'E:\考公全库_v3.46_明文\02-地区\广东\2023\省考\行测'
$out = 'd:\TK\trae\kg\tools\gd2023_analogy.txt'
$plans = @(
  @{ Dir='乡镇卷'; Paper='PAPER-GD-2023-SK-XC-XZ'; S=46; E=65 },
  @{ Dir='县级卷'; Paper='PAPER-GD-2023-SK-XC-XJ'; S=41; E=75 }
)
$log = @()
foreach ($p in $plans) {
  $files = Get-ChildItem (Join-Path $vault $p.Dir) -Recurse -File -Filter '*.md'
  $n = 0; $samples = @()
  foreach ($f in $files) {
    $c = [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8)
    if ($c -notmatch [regex]::Escape($p.Paper)) { continue }
    $no = [int]([regex]::Match($c, '(?m)^question_no:\s*(\d+)').Groups[1].Value)
    if ($no -lt $p.S -or $no -gt $p.E) { continue }
    if ([regex]::Match($c, '(?m)^subtype: (.*)$').Groups[1].Value -eq '类比推理') { continue }
    $m = [regex]::Match($c, '## 题干\s*\r?\n(.*?)\r?\n\s*## 选项', 'Singleline')
    if (-not $m.Success) { continue }
    $stem = ($m.Groups[1].Value -replace '\s+', ' ').Trim()
    if ($stem.Length -le 30 -and $stem -match '[：:]' -and $stem -notmatch '下列|以下|图形') {
      $nl = if ($c.Contains("`r`n")) { "`r`n" } else { "`n" }
      $x = [regex]::Replace($c, '(?m)^subtype: .*$', 'subtype: 类比推理')
      $x = [regex]::Replace($x, '(?m)^knowledge_points:\r?\n(?:- .*\r?\n)*', "knowledge_points:$nl- 判断推理/类比推理$nl")
      $x = [regex]::Replace($x, '(?m)^- 题型/.*$', '- 题型/类比推理')
      [IO.File]::WriteAllText($f.FullName, $x, (New-Object Text.UTF8Encoding($false)))
      $n++
      if ($samples.Count -lt 8) { $samples += ("  $no  $stem") }
    }
  }
  $log += "$($p.Dir): 改为类比 $n 道"
  $log += $samples
}
[IO.File]::WriteAllLines($out, $log, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
