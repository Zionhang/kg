$f='E:\有望\123\123\2026年省考行测卷子\2026年云南省公务员录用考试《行测》题（网友回忆版）.md'
$l=[IO.File]::ReadAllLines($f,[Text.Encoding]::UTF8)
$mods=@('政治理论','常识判断','言语理解与表达','言语理解与表达能力','数量关系','判断推理','判断推理能力','资料分析','科学推理')
$i=0
while($i -lt $l.Count){
  $t=$l[$i].Trim()
  if($mods -contains $t){ $i++; continue }
  if($t -match '^\d{1,3}\.$'){
    $no=[int]$Matches[1]
    $j=$i+1
    while($j -lt $l.Count -and -not ($l[$j].Trim() -match '^\d{1,3}\.$')){ $j++ }
    Write-Output ("Q{0} 行{1}->行{2}" -f $no,$i,$j)
    $i=$j
  } else { $i++ }
}
Write-Output "结束 i=$i"
