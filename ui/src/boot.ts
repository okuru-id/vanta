import { createApp, h } from "vue";
import "./style.css";
import "vue-sonner/style.css";
import App from "./App.vue";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initWindowTheme } from "./lib/windowTheme";
import { lang, setLang } from "./lib/i18n";
import "./lib/notify";
import { failureCode, reportActivity } from "./lib/activityIpc";

initWindowTheme();
setLang(lang.value);

const app = createApp({
  render: () => h(TooltipProvider, { delayDuration: 350 }, { default: () => h(App) }),
});
app.config.errorHandler = (error, _instance, info) => {
  reportActivity("vue_error", { detail: failureCode(error) });
  console.error(info, error);
};
app.mount("#app");
