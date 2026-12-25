# 重建两卷试卷笔记的章节清单（按真实题号与模块）
$vault = 'E:\考公全库_v3.46_明文'
$papers = @(
  @{ Paper='PAPER-GD-2023-SK-XC-XZ'; Dir='乡镇卷'; Md="$vault\05-试卷\广东\2023\PAPER-GD-2023-SK-XC-XZ.md" },
  @{ Paper='PAPER-GD-2023-SK-XC-XJ'; Dir='县级卷'; Md="$vault\05-试卷\广东\2023\PAPER-GD-2023-SK-XC-XJ.md" }
)
$log = @()
foreach ($p in $papers) {
  $items = @()
  Get-ChildItem "$vault\02-地区\广东\2023\省考\行测\$($p.Dir)" -Recurse -File -Filter '*.md' | ForEach-Object {
    $c = [IO.File]::ReadAllText($_.FullName, [Text.Encoding]::UTF8)
    if ($c -notmatch [regex]::Escape($p.Paper)) { return }
    $items += [pscustomobject]@{
      Id  = [regex]::Match($c, '(?m)^question_id: (\S+)').Groups[1].Value
      No  = [int][regex]::Match($c, '(?m)^question_no:\s*(\d+)').Groups[1].Value
      Sub = [regex]::Match($c, '(?m)^subject: (.*)$').Groups[1].Value
      Typ = [regex]::Match($c, '(?m)^subtype: (.*)$').Groups[1].Value
    }
  }
  $items = $items | Sort-Object No
  $groups = $items | Group-Object { if ($_.Typ -eq '科学推理') { '科学推理' } else { $_.Sub } }
  $groups = $groups | Sort-Object { ($_.Group | Measure-Object No -Minimum).Minimum }
  $body = @()
  foreach ($g in $groups) {
    $body += "## $($g.Name)"
    $body += ''
    foreach ($it in ($g.Group | Sort-Object No)) { $body += ("{0}. [[{1}|第{0}题]]" -f $it.No, $it.Id) }
    $body += ''
  }
  $lines = [IO.File]::ReadAllLines($p.Md, [Text.Encoding]::UTF8)
  $start = -1; $end = -1
  for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($start -lt 0 -and $lines[$i] -match '^## ') { $start = $i }
    if ($start -ge 0 -and $lines[$i] -match '^## PDF结构复核') { $end = $i; break }
  }
  if ($start -lt 0 -or $end -lt 0) { $log += "$($p.Dir): 未找到章节块"; continue }
  $new = @()
  $new += $lines[0..($start - 1)]
  $new += $body
  $new += $lines[$end..($lines.Count - 1)]
  [IO.File]::WriteAllLines($p.Md, $new, (New-Object Text.UTF8Encoding($false)))
  $log += ("{0}: {1} 个章节，{2} 道题" -f $p.Dir, $groups.Count, $items.Count)
  $log += ($groups | ForEach-Object { "  $($_.Name) ($($_.Count))" })
}
[IO.File]::WriteAllLines('d:\TK\trae\kg\tools\gd2023_paper_md.txt', $log, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
