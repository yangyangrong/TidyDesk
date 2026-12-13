import { createApp } from 'vue';
import { createPinia } from 'pinia';
import App from './App.vue';
import router from './router';
import { i18n, applyLocale, currentLocale } from './i18n';
import './style.css';

const app = createApp(App);
app.use(createPinia());
app.use(i18n);
app.use(router);
app.mount('#app');

// 首屏把 <html lang> 与窗口标题对齐到已保存的语言
applyLocale(currentLocale());
