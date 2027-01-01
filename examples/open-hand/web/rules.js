// The rules, as a module that the page asks in JSON. The module comes as base64.
async function rules(base64) {
  const text = atob(base64), bytes = new Uint8Array(text.length);
  for (let n = 0; n < bytes.length; n++) bytes[n] = text.charCodeAt(n);
  const { instance: { exports: it } } = await WebAssembly.instantiate(bytes, {});
  const write = new TextEncoder(), read = new TextDecoder();
  return (question) => {
    const words = write.encode(JSON.stringify(question));
    const at = it.input(words.length);
    new Uint8Array(it.memory.buffer, at, words.length).set(words);
    const length = it.ask();
    return JSON.parse(read.decode(new Uint8Array(it.memory.buffer, it.output(), length)));
  };
}
