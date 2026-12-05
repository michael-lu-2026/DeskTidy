import { createApp } from "vue";
import { createPinia } from "pinia";
import SettingsApp from "./SettingsApp.vue";
import "@/styles/global.css";

createApp(SettingsApp).use(createPinia()).mount("#app");
