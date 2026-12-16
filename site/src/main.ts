import { createApp } from "vue";
import type { App as VueApp } from "vue";
import Framework7 from "framework7/bundle";
import Framework7Vue, * as Framework7VueBundle from "framework7-vue/bundle";
import "framework7/css/bundle";
import App from "./App.vue";
import "./styles.css";

function insidePhotoBrowser(target: EventTarget | null) {
  return target instanceof Element && Boolean(target.closest(".photo-browser"));
}

document.addEventListener("gesturestart", (event) => {
  if (!insidePhotoBrowser(event.target)) event.preventDefault();
}, { passive: false });

document.addEventListener("touchmove", (event) => {
  if (event.touches.length > 1 && !insidePhotoBrowser(event.target)) event.preventDefault();
}, { passive: false });

Framework7.use(Framework7Vue);
const app = createApp(App);
(Framework7VueBundle as unknown as { registerComponents: (app: VueApp) => void }).registerComponents(app);
app.mount("#app");
