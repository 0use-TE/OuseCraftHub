param([switch]$Initialize)
$ErrorActionPreference="Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
$store=Join-Path $env:LOCALAPPDATA 'OuseCraftPublisher'
$keyFile=Join-Path $store 'release.dpapi'
if($Initialize){
 if((Test-Path $keyFile) -or (Test-Path update.pub)){ throw "Key already exists" }
 New-Item -ItemType Directory -Force -Path $store | Out-Null
 $raw=node.exe deploy/sign.cjs init
 if($LASTEXITCODE -ne 0 -or !$raw){throw 'key generation failed'}
 $raw | ConvertTo-SecureString -AsPlainText -Force | ConvertFrom-SecureString | Set-Content -LiteralPath $keyFile -Encoding ascii
 $raw=$null
}else{
 $version=(Get-Content tauri.conf.json -Raw | ConvertFrom-Json).version
 if((Get-Item target/release/ousecraft.exe).VersionInfo.ProductVersion -ne $version){throw "Build version mismatch"}
 $secret=Get-Content -LiteralPath $keyFile | ConvertTo-SecureString
 $ptr=[Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret)
 try{[Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr) | node.exe deploy/sign.cjs sign
 if($LASTEXITCODE -ne 0){throw "signing failed"}
 }finally{[Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr);$secret.Dispose()}
}
