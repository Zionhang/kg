# 仅修正判断推理里的类比推理识别（题干形如「章：节」）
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
    $cur = [regex]::Match($c, '(?m)^subtype: (.*)$').Groups[1].Value
    if ($cur -eq '类比推理') { continue }
    $body = $c
    if ($body.StartsWith('---')) { $k = $body.IndexOf("`n---", 3); if ($k -gt 0) { $body = $body.Substring($k + 5) } }
    $body = $body -replace '!\[\[[^\]]*\]\]', '' -replace '(?s)<!--.*?-->', ''
    $t = ($body -replace '\s+', ' ').Trim()
    # 类比特征：单选题后紧跟「词：词」，且整体很短
    $m = [regex]::Match($t, '^单选题\s*([^（）]{2,40}?)\s*[（(]')
    $head = if ($m.Success) { $m.Groups[1].Value } else { $t }
    if ($t.Length -lt 80 -and ($head -match '[：:]') -and ($head -notmatch '下列|以下')) {
      $nl = if ($c.Contains("`r`n")) { "`r`n" } else { "`n" }
      $x = [regex]::Replace($c, '(?m)^subtype: .*$', 'subtype: 类比推理')
      $x = [regex]::Replace($x, '(?m)^knowledge_points:\r?\n(?:- .*\r?\n)*', "knowledge_points:$nl- 判断推理/类比推理$nl")
      $x = [regex]::Replace($x, '(?m)^- 题型/.*$', '- 题型/类比推理')
      [IO.File]::WriteAllText($f.FullName, $x, (New-Object Text.UTF8Encoding($false)))
      $n++
      if ($samples.Count -lt 6) { $samples += ("  $no  " + ($head.Substring(0, [Math]::Min(20, $head.Length)))) }
    }
  }
  $log += "$($p.Dir): 改为类比 $n 道"
  $log += $samples
}
[IO.File]::WriteAllLines($out, $log, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
