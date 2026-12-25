$V='E:\考公全库_v3.46_明文\02-地区'
$files=Get-ChildItem $V -Recurse -File -Filter '*-2026-XC*.md' | Where-Object { $_.BaseName -notmatch '^CN-' }
$fixed=0
foreach($f in $files){
  $lines=[IO.File]::ReadAllLines($f.FullName,[Text.Encoding]::UTF8)
  $s=[array]::IndexOf($lines,'## 选项'); $e=[array]::IndexOf($lines,'## 正确答案')
  if($s -lt 0 -or $e -lt 0 -or $e -le $s){ continue }
  $opts=@(); $cur=$null
  for($i=$s+1;$i -lt $e;$i++){
    $l=$lines[$i]
    if($l -match '^- ([A-F])$'){ if($cur){$opts+=$cur}; $cur=[pscustomobject]@{L=$Matches[1];T=@()} }
    elseif($l -match '^- ([A-F][\.．、]\s*.+)$'){ if($cur){$opts+=$cur; $cur=$null}; $opts+=[pscustomobject]@{L=$Matches[1].Substring(0,1);T=@($Matches[1].Substring(2).Trim())} }
    elseif($cur -and $l.Trim() -ne ''){ $cur.T += $l.Trim() }
  }
  if($cur){$opts+=$cur}
  if($opts.Count -lt 2){ continue }
  $new=@('## 选项','')
  foreach($o in $opts){
    $txt=($o.T -join ' ')
    $new += "- $($o.L). $txt"
  }
  $new += ''
  $merged=@()
  if($s -gt 0){ $merged += $lines[0..($s-1)] }
  $merged += $new
  if($e -lt $lines.Count){ $merged += $lines[$e..($lines.Count-1)] }
  [IO.File]::WriteAllLines($f.FullName,$merged,(New-Object Text.UTF8Encoding($false)))
  $fixed++
}
"选项格式修正 $fixed 篇"
'--- 抽查 ---'
$g='E:\考公全库_v3.46_明文\02-地区\上海\2026\省考\行测\上海卷\资料分析\SH-2026-XC-ZL-0110.md'
$m=[IO.File]::ReadAllLines($g,[Text.Encoding]::UTF8)
$j=[array]::IndexOf($m,'## 选项')
$m[$j..($j+7)] -join "`n"