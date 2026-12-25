# 图片缺失清单：校验 asset_refs 指向的图片是否真实存在（只读）
$vault = 'E:\考公全库_v3.46_明文'
$out   = 'd:\TK\trae\kg\tools\missing_assets_report.txt'
$lines = @()

# 1) 建立文件索引
$pathSet = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
$baseSet = New-Object 'System.Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
$fileCount = 0
Get-ChildItem $vault -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object {
  $rel = $_.FullName.Substring($vault.Length + 1) -replace '\\', '/'
  [void]$pathSet.Add($rel)
  [void]$baseSet.Add($_.Name)
  $fileCount++
}
$lines += "库内文件数: $fileCount"

# 2) 读索引缓存里的 asset_refs
$cache = Get-ChildItem "$env:APPDATA\com.akaogong.desktop\vault-cache\*.json" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$lines += "缓存: $($cache.Name)"
$t = Get-Content -Raw -Encoding UTF8 -LiteralPath $cache.FullName

$totalRefs = 0; $missing = 0
$byPaper = @{}
$samples = @()
$chunks = $t.Split([string[]]@('"paper_id":"'), [StringSplitOptions]::None)
foreach ($ch in $chunks) {
  $pid2 = $ch.Substring(0, [Math]::Min($ch.IndexOf('"'), 80))
  if ($pid2 -notmatch '^PAPER-') { continue }
  $m = [regex]::Match($ch, '"asset_refs":\[(.*?)\]')
  if (-not $m.Success) { continue }
  $raw = $m.Groups[1].Value
  if ($raw.Trim().Length -eq 0) { continue }
  foreach ($pm in [regex]::Matches($raw, '"([^"]+)"')) {
    $p = $pm.Groups[1].Value
    $totalRefs++
    $ok = $pathSet.Contains($p) -or $pathSet.Contains("09-附件/$p") -or $baseSet.Contains(($p -split '/')[-1])
    if (-not $ok) {
      $missing++
      if ($byPaper.ContainsKey($pid2)) { $byPaper[$pid2]++ } else { $byPaper[$pid2] = 1 }
      if ($samples.Count -lt 12) { $samples += ("  {0}  ->  {1}" -f $pid2, $p) }
    }
  }
}

$lines += "引用总数: $totalRefs"
$lines += "缺失: $missing"
$lines += "涉及试卷: $($byPaper.Count)"
$lines += ""
$lines += "== 缺失最多的 30 份卷 =="
foreach ($kv in ($byPaper.GetEnumerator() | Sort-Object { $_.Value } -Descending | Select-Object -First 30)) {
  $lines += ("{0,-40} {1,4}" -f $kv.Key, $kv.Value)
}
$lines += ""
$lines += "== 样例 =="
$lines += $samples

[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
