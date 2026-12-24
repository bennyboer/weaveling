import start from "/pkg/weaveling.js";

const WASM = "/pkg/weaveling.wasm";

const SAID = {
  en: {
    title: "Loading the demo…",
    hint: "The first time takes a moment.",
    failed: "The demo could not load. Reload the page to try again.",
  },
  de: {
    title: "Die Demo lädt…",
    hint: "Beim ersten Mal dauert das einen Moment.",
    failed: "Die Demo konnte nicht laden. Lade die Seite neu, um es noch einmal zu versuchen.",
  },
  es: {
    title: "Cargando la demo…",
    hint: "La primera vez tarda un momento.",
    failed: "La demo no pudo cargarse. Recarga la página para intentarlo de nuevo.",
  },
  fr: {
    title: "Chargement de la démo…",
    hint: "La première fois, cela prend un moment.",
    failed: "La démo n’a pas pu se charger. Rechargez la page pour réessayer.",
  },
  pt: {
    title: "Carregando a demo…",
    hint: "Na primeira vez, isso leva um momento.",
    failed: "A demo não pôde carregar. Recarregue a página para tentar de novo.",
  },
};

const loading = document.querySelector(".demo-loading");
const bar = loading.querySelector("progress");
const said = SAID[spoken()] ?? SAID.en;

loading.querySelector(".demo-loading-title").textContent = said.title;
loading.querySelector(".demo-loading-hint").textContent = said.hint;
bar.setAttribute("aria-label", said.title);
goneOnceTheAppShows();

start({ module_or_path: counted(fetch(WASM)) }).catch(() => {
  bar.remove();
  loading.querySelector(".demo-loading-title").textContent = said.failed;
  loading.querySelector(".demo-loading-hint").remove();
});

function spoken() {
  let tags = [...navigator.languages];
  try {
    const picked = localStorage.getItem("weaveling.language");
    if (picked) {
      tags = [picked, ...tags];
    }
  } catch (beyondReach) {}

  return tags.map((tag) => tag.split("-")[0].toLowerCase()).find((primary) => SAID[primary]);
}

async function counted(fetching) {
  const response = await fetching;
  if (!response.ok || !response.body) {
    return response;
  }
  const total = expectedBytes(response);
  let arrived = 0;
  if (total) {
    bar.max = total;
    bar.value = 0;
  }
  const counting = new TransformStream({
    transform(chunk, onwards) {
      arrived += chunk.byteLength;
      if (total) {
        bar.value = Math.min(arrived, total);
      }
      onwards.enqueue(chunk);
    },
  });

  return new Response(response.body.pipeThrough(counting), {
    headers: { "Content-Type": "application/wasm" },
  });
}

function expectedBytes(response) {
  if (!response.headers.get("Content-Encoding")) {
    return Number(response.headers.get("Content-Length")) || 0;
  }
  const written = document.querySelector('meta[name="demo-wasm-bytes"]')?.content;

  return Number(written) || 0;
}

function goneOnceTheAppShows() {
  const watching = new MutationObserver(() => {
    const shown = [...document.body.children].some(
      (child) => child !== loading && child.tagName !== "SCRIPT",
    );
    if (shown) {
      watching.disconnect();
      loading.remove();
    }
  });
  watching.observe(document.body, { childList: true });
}
