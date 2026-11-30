import "./preview-mock.js"; // harus paling atas; hanya aktif di browser
import { createApp } from "vue";
import "./style.css";
import "vue-sonner/style.css";
import App from "./App.vue";
import { applyTheme, isDark } from "./lib/theme";
import { lang, setLang } from "./lib/i18n";

applyTheme(isDark.value);
setLang(lang.value);

createApp(App).mount("#app");
