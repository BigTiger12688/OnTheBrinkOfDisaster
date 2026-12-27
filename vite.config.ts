import { defineConfig } from "vite"

import tailwindcss from "@tailwindcss/vite"
export default defineConfig({plugins:[tailwindcss()],clearScreen:false,build:{target:"es2022",rollupOptions:{onwarn(warning,warn){if(warning.code!=='MODULE_LEVEL_DIRECTIVE')warn(warning)}}}})
