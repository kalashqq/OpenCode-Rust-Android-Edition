import DOMPurify from "dompurify"
import { marked } from "marked"
import { createEffect } from "solid-js"
export function Markdown(props: { text: string; copy: string }) {
  let el!: HTMLDivElement
  createEffect(() => {
    const safe = DOMPurify.sanitize(marked.parse(props.text, { async: false }), {
      ALLOWED_TAGS: [
        "p",
        "blockquote",
        "b",
        "strong",
        "pre",
        "code",
        "em",
        "ol",
        "ul",
        "li",
        "h1",
        "h2",
        "h3",
        "h4",
        "table",
        "thead",
        "tbody",
        "tr",
        "td",
        "th",
        "hr",
        "del",
        "br",
      ],
      ALLOWED_ATTR: [],
      ALLOW_DATA_ATTR: false,
    })
    el.innerHTML = safe
    el.querySelectorAll("pre").forEach((block) => {
      const btn = document.createElement("button")
      const content = block.textContent || ""
      btn.innerText = props.copy
      btn.onclick = async () => {
        try {
          await navigator.clipboard.writeText(content)
          btn.innerText = "✓"
        } catch {
          btn.innerText = "!"
        }
      }
      block.prepend(btn)
    })
  })
  return <div class="md" ref={el} />
}
