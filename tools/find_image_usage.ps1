param(
    [string]$Vault = "E:\考公全库_v3.46_明文",
    [int]$Days = 0,
    [string]$Image = ""
)

# 用途：查「某张图片被哪些笔记引用」，用来回忆改过的图落在哪道题。
# 用法：
#   .\find_image_usage.ps1                       # 默认只看 09-附件\粘贴图片 与仓库根目录
#   .\find_image_usage.ps1 -Days 1               # 近 1 天修改过的图片
#   .\find_image_usage.ps1 -Image "名字.png"     # 指定图片

if (-not (Test-Path $Vault)) { Write-Host "题库目录不存在: $Vault" -ForegroundColor Red; exit 1 }

if ($Image) {
    $imgs = Get-ChildItem $Vault -Recurse -File -Include *.png, *.jpg, *.jpeg, *.webp, *.gif |
        Where-Object { $_.Name -eq $Image -or $_.Name -like "*$Image*" }
} elseif ($Days -gt 0) {
    $since = (Get-Date).AddDays(-$Days)
    $imgs = Get-ChildItem $Vault -Recurse -File -Include *.png, *.jpg, *.jpeg, *.webp, *.gif |
        Where-Object { $_.LastWriteTime -ge $since }
} else {
    $imgs = @(Get-ChildItem (Join-Path $Vault "09-附件\粘贴图片") -File -ErrorAction SilentlyContinue) +
            @(Get-ChildItem $Vault -File -Include *.png, *.jpg, *.jpeg, *.webp, *.gif -ErrorAction SilentlyContinue)
}

if (-not $imgs) { Write-Host "没有找到符合条件的图片（可用 -Days 放大范围）" -ForegroundColor Yellow; exit 0 }

Write-Host "目标图片: $($imgs.Count) 张" -ForegroundColor Cyan

# 单次扫描所有 md，建立 图片名 -> 引用文件 的索引
$map = @{}
$mdFiles = Get-ChildItem $Vault -Recurse -Filter *.md -File
foreach ($md in $mdFiles) {
    foreach ($line in (Get-Content $md.FullName -ErrorAction SilentlyContinue)) {
        foreach ($m in [regex]::Matches($line, '!\[\[([^\]\|]+)') ) {
            $name = [System.IO.Path]::GetFileName($m.Groups[1].Value.Trim())
            if (-not $map.ContainsKey($name)) { $map[$name] = New-Object System.Collections.ArrayList }
            if (-not $map[$name].Contains($md.FullName)) { [void]$map[$name].Add($md.FullName) }
        }
        foreach ($m in [regex]::Matches($line, '!\[[^\]]*\]\(([^\)]+)\)')) {
            $name = [System.IO.Path]::GetFileName($m.Groups[1].Value.Trim())
            if (-not $map.ContainsKey($name)) { $map[$name] = New-Object System.Collections.ArrayList }
            if (-not $map[$name].Contains($md.FullName)) { [void]$map[$name].Add($md.FullName) }
        }
    }
}

$rows = foreach ($img in $imgs) {
    $refs = $map[$img.Name]
    if (-not $refs) {
        [pscustomobject]@{ 图片 = $img.Name; 修改时间 = $img.LastWriteTime.ToString("MM-dd HH:mm"); 被引用 = "未引用"; 笔记 = "" }
    } else {
        foreach ($r in $refs) {
            $qid = ""
            $head = Get-Content $r -TotalCount 30 -ErrorAction SilentlyContinue
            foreach ($l in $head) {
                if ($l -match '^(question_id|material_id|paper_id):\s*(.+)$') { $qid = $Matches[2].Trim('"', "'"); break }
            }
            [pscustomobject]@{ 图片 = $img.Name; 修改时间 = $img.LastWriteTime.ToString("MM-dd HH:mm"); 被引用 = $qid; 笔记 = (Split-Path $r -Leaf) }
        }
    }
}

$rows | Format-Table -AutoSize
