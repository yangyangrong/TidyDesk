import { defineConfig } from 'vite'; import vue from '@vitejs/plugin-vue';
export default defineConfig({plugins:[vue()],clearScreen:false,server:{strictPort:true,port:1420},envPrefix:['VITE_','TAURI_ENV_*'],build:{target:'es2020'}});
