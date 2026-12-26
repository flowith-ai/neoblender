// A local classic script for Node or a DevTools snippet. No network access.
(() => {
  const width = 960, height = 600, pixels = width * height;
  const bytes = b => ArrayBuffer.isView(b)
    ? new Uint8Array(b.buffer, b.byteOffset, b.byteLength) : new Uint8Array(b);
  globalThis.OIDNProof = {
    width, height,
    async create(wasmBytes) {
      const {instance} = await WebAssembly.instantiate(bytes(wasmBytes), {
        Math: {log: Math.log, exp: Math.exp, pow: Math.pow, log2: Math.log2, exp2: x => 2 ** x},
      });
      const wasm = instance.exports;
      if (wasm.init() !== 1285632) throw new Error('Unexpected model shape');
      const memory = wasm.memory.buffer;
      const input = new Float32Array(memory, wasm.input(), 9 * pixels);
      const output = new Float32Array(memory, wasm.output(), 3 * pixels);
      return {
        wasm, input, output, scale: undefined,
        load(aovBytes) {
          const a = bytes(aovBytes);
          if (a.byteLength !== 8 + input.byteLength) throw new Error('Expected exactly three 960x600 RGB planes');
          const h = new DataView(a.buffer, a.byteOffset, 8);
          if (h.getUint32(0, true) !== width || h.getUint32(4, true) !== height) throw new Error('Expected 960x600');
          new Uint8Array(memory, input.byteOffset, input.byteLength).set(a.subarray(8));
        },
        run() {
          this.scale = wasm.run();
          return output; // borrowed, remains valid until the next run
        },
      };
    },
  };
})();
