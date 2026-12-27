import start from "./pkg/weaveling.js";

start({ module_or_path: new URL("./pkg/weaveling.wasm", import.meta.url) });
