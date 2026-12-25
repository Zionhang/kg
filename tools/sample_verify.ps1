# 抽样核验：空题干 / 数量-纯文字 信号真伪
$out = 'd:\TK\trae\kg\tools\sample_verify_report.txt'
$targets = @(
  @{ Paper = 'PAPER-GD-2021-SK-XC-XJ'; Dir = 'E:\考公全库_v3.46_明文\02-地区\广东\2021' },
  @{ Paper = 'PAPER-CQ-2017-CK-XC-SK'; Dir = 'E:\考公全库_v3.46_明文\02-地区\重庆\2017' },
  @{ Paper = 'PAPER-TJ-2022-CK-XC-SK'; Dir = 'E:\考公全库_v3.46_明文\02-地区\天津\2022' }
)
$lines = @()

foreach ($t in $targets) {
  $lines += "=== $($t.Paper) ==="
  $files = Get-ChildItem $t.Dir -Recurse -File -Filter *.md -ErrorAction SilentlyContinue
  $realEmpty = 0; $imageOnly = 0; $hasText = 0; $cnt = 0
  $samples = @()
  foreach ($f in $files) {
    $c = Get-Content -Raw -Encoding UTF8 -LiteralPath $f.FullName
    if ($c -notmatch [regex]::Escape($t.Paper)) { continue }
    $cnt++
    $hasImg = $c -match '!\[\[[^\]]+\]\]'
    $j = $c.LastIndexOf('-->'); $b = if ($j -gt 0) { $c.Substring($j + 3) } else { $c }
    $b = $b -replace '!\[\[[^\]]*\]\]', '' -replace '<!--[\s\S]*?-->', ''
    $cn = ([regex]::Matches($b, '[\u4e00-\u9fa5]')).Count
    if ($cn -lt 10 -and -not $hasImg) { $realEmpty++; if ($samples.Count -lt 3) { $samples += ("  真空白 {0}" -f $f.Name) } }
    elseif ($hasImg) { $imageOnly++; if ($samples.Count -lt 6) { $samples += ("  纯图   {0}" -f $f.Name) } }
    else { $hasText++ }
  }
  $lines += ("  共 {0} 题 | 真空白 {1} | 有图 {2} | 有文字 {3}" -f $cnt, $realEmpty, $imageOnly, $hasText)
  $lines += $samples
  $lines += ''
}
[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
