export function catalogueAt(tag) {
  return new URL(`../catalogue/${tag}.ftl`, import.meta.url).href;
}
