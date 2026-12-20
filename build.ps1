param([switch]$RebuildUi)
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
if($RebuildUi){
 Push-Location frontend
 try{
  pnpm install --frozen-lockfile --ignore-scripts
  if($LASTEXITCODE){throw 'pnpm install failed'}
  pnpm exec vite build --outDir ../ui --logLevel error
  if($LASTEXITCODE){throw 'Vite build failed'}
 }finally{Pop-Location}
}
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER='x86_64-w64-mingw32-clang.exe'
$env:RUSTFLAGS='-Clink-self-contained=yes'
windres app.rc -O coff -o app.o
if($LASTEXITCODE){throw 'windres failed'}
cargo test --locked --release
if($LASTEXITCODE){throw 'Tests failed'}
cargo build --locked --release
if($LASTEXITCODE){throw 'Build failed'}
Copy-Item target/release/zapret-glass.exe ZapretGlass.exe -Force
