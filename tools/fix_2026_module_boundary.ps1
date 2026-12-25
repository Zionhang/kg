# 修正 2026 省考中被误放进「资料分析」目录的越界题（实际属于判断推理/数量关系）
$Vault='E:\考公全库_v3.46_明文'
$root=Join-Path $Vault '02-地区'
$paperRoot=Join-Path $Vault '05-试卷'

$fixes=@(
  @{File='上海\2026\省考\行测\上海卷\资料分析\SH-2026-XC-ZL-0110.md'; Subj='数量关系'; Code='SL'; Subtype='数量关系'; KP=''},
  @{File='四川\2026\省考\行测\选调\资料分析\SC-2026-XC-ZL-0085.md';   Subj='判断推理'; Code='PD'; Subtype='判断推理'; KP=''},
  @{File='天津\2026\省考\行测\资料分析\TJ-2026-XC-ZL-0100.md';        Subj='判断推理'; Code='PD'; Subtype='判断推理'; KP=''},
  @{File='安徽\2026\省考\行测\资料分析\AH-2026-XC-ZL-0105.md';        Subj='判断推理'; Code='PD'; Subtype='判断推理'; KP=''},
  @{File='广东\2026\省考\行测\资料分析\GD-2026-XC-ZL-0070.md';        Subj='判断推理'; Code='PD'; Subtype='科学推理'; KP='判断推理/科学推理'},
  @{File='福建\2026\省考\行测\资料分析\FJ-2026-XC-ZL-0105.md';        Subj='判断推理'; Code='PD'; Subtype='判断推理'; KP=''},
  @{File='黑龙江\2026\省考\行测\资料分析\HL-2026-XC-ZL-0105.md';      Subj='判断推理'; Code='PD'; Subtype='判断推理'; KP=''}
)

foreach($fx in $fixes){
  $src=Join-Path $root $fx.File
  if(-not (Test-Path $src)){ "跳过（不存在）: $($fx.File)"; continue }
  $region=$fx.File.Split('\')[0]
  $oldDir=Split-Path $src -Parent
  $newDir=Join-Path (Split-Path $oldDir -Parent) $fx.Subj
  $oldName=Split-Path $src -Leaf
  $newName=$oldName.Replace('-ZL-', "-$($fx.Code)-")
  $newId=$newName -replace '\.md$',''
  $oldId=$oldName -replace '\.md$',''

  $lines=[IO.File]::ReadAllLines($src,[Text.Encoding]::UTF8)
  $state=0
  for($i=0;$i -lt $lines.Count;$i++){
    $l=$lines[$i]
    if($state -eq 0 -and $l -eq '---'){ $state=1; continue }
    if($state -eq 1 -and $l -eq '---'){ $state=2; continue }
    if($state -ne 1){ continue }
    if($l -match '^question_id: '){ $lines[$i]="question_id: $newId" }
    elseif($l -match '^subject: '){ $lines[$i]="subject: $($fx.Subj)" }
    elseif($l -match '^subject_code: '){ $lines[$i]="subject_code: $($fx.Code)" }
    elseif($l -match '^subtype: '){ $lines[$i]="subtype: $($fx.Subtype)" }
    elseif($l -eq '- 科目/资料分析'){ $lines[$i]="- 科目/$($fx.Subj)" }
    elseif($l -eq '- 题型/资料分析'){ $lines[$i]="- 题型/$($fx.Subtype)" }
    elseif($fx.KP -ne '' -and $l -eq '- 资料分析/资料分析'){ $lines[$i]="- $($fx.KP)" }
  }
  $text=$lines -join "`r`n"
  if($fx.KP -ne ''){
    $text=$text.Replace("- 资料分析/资料分析","- $($fx.KP)")
  }
  New-Item -ItemType Directory -Force -Path $newDir | Out-Null
  [IO.File]::WriteAllText((Join-Path $newDir $newName),$text,(New-Object Text.UTF8Encoding($false)))
  Remove-Item $src -Force

  Get-ChildItem (Join-Path $paperRoot $region) -Recurse -Filter '*.md' -ErrorAction SilentlyContinue | ForEach-Object {
    $t=[IO.File]::ReadAllText($_.FullName,[Text.Encoding]::UTF8)
    if($t.Contains($oldId)){
      $t=$t.Replace($oldId,$newId)
      [IO.File]::WriteAllText($_.FullName,$t,(New-Object Text.UTF8Encoding($false)))
      "  更新试卷笔记: $($_.Name)"
    }
  }
  "移动 $oldId -> $($fx.Subj)/$newId"
}
"完成"
