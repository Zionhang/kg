# 批量修正：标为言语、实为图形题的科目字段（排除广东 2023 两卷）
$vault = 'E:\考公全库_v3.46_明文'
$backup = 'E:\考公全库_备份_图形改标_20261119'
$out = 'd:\TK\trae\kg\tools\fix_yy_graph_result.txt'
New-Item -ItemType Directory -Force -Path $backup | Out-Null

# 1) 文件名 -> 路径
$map = @{}
Get-ChildItem $vault -Recurse -File -Filter *.md -ErrorAction SilentlyContinue | ForEach-Object {
  if (-not $map.ContainsKey($_.Name)) { $map[$_.Name] = $_.FullName }
}

# 2) 取目标题号
$cache = Get-ChildItem "$env:APPDATA\com.akaogong.desktop\vault-cache\*.json" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$t = Get-Content -Raw -Encoding UTF8 -LiteralPath $cache.FullName
$i = $t.IndexOf('"questions":['); $j = $t.IndexOf('"papers":', $i)
$parts = $t.Substring($i, $j - $i).Split([string[]]@('{"question_id":"'), [StringSplitOptions]::None)
$exclude = @('PAPER-GD-2023-SK-XC-XZ', 'PAPER-GD-2023-SK-XC-XJ')
$ids = @()
foreach ($x in $parts) {
  if ($x.Length -lt 80) { continue }
  $qid = $x.Substring(0, $x.IndexOf('"'))
  if ($qid -notmatch '^[A-Z0-9\-]+$') { continue }
  if ([regex]::Match($x, '"subject":"([^"]*)"').Groups[1].Value -ne '言语理解与表达') { continue }
  $stem = [regex]::Match($x, '"stem":"((?:[^"\\]|\\.)*)"').Groups[1].Value
  if ($stem -notmatch '图形|立体|所给图形|问号处|左侧') { continue }
  $pid2 = [regex]::Match($x, '"paper_id":"([^"]*)"').Groups[1].Value
  if ($exclude -contains $pid2) { continue }
  $ids += $qid
}

# 3) 改写
$ok = 0; $fail = @()
foreach ($qid in $ids) {
  $key = "$qid.md"
  if (-not $map.ContainsKey($key)) { $fail += "$qid 文件未找到"; continue }
  $path = $map[$key]
  Copy-Item $path (Join-Path $backup $key) -Force
  $c = [IO.File]::ReadAllText($path, [Text.Encoding]::UTF8)
  $nl = if ($c.Contains("`r`n")) { "`r`n" } else { "`n" }
  $new = $c
  $new = [regex]::Replace($new, '(?m)^subject: .*$', 'subject: 判断推理')
  $new = [regex]::Replace($new, '(?m)^subject_code: .*$', 'subject_code: PD')
  $new = [regex]::Replace($new, '(?m)^subtype: .*$', 'subtype: 判断推理')
  $new = [regex]::Replace($new, '(?m)^knowledge_points:\r?\n- .*$', "knowledge_points:$nl- 判断推理/判断推理")
  $new = [regex]::Replace($new, '(?m)^- 科目/.*$', '- 科目/判断推理')
  $new = [regex]::Replace($new, '(?m)^- 题型/.*$', '- 题型/判断推理')
  if ($new -ne $c) {
    [IO.File]::WriteAllText($path, $new, (New-Object Text.UTF8Encoding($false)))
    $ok++
  } else { $fail += "$qid 无变化" }
}

$lines = @("目标 $($ids.Count) 道", "已修改 $ok 道", "备份目录: $backup", "")
if ($fail.Count) { $lines += "== 异常 =="; $lines += $fail }
[IO.File]::WriteAllLines($out, $lines, (New-Object Text.UTF8Encoding($true)))
Write-Output ("target=" + $ids.Count + " ok=" + $ok + " fail=" + $fail.Count)
