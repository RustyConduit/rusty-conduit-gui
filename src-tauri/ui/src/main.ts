import { mount } from "svelte";
import "./app.css";
import { setWindowTheme } from "./lib/api";
import App from "./lib/components/App.svelte";
import { applyTheme, storedTheme } from "./lib/theme";

// Before mounting, so the first paint already has the chosen colors.
const theme = storedTheme();
applyTheme(theme);
void setWindowTheme(theme);

const target = document.getElementById("app");
if (!target) throw new Error("missing #app mount point");

export default mount(App, { target });
