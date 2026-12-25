# 广东 2023 两份卷「言语理解与表达」目录内容复核（输出到 txt，避免控制台编码问题）
$root = 'E:\考公全库_v3.46_明文\02-地区\广东\2023\省考\行测'
$out  = 'd:\TK\trae\kg\tools\gd2023_report.txt'
$papers = @('乡镇卷', '县级卷')
$lines = @()

function Classify([string]$s) {
  if ($s.Length -lt 25) { return '空题' }
  $cn = ([regex]::Matches($s, '[\u4e00-\u9fa5]')).Count
  if ($cn -le 3) { return '数字推理' }
  if ($s -match '图形|立体|轮廓|问号处|左侧|框内|规律') { return '图形推理' }
  if ($s -match '法》|法律|条例|规定|党史|毛泽东|习近平|节气|传统节日|碳中和|碳达峰|乡村振兴|社会保障|政策|会议|讲话|诗句') { return '常识判断' }
  if ($s -match '某|多少|共计|倍|元|千米|千克|%|小时|分钟|天|人') { return '数学运算' }
  if ($s -match '^\s*[\d\.\-，,、（）()\s]+(项|选项)') { return '数字推理' }
  return '言语理解'
}

foreach ($p in $papers) {
  $dir = Join-Path $root "$p\言语理解与表达"
  if (-not (Test-Path $dir)) { continue }
  $lines += "=== $p ==="
  $rows = @()
  Get-ChildItem $dir -File -Filter *.md | ForEach-Object {
    $t = Get-Content -Raw -Encoding UTF8 -LiteralPath $_.FullName
    $no = [regex]::Match($t, 'question_no:\s*(\d+)').Groups[1].Value
    $j = $t.LastIndexOf('-->'); if ($j -lt 0) { $j = 0 }
    $b = $t.Substring($j + 3) -replace '!\[\[[^\]]*\]\]', '' -replace '[#*>\|`]', '' -replace '\s+', ' '
    $stem = $b.Trim()
    $rows += [pscustomobject]@{
      No     = [int]$no
      Kind   = (Classify $stem)
      Sample = $stem.Substring(0, [Math]::Min(30, $stem.Length))
    }
  }
  $rows = $rows | Sort-Object No
  $start = $null; $prev = $null; $kind = $null; $sample = $null
  foreach ($r in $rows) {
    if ($null -eq $start) { $start = $r.No; $prev = $r.No; $kind = $r.Kind; $sample = $r.Sample; continue }
    if ($r.Kind -eq $kind -and $r.No -eq $prev + 1) { $prev = $r.No; continue }
    $lines += ("{0,3}-{1,-3} {2,-6} | {3}" -f $start, $prev, $kind, $sample)
    $start = $r.No; $prev = $r.No; $kind = $r.Kind; $sample = $r.Sample
  }
  if ($null -ne $start) { $lines += ("{0,3}-{1,-3} {2,-6} | {3}" -f $start, $prev, $kind, $sample) }
  $lines += ''
}
[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding($true)))
Write-Output "done"
