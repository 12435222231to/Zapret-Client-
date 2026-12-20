import {defineConfig} from "vite"
import tailwindcss from "@tailwindcss/vite"
import {fileURLToPath} from "node:url"
export default defineConfig({
 plugins:[tailwindcss()], resolve:{alias:{"@":fileURLToPath(new URL("src",import.meta.url))}},
 esbuild:{jsx:"automatic"}, build:{assetsInlineLimit:0, modulePreload:false,rollupOptions:{output:{entryFileNames:"panel.js",assetFileNames:"[name][extname]"}}}
})
