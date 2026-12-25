$v='E:\考公全库_v3.46_明文\02-地区'
$src='E:\有望\123\123\2026年省考行测卷子'
$set=New-Object 'System.Collections.Generic.HashSet[string]'
$cnt=0
Get-ChildItem $v -Recurse -Filter '*.md' | Where-Object { $_.FullName -match '\\2026\\省考\\行测\\' } | ForEach-Object {
  $t=[IO.File]::ReadAllText($_.FullName,[Text.Encoding]::UTF8)
  if($t -match '(?s)## 题干\r?\n(.*?)\r?\n## '){ $stem=$Matches[1] } else { return }
  $f=($stem -replace '[\s\p{P}\p{S}]','')
  if($f.Length -gt 40){ $f=$f.Substring(0,40) }
  [void]$set.Add($f)
  $cnt++
}
"题库题干=$cnt 指纹=$($set.Count)"

$missing=@()
foreach($f in (Get-ChildItem $src -Filter '*.md')){
  $lines=Get-Content -Encoding UTF8 $f.FullName
  for($i=0;$i -lt $lines.Count;$i++){
    $t=$lines[$i].Trim()
    if($t -match '^\d+\.$'){
      $no=$t.TrimEnd('.')
      $j=$i+1
      while($j -lt $lines.Count -and $lines[$j].Trim() -eq ''){ $j++ }
      if($j -lt $lines.Count -and $lines[$j].Trim() -match '^(单选题|多选题|不定项)$'){ $j++ }
      $sb=''
      for($k=$j;$k -lt [Math]::Min($j+12,$lines.Count);$k++){
        $x=$lines[$k].Trim()
        if($x -match '^- A' -or $x -eq ''){ break }
        $sb+=$x
      }
      $fp=($sb -replace '[\s\p{P}\p{S}]','')
      if($fp.Length -gt 40){ $fp=$fp.Substring(0,40) }
      if($fp.Length -ge 10 -and -not $set.Contains($fp)){
        $missing += ("{0}|Q{1}" -f $f.BaseName.Substring(0,12), $no)
      }
    }
  }
}
"源卷漏收=$($missing.Count)"
$missing | Group-Object { $_.Split('|')[0] } | Select-Object Name, Count | Format-Table -AutoSize
$missing | Select-Object -First 40
