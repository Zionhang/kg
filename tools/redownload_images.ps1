$dir='E:\考公全库_v3.46_明文\09-附件\省考\2026\网络图'
$urls=Get-Content 'd:\TK\trae\kg\tools\2026\image_urls.txt' -Encoding UTF8 | Where-Object { $_ -match '^https?://' -and $_.Length -gt 20 }
$ok=0;$fail=0
foreach($u in $urls){
  $ext='png'; if($u -match '\.(jpg|jpeg|png|gif|webp)'){ $ext=$Matches[1] }
  $sha=[Security.Cryptography.SHA256]::Create()
  $h=-join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($u)) | ForEach-Object { $_.ToString('x2') })
  $path=Join-Path $dir ("$($h.Substring(0,24)).$ext")
  try{
    Invoke-WebRequest -Uri $u -OutFile $path -TimeoutSec 40 -UseBasicParsing -Headers @{'User-Agent'='Mozilla/5.0';'Referer'='https://www.fenbi.com/'}
    if((Get-Item $path).Length -gt 1024){ $ok++ } else { $fail++ }
  }catch{ $fail++ }
}
"重下成功 $ok  失败 $fail"
$files=Get-ChildItem $dir -File
"文件数 $($files.Count)  小于1KB: $(($files | Where-Object Length -lt 1024).Count)  总大小 $([math]::Round((($files | Measure-Object Length -Sum).Sum)/1MB,1)) MB"
