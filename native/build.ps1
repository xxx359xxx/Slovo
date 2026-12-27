param([string]$Dir=(Join-Path $PSScriptRoot '..\target\release\native'))
$ErrorActionPreference='Stop'
New-Item -ItemType Directory -Path $Dir -Force | Out-Null
$tools=if($env:CARGO_TARGET_DIR){Join-Path $env:CARGO_TARGET_DIR "ct-build"}else{Join-Path $PSScriptRoot "..\target\ct-build"}
New-Item -ItemType Directory -Path $tools -Force | Out-Null
function Get-VerifiedArchive([string]$url,[string]$hash,[string]$name){
 $file=Join-Path $tools "$name.zip"
 if(!(Test-Path $file)){curl.exe -q -fsSL --proto '=https' $url -o $file}
 if((Get-FileHash $file).Hash -ne $hash){throw "Unexpected SHA256 for $name"}
 Expand-Archive -LiteralPath $file -DestinationPath (Join-Path $tools $name) -Force
}
Get-VerifiedArchive 'https://codeload.github.com/OpenNMT/CTranslate2/zip/refs/tags/v4.9.5' '2D4965391EBDE343470E07A9FCAA5902359196FDB522098CE7DD36BA0B8C2DBA' 'headers'
Get-VerifiedArchive 'https://files.pythonhosted.org/packages/38/cc/5cc2c606472b5c490c8b8908b74e5cb5b34f6206e1b09ff644ca957283e0/ctranslate2-4.9.5-cp314-cp314-win_amd64.whl' '63a8dad7a02731170338c978d9ec622af2260926a3b5e7463caaaf5e91629ea6' 'binary'
$headers=Join-Path $tools 'headers\CTranslate2-4.9.5'
$env:INCLUDE="$(Join-Path $headers 'include');$env:INCLUDE"
Copy-Item (Join-Path $headers 'LICENSE') (Join-Path $Dir 'CTranslate2-LICENSE.txt') -Force
foreach($dll in 'ctranslate2.dll','libiomp5md.dll'){
 Copy-Item (Join-Path $tools "binary\ctranslate2\$dll") $Dir -Force
}
$Dir=(Resolve-Path $Dir).Path
$src=Join-Path $PSScriptRoot 'bridge.cpp'
Push-Location $Dir
try{
$exports=dumpbin.exe /nologo /exports ctranslate2.dll | ForEach-Object {if($_ -match '^\s+\d+\s+[0-9A-F]+\s+[0-9A-F]+\s+(\S+)'){ $Matches[1] }}
if(!$exports){throw 'Missing exports'}
@('LIBRARY ctranslate2.dll','EXPORTS') + $exports | Set-Content ct.def -Encoding ascii
lib.exe /nologo /def:ct.def /machine:x64 /out:ct.lib
if($LASTEXITCODE){throw 'Import library failed'}
cl.exe /nologo /utf-8 /MD /EHsc /O2 /std:c++17 /LD $src ct.lib /link /OUT:slovo_bridge.dll
if($LASTEXITCODE){throw 'Build failed'}
}finally{Pop-Location}
