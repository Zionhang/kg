$Vault='E:\考公全库_v3.46_明文'
$V="$Vault\02-地区"
$files=Get-ChildItem $V -Recurse -File -Filter '*-2026-XC*.md' | Where-Object { $_.BaseName -notmatch '^CN-' }
$imgDir=Join-Path $Vault '09-附件\省考\2026\网络图'
New-Item -ItemType Directory -Force -Path $imgDir | Out-Null

$cache=@{}
$ok=0; $fail=0; $rewritten=0
foreach($f in $files){
  $t=[IO.File]::ReadAllText($f.FullName,[Text.Encoding]::UTF8)
  $ms=[regex]::Matches($t,'!\[[^\]]*\]\((https?://[^)\s]+)\)')
  if($ms.Count -eq 0){ continue }
  $newText=$t
  $refs=New-Object System.Collections.ArrayList
  foreach($m in $ms){
    $url=$m.Groups[1].Value
    if($url.Length -lt 20){ continue }
    if(-not $cache.ContainsKey($url)){
      try{
        $ext='png'
        if($url -match '\.(jpg|jpeg|png|gif|webp)'){ $ext=$Matches[1] }
        $sha=[Security.Cryptography.SHA256]::Create()
        $h=-join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($url)) | ForEach-Object { $_.ToString('x2') })
        $name="$($h.Substring(0,24)).$ext"
        $path=Join-Path $imgDir $name
        if(-not (Test-Path $path)){
          Invoke-WebRequest -Uri $url -OutFile $path -TimeoutSec 30 -UseBasicParsing | Out-Null
        }
        $cache[$url]="09-附件/省考/2026/网络图/$name"
        $ok++
      }catch{
        $cache[$url]=$null
        $fail++
      }
    }
    $local=$cache[$url]
    if($local){
      $newText=$newText.Replace($m.Value,"![[$local]]")
      if(-not $refs.Contains($local)){ [void]$refs.Add($local) }
    }
  }
  if($newText -ne $t){
    if($refs.Count -gt 0){
      $ins=($refs | ForEach-Object { "- $_" }) -join "`r`n"
      $newText=[regex]::Replace($newText,'(?m)^(content_hash: )',"asset_refs:`r`n$ins`r`n`$1",1)
    }
    [IO.File]::WriteAllText($f.FullName,$newText,(New-Object Text.UTF8Encoding($false)))
    $rewritten++
  }
}
"下载成功 $ok  失败 $fail  重写题目 $rewritten"
"图片目录文件数: $((Get-ChildItem $imgDir -File).Count)"
