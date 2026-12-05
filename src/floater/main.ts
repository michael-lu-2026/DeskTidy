import { createApp } from "vue";
import { createPinia } from "pinia";
import FloaterApp from "./FloaterApp.vue";
import "@/styles/global.css";

createApp(FloaterApp).use(createPinia()).mount("#app");
