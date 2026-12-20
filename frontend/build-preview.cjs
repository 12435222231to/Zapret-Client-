// Run after the production UI build. All fonts, JS and CSS are local.
const fs=require('node:fs')
const path=require('node:path')
const esbuild=require('node:module').createRequire(require.resolve('vite'))('esbuild')
const js=esbuild.buildSync({
 absWorkingDir:__dirname,entryPoints:['ReelPreview.tsx'],bundle:true,
 alias:{'@':path.join(__dirname,'src')},jsx:'automatic',write:false,
 define:{'process.env.NODE_ENV':'"production"'},format:'iife',minify:true,loader:{'.css':'empty'}
}).outputFiles[0].text
const css=fs.readFileSync(path.join(__dirname,'../ui/index.css'),'utf8')
const doc=`<!doctype html><html lang="ru" data-background="black" class="dark">
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Zapret Glass · Демо подбора профиля</title>
<style>${css}
body{display:grid;place-items:center;min-height:100dvh;background:#171c20}
#root{width:min(460px,100vw);border-radius:26px;overflow:hidden;box-shadow:0 24px 80px #0005}
#root .shell{height:min(752px,100dvh)}
#root header button:last-child{font-size:24px}
#root header button:last-child:hover{background:#668d9b40}
#root .reel{--step:clamp(54px,9.3vh,70px)}
#root .reelCard strong:not([data-long]){font-size:clamp(17px,4.7vw,21px)}
</style>
<main id="root"></main><script>${js.replace(/<\/script/gi,'<\\/script')}</script></html>`
fs.writeFileSync(process.argv[2]||'Preview.html',doc)

