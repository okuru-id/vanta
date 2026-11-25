import { createApp } from "vue";
import "./style.css";
import "vue-sonner/style.css";
import App from "./App.vue";
import { applyTheme, isDark } from "./lib/theme";

applyTheme(isDark.value);

createApp(App).mount("#app");
