$V='E:\考公全库_v3.46_明文\02-地区'
$files=Get-ChildItem $V -Recurse -File -Filter '*-2026-XC*.md' | Where-Object { $_.BaseName -notmatch '^CN-' }
$bad=@()
foreach($f in $files){
  $t=[IO.File]::ReadAllText($f.FullName,[Text.Encoding]::UTF8)
  $m=[regex]::Match($t,'(?s)## 题干\s*\r?\n(.*?)\r?\n## 选项')
  $stem=$m.Groups[1].Value.Trim()
  $isBad = $false
  if($stem.Length -lt 10){ $isBad=$true }
  if($stem -match '缺失'){ $isBad=$true }
  if($stem -match '条件不足'){ $isBad=$true }
  if($isBad){ $bad += $f; "BAD  $($f.BaseName)  len=$($stem.Length)  $($stem -replace "`r?`n",' ')" }
}
"空白题合计: $($bad.Count)"
$bad | ForEach-Object { $_.FullName } | Set-Content 'd:\TK\trae\kg\tools\2026\blank_questions.txt' -Encoding UTF8

'--- 资料分析图表引用 ---'
$zl=Get-ChildItem $V -Recurse -File -Filter '*-2026-XC-ZL-*.md' | Select-Object -First 3
foreach($f in $zl){
  $t=[IO.File]::ReadAllText($f.FullName,[Text.Encoding]::UTF8)
  $imgs=([regex]::Matches($t,'!\[')).Count + ([regex]::Matches($t,'\]\(http')).Count
  $len=[regex]::Match($t,'(?s)## 题干\s*\r?\n(.*?)\r?\n## 选项').Groups[1].Value.Length
  "$($f.BaseName)  图片链接=$imgs  题干字数=$len"
}
