$V='E:\考公全库_v3.46_明文\02-地区'
$files=Get-ChildItem $V -Recurse -File -Filter '*-2026-XC*.md' | Where-Object { $_.BaseName -notmatch '^CN-' }
$miss=@(); $img=@()
foreach($f in $files){
  $t=[IO.File]::ReadAllText($f.FullName,[Text.Encoding]::UTF8)
  $body=[regex]::Match($t,'(?s)## 题干\s*\r?\n(.*?)\r?\n## 选项').Groups[1].Value.Trim()
  if($body.Length -eq 0 -or $body -match '题干缺失|选项缺失|条件缺失'){ $miss += $f.BaseName }
  $m=[regex]::Matches($t,'!\[[^\]]*\]\((http[^)\s]+)\)')
  if($m.Count -gt 0){ $img += [pscustomobject]@{id=$f.BaseName; n=$m.Count; dir=$f.Directory.FullName; urls=($m | ForEach-Object { $_.Groups[1].Value }) } }
}
"真空题: $($miss.Count)  $($miss -join ',')"
"含远程图片的题: $($img.Count)  图片总数: $(($img | Measure-Object n -Sum).Sum)"
$img | Select-Object -First 3 | ForEach-Object { "$($_.id) 图=$($_.n)  样例=$($_.urls[0])" }
$img | ForEach-Object { $_.urls } | Sort-Object -Unique | Set-Content 'd:\TK\trae\kg\tools\2026\image_urls.txt' -Encoding UTF8
"去重后 URL: $((Get-Content 'd:\TK\trae\kg\tools\2026\image_urls.txt').Count)"
