// Android 12 can ship with WebView 91. The Markdown lexer uses Array.at.
if (typeof Array.prototype.at !== "function") {
  Object.defineProperty(Array.prototype, "at", {
    configurable: true,
    writable: true,
    value(this: unknown[], index: number) {
      const n = Math.trunc(Number(index)) || 0
      const i = n < 0 ? this.length + n : n
      return i >= 0 && i < this.length ? this[i] : undefined
    },
  })
}
