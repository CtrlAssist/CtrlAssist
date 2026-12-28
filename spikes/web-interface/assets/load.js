// Starts a program built for the browser, the one named after the `?`
// in this script's address. With the glue wasm-bindgen writes beside
// each, this is the script they can't be without.
const name = new URL(import.meta.url).search.slice(1);
const { default: init } = await import(`/wasm/${name}/${name}.js`);
await init();
