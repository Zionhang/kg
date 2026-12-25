# 正文图片引用缺失清单（![[...]] / ![](...)），只读
$vault = 'E:\考公全库_v3.46_明文'
$out   = 'd:\TK\trae\kg\tools\missing_body_images.txt'
$lines = @()

$pathSet = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
$baseSet = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
Get-ChildItem $vault -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
  [void]$pathSet.Add(($_.FullName.Substring($vault.Length + 1) -replace '\\', '/'))
  [void]$baseSet.Add($_.Name)
}

$total = 0; $miss = 0
$byPaper = @{}
$samples = @()
$files = Get-ChildItem $vault -Recurse -File -Filter *.md -ErrorAction SilentlyContinue
$lines += "md 文件数: $($files.Count)"
foreach ($f in $files) {
  $c = Get-Content -Raw -Encoding UTF8 -LiteralPath $f.FullName
  if ($c.IndexOf('![[') -lt 0 -and $c.IndexOf('![') -lt 0) { continue }
  $pid2 = [regex]::Match($c, 'paper_id:\s*(\S+)').Groups[1].Value
  for ($i = 0; $i -lt $c.Length; $i++) { } # noop
  $matches = [regex]::Matches($c, '!\[\[([^\]\|]+)(?:\|[^\]]*)?\]\]')
  foreach ($m in $matches) {
    $p = $m.Groups[1].Value.Trim()
    if ($p -notmatch '\.(png|jpg|jpeg|webp|gif|bmp)$') { continue }
    $total++
    $ok = $pathSet.Contains($p) -or $pathSet.Contains("09-附件/$p") -or $baseSet.Contains(($p -split '/')[-1])
    if (-not $ok) {
      $miss++
      $key = if ($pid2) { $pid2 } else { '(未标注)' }
      if ($byPaper.ContainsKey($key)) { $byPaper[$key]++ } else { $byPaper[$key] = 1 }
      if ($samples.Count -lt 15) { $samples += ("  {0}  ->  {1}" -f $f.Name, $p) }
    }
  }
}

$lines += "图片引用总数: $total"
$lines += "缺失: $miss"
$lines += "涉及试卷: $($byPaper.Count)"
$lines += ""
$lines += "== 缺失最多的 30 份卷 =="
foreach ($kv in ($byPaper.GetEnumerator() | Sort-Object { $_.Value } -Descending | Select-Object -First 30)) {
  $lines += ("{0,-42} {1,4}" -f $kv.Key, $kv.Value)
}
$lines += ""
$lines += "== 样例 =="
$lines += $samples
[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
