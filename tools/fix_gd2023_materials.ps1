# 补录广东 2023 两卷资料分析材料（图表下载 + 材料笔记 + 题目挂接）
$vault = 'E:\考公全库_v3.46_明文'
$srcDir = 'E:\有望\123\123'
$log = @()

# ---------- 1. 县级卷：启用已有材料 + 挂接题目 ----------
$xm = "$vault\04-材料\广东\2023\省考\行测\县级卷"
$groups = @(@{Id='MAT-GD-2023-XCXJ-0001';S=86;E=90}, @{Id='MAT-GD-2023-XCXJ-0002';S=91;E=95}, @{Id='MAT-GD-2023-XCXJ-0003';S=96;E=100})
foreach ($g in $groups) {
  $p = Join-Path $xm "$($g.Id).md"
  if (-not (Test-Path $p)) { $log += "缺失材料 $($g.Id)"; continue }
  $c = [IO.File]::ReadAllText($p, [Text.Encoding]::UTF8)
  $c = [regex]::Replace($c, '(?m)^distribution_status: .*$', 'distribution_status: approved')
  [IO.File]::WriteAllText($p, $c, (New-Object Text.UTF8Encoding($false)))
  $log += "启用材料 $($g.Id)"
}
$xq = "$vault\02-地区\广东\2023\省考\行测\县级卷"
foreach ($f in (Get-ChildItem $xq -Recurse -File -Filter '*.md')) {
  $c = [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8)
  if ($c -notmatch 'paper_id: PAPER-GD-2023-SK-XC-XJ') { continue }
  $no = [int][regex]::Match($c, '(?m)^question_no:\s*(\d+)').Groups[1].Value
  if ($no -lt 86) { continue }
  $mid = ($groups | Where-Object { $no -ge $_.S -and $no -le $_.E }).Id
  if ($c -match '(?m)^material_id: null') {
    $c = [regex]::Replace($c, '(?m)^material_id: null$', "material_id: $mid")
    [IO.File]::WriteAllText($f.FullName, $c, (New-Object Text.UTF8Encoding($false)))
  }
}
$log += "县级卷 86-100 已挂材料"

# ---------- 2. 乡镇卷：下载图表 + 新建材料 ----------
$zDir = "$vault\09-附件\省考\广东\2023\乡镇卷\zip-assets"
New-Item -ItemType Directory -Force -Path $zDir | Out-Null
$zm = "$vault\04-材料\广东\2023\省考\行测\乡镇卷"
New-Item -ItemType Directory -Force -Path $zm | Out-Null

$src = Join-Path $srcDir '2023年广东省公务员录用考试《行测》题（乡镇卷）（网友回忆版）.md'
$l = [IO.File]::ReadAllLines($src, [Text.Encoding]::UTF8)
$blocks = @(
  @{S=5054;E=5060;Id='MAT-GD-2023-XCXZ-0001';Q=86..90;Range='86—90'},
  @{S=5343;E=5349;Id='MAT-GD-2023-XCXZ-0002';Q=91..95;Range='91—95'},
  @{S=5632;E=5640;Id='MAT-GD-2023-XCXZ-0003';Q=96..100;Range='96—100'}
)
$allIds = @()
foreach ($b in $blocks) {
  $allIds += $b.Id
  $texts = @(); $imgs = @()
  for ($i = $b.S; $i -le $b.E; $i++) {
    $t = $l[$i].Trim()
    if (-not $t) { continue }
    $m = [regex]::Match($t, '!\[\]\((https://[^\)]+)\)')
    if ($m.Success) { $imgs += $m.Groups[1].Value; continue }
    if ($t -match '^\d+题') { continue }
    if ($t -eq '材料') { continue }
    $texts += $t
  }
  $lines = @()
  foreach ($u in $imgs) {
    $base = ($u -split '\?')[0]; $base = $base.Substring($base.LastIndexOf('/') + 1)
    $dest = Join-Path $zDir $base
    if (-not (Test-Path $dest)) {
      try { Invoke-WebRequest -Uri $u -OutFile $dest -TimeoutSec 40 -UseBasicParsing; $log += "下载 $base ($((Get-Item $dest).Length) 字节)" }
      catch { $log += "下载失败 $base : $($_.Exception.Message)"; continue }
    }
    $lines += "![[09-附件/省考/广东/2023/乡镇卷/zip-assets/$base]]"
  }
  foreach ($t in $texts) { $lines += $t }

  $nl = "`n"
  $qRefs = ($b.Q | ForEach-Object { "- [[GD-2023-XCXZ-SL-$('{0:0000}' -f $_)]]" }) -join $nl
  $assets = ($imgs | ForEach-Object { $bb = (($_ -split '\?')[0]); $bb = $bb.Substring($bb.LastIndexOf('/') + 1); "- 09-附件/省考/广东/2023/乡镇卷/zip-assets/$bb" }) -join $nl
  $qids  = ($b.Q | ForEach-Object { "- GD-2023-XCXZ-SL-$('{0:0000}' -f $_)" }) -join $nl

  $md = @"
---
schema_version: 1
material_id: $($b.Id)
paper_id: PAPER-GD-2023-SK-XC-XZ
region: 广东
region_code: GD
year: 2023
source_id: SRC-GD-2023-SK-XCXZ-Q-001
source_file: 2023年广东省公务员录用考试《行测》题（乡镇卷）（网友回忆版）.md
source_locator_type: manual_supplement
source_page_start: null
source_page_end: null
source_section_start: null
source_section_end: null
source_block_start: null
source_block_end: null
source_sha256: null
extraction_method: manual_supplement
ocr_confidence: null
asset_refs:
$assets
review_status: approved
review_reasons: []
distribution_status: approved
question_ids:
$qids
content_hash: null
tags:
- 题库/广东
- 年份/2023
- 实体/共享材料
approved_by: user_confirmed_manual_supplement
approved_at: '2026-11-19T17:40:00+08:00'
---

# 2023年乡镇卷共享材料（第$($b.Range)题）

## 材料原文

$($lines -join $nl)

## 关联题目

$qRefs

## 来源

- 来源文件：``2023年广东省公务员录用考试《行测》题（乡镇卷）（网友回忆版）.md``
- 图表下载自原解析页（fbstatic/fenbike 静态资源）
"@
  [IO.File]::WriteAllText((Join-Path $zm "$($b.Id).md"), $md, (New-Object Text.UTF8Encoding($false)))
  $log += "新建材料 $($b.Id)（$($imgs.Count) 图 / $($texts.Count) 段文字）"
}

# 乡镇卷题目挂接
$zq = "$vault\02-地区\广东\2023\省考\行测\乡镇卷"
foreach ($f in (Get-ChildItem $zq -Recurse -File -Filter '*.md')) {
  $c = [IO.File]::ReadAllText($f.FullName, [Text.Encoding]::UTF8)
  if ($c -notmatch 'paper_id: PAPER-GD-2023-SK-XC-XZ') { continue }
  $no = [int][regex]::Match($c, '(?m)^question_no:\s*(\d+)').Groups[1].Value
  if ($no -lt 86) { continue }
  $mid = ($blocks | Where-Object { $_.Q -contains $no }).Id
  if ($c -match '(?m)^material_id: null') {
    $c = [regex]::Replace($c, '(?m)^material_id: null$', "material_id: $mid")
    [IO.File]::WriteAllText($f.FullName, $c, (New-Object Text.UTF8Encoding($false)))
  }
}
$log += "乡镇卷 86-100 已挂材料"

# 乡镇卷试卷笔记补 material_ids
$pm = "$vault\05-试卷\广东\2023\PAPER-GD-2023-SK-XC-XZ.md"
$pl = [IO.File]::ReadAllLines($pm, [Text.Encoding]::UTF8)
if (-not ($pl -match '^material_ids:')) {
  $idx = -1
  for ($i = 0; $i -lt $pl.Count; $i++) { if ($pl[$i] -match '^question_ids:') { $idx = $i; break } }
  $new = @(); if ($idx -gt 0) { $new += $pl[0..($idx - 1)] } else { $new += $pl }
  $new += 'material_ids:'
  foreach ($id in $allIds) { $new += "- $id" }
  if ($idx -gt 0 -and $idx -le $pl.Count - 1) { $new += $pl[$idx..($pl.Count - 1)] }
  [IO.File]::WriteAllLines($pm, $new, (New-Object Text.UTF8Encoding($false)))
  $log += "试卷笔记已补 material_ids"
}
[IO.File]::WriteAllLines('d:\TK\trae\kg\tools\gd2023_materials.txt', $log, (New-Object Text.UTF8Encoding($true)))
Write-Output 'done'
