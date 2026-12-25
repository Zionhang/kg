# 本地化 2026 题目中剩余的远程图片（公式图等）
$Vault='E:\考公全库_v3.46_明文'
$ImgDir=Join-Path $Vault '09-附件\省考\2026\网络图'
$hash2rel=@{}
$downloaded=0; $failed=0

function UrlToRel($url){
  if($hash2rel.ContainsKey($url)){ return $hash2rel[$url] }
  $sha=[Security.Cryptography.SHA256]::Create()
  $h=-join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($url)) | ForEach-Object { $_.ToString('x2') })
  $rel="09-附件/省考/2026/网络图/$($h.Substring(0,24)).png"
  $hash2rel[$url]=$rel
  return $rel
}

$files=Get-ChildItem (Join-Path $Vault '02-地区') -Recurse -Filter '*.md' | Where-Object { $_.FullName -match '\\2026\\省考\\行测\\' -and ([IO.File]::ReadAllText($_.FullName,[Text.Encoding]::UTF8)).Contains('](http') }
foreach($f in $files){
  $t=[IO.File]::ReadAllText($f.FullName,[Text.Encoding]::UTF8)
  $script:newRefs=@()
  $t2=[regex]::Replace($t,'!\[[^\]]*\]\((https?://[^)\s]+)\)', {
    param($m)
    $u=$m.Groups[1].Value
    $rel=UrlToRel $u
    $abs=Join-Path $Vault ($rel -replace '/','\')
    if(-not (Test-Path $abs)){
      try{
        Invoke-WebRequest -Uri $u -OutFile $abs -TimeoutSec 15 -UseBasicParsing -Headers @{'User-Agent'='Mozilla/5.0';'Referer'='https://www.fenbi.com/'}
        $script:downloaded++
      }catch{ $script:failed++ }
    }
    if($script:newRefs -notcontains $rel){ $script:newRefs += $rel }
    "![[$rel]]"
  })
  if($t2 -ne $t){
    # 补充 asset_refs
    $refs=$script:newRefs
    $lines=$t2 -split "`r?`n"
    $existing=$lines
    $out=@(); $inserted=$false
    foreach($l in $lines){
      if(-not $inserted -and $l -eq 'question_asset_refs: []'){
        foreach($r in $refs){ if($existing -notcontains "- $r"){ $out += "- $r" } }
        $inserted=$true
      }
      $out += $l
    }
    [IO.File]::WriteAllText($f.FullName,($out -join "`r`n"),(New-Object Text.UTF8Encoding($false)))
  }
}
"下载=$downloaded 失败=$failed 文件=$($files.Count)"
