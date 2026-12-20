$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
 python -m PyInstaller --noconfirm --clean --onedir --name GlassProxy --distpath ../../tg-dist --workpath ../../tg-build --specpath ../../tg-build --copy-metadata cryptography --recursive-copy-metadata httpx --copy-metadata h2 --copy-metadata certifi glass.py
 if($LASTEXITCODE){throw 'Proxy build failed'}
 Copy-Item LICENSE ../../tg-dist/GlassProxy/Flowseal-LICENSE.txt
} finally {Pop-Location}
