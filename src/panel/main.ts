import { createApp } from "vue";
import { createPinia } from "pinia";
import PanelApp from "./PanelApp.vue";
import "@/styles/global.css";

createApp(PanelApp).use(createPinia()).mount("#app");
