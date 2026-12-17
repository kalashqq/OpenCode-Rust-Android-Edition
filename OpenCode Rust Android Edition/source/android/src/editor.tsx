import { onCleanup, onMount } from "solid-js"
import { basicSetup } from "codemirror"
import { EditorView } from "@codemirror/view"
import { EditorState, Compartment } from "@codemirror/state"
import { LanguageDescription } from "@codemirror/language"
import { languages } from "@codemirror/language-data"
import { oneDark } from "@codemirror/theme-one-dark"

export default function Editor(props: { path: string; doc: string; dark: boolean; change: (v: string) => void }) {
  let host!: HTMLDivElement
  let editor: EditorView | undefined
  onMount(() => {
    const syntax = new Compartment()
    const lang = LanguageDescription.matchFilename(languages, props.path)
    editor = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: props.doc,
        extensions: [
          basicSetup,
          EditorView.lineWrapping,
          props.dark ? oneDark : [],
          syntax.of([]),
          EditorView.updateListener.of((e) => {
            if (e.docChanged) props.change(e.state.doc.toString())
          }),
        ],
      }),
    })
    lang?.load().then((l) => editor?.dispatch({ effects: syntax.reconfigure(l) }))
  })
  onCleanup(() => {
    editor?.destroy()
    editor = undefined
  })
  return <div class="editor" ref={host} />
}
