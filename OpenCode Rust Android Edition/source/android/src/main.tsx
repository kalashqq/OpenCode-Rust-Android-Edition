import "./compat"
import { createSignal, onMount, For, Show, Switch, Match, lazy } from "solid-js"
import { render } from "solid-js/web"
import {
  ArrowUp,
  ArrowUpRight,
  ArrowLeft,
  Check,
  ChevronDown,
  FileCode2,
  FilePlus2,
  Folder,
  FolderOpen,
  GitBranch,
  ImagePlus,
  Menu,
  MessageSquare,
  Moon,
  Paperclip,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  Square,
  Sun,
  Terminal,
  X,
  ShieldCheck,
  MessagesSquare,
  Code2,
  ListChecks,
  FolderInput,
  FolderOutput,
  GitFork,
  Languages,
  SquarePen,
  Save,
} from "lucide-solid"
import { request, stop, decide, Action, Entry, GitState, Session, Message } from "./api"
import { profile, Settings } from "./settings"
import { Markdown } from "./markdown"
import Preferences from "./preferences"
import "./style.css"

const Editor = lazy(() => import("./editor"))
type Tab = "chat" | "files" | "git" | "terminal"
function App() {
  const [ru, setRu] = createSignal((localStorage.lang || navigator.language).startsWith("ru"))
  const [dark, setDark] = createSignal(
    localStorage.theme ? localStorage.theme === "dark" : matchMedia("(prefers-color-scheme:dark)").matches,
  )
  const t = (en: string, ruText: string) => (ru() ? ruText : en)
  const [configured, setConfigured] = createSignal(Boolean(localStorage.provider))
  const [settings, setSettings] = createSignal<Settings>(profile(localStorage.provider || "openai"))
  const [projects, setProjects] = createSignal<string[]>([])
  const [project, setProject] = createSignal(localStorage.project || "Workspace")
  const [sessions, setSessions] = createSignal<Session[]>([])
  const [id, setId] = createSignal(0)
  const [messages, setMessages] = createSignal<Message[]>([])
  const [tab, setTab] = createSignal<Tab>("chat")
  const [drawer, setDrawer] = createSignal(false)
  const [prefs, setPrefs] = createSignal(false)
  const [busy, setBusy] = createSignal(false)
  const [loading, setLoading] = createSignal(false)
  const [mode, setMode] = createSignal("build")
  const [draft, setDraft] = createSignal("")
  const [image, setImage] = createSignal<string>()
  const [attachments, setAttachments] = createSignal<string[]>([])
  const [log, setLog] = createSignal("")
  const [ask, setAsk] = createSignal<Action>()
  const [notice, setNotice] = createSignal("")
  const [files, setFiles] = createSignal<Entry[]>([])
  const [path, setPath] = createSignal("")
  const [query, setQuery] = createSignal("")
  const [doc, setDoc] = createSignal("")
  const [original, setOriginal] = createSignal("")
  const [git, setGit] = createSignal<GitState>()
  const [cmd, setCmd] = createSignal("")
  const [output, setOutput] = createSignal("")
  let timeline: HTMLDivElement | undefined
  let imageInput!: HTMLInputElement
  let composer!: HTMLTextAreaElement
  let toast: number
  const title = () => sessions().find((x) => x.id === id())?.title || t("New session", "Новый диалог")
  function notify(msg: unknown) {
    setNotice(String(msg))
    clearTimeout(toast)
    toast = window.setTimeout(() => setNotice(""), 5000)
  }
  async function act(f: () => Promise<unknown>) {
    if (loading()) return
    setLoading(true)
    try {
      await f()
    } catch (e) {
      notify(e)
    } finally {
      setLoading(false)
    }
  }
  function call<T>(op: string, args: Record<string, unknown> = {}) {
    return request<T>(op, { project: project(), id: id(), ...args })
  }
  function scroll() {
    requestAnimationFrame(() => {
      if (timeline) timeline.scrollTop = timeline.scrollHeight
    })
  }
  function clearChat() {
    setDraft("")
    setAttachments([])
    setImage(undefined)
    setLog("")
  }
  async function history() {
    setMessages(id() ? await call<Message[]>("history") : [])
    scroll()
  }
  function leave() {
    if (path() && doc() !== original() && !confirm(t("Discard unsaved edits?", "Сбросить несохранённые изменения?")))
      return false
    setPath("")
    return true
  }
  async function changeSession(n: number) {
    if (!leave()) return
    setId(n)
    localStorage.setItem("session:" + project(), String(n))
    clearChat()
    setTab("chat")
    setDrawer(false)
    await history()
  }
  async function openProject(name: string) {
    if (!leave()) return
    setProject(name)
    localStorage.project = name
    setCmd("")
    setOutput("")
    setQuery("")
    setGit(undefined)
    setFiles([])
    setSessions(await call<Session[]>("sessions"))
    const recent = Number(localStorage.getItem("session:" + name))
    await changeSession(sessions().find((s) => s.id === recent)?.id ?? sessions()[0]?.id ?? 0)
  }
  async function create(op: string) {
    const name = prompt(t("Project name", "Имя проекта"))?.trim()
    if (!name) return
    const url = op === "clone" ? prompt("HTTPS Git URL")?.trim() : ""
    if (op === "clone" && !url) return
    await call(op, { project: name, url })
    setProjects(await call<string[]>("projects"))
    await openProject(name)
  }
  onMount(() =>
    act(async () => {
      document.documentElement.dataset.boot = "ipc"
      const names = await call<string[]>("projects")
      if (!names.length) {
        await call("create")
        names.push(project())
      }
      setProjects(names)
      document.documentElement.dataset.boot = "storage"
      await openProject(names.includes(project()) ? project() : names[0])
      document.documentElement.dataset.boot = "ready"
    }),
  )
  async function search(value: string) {
    setFiles(await call<Entry[]>("list", { query: value }))
  }
  async function switchTab(next: Tab) {
    if (!leave()) return
    setTab(next)
    if (next === "files") {
      setQuery("")
      await search("")
    }
    if (next === "git") setGit(await call<GitState>("git"))
    if (next === "chat") scroll()
  }
  async function edit(name: string) {
    const content = await call<string>("read", { path: name })
    setOriginal(content)
    setDoc(content)
    setPath(name)
  }
  async function newFile() {
    const name = prompt(t("File path", "Путь к файлу"), "src/")?.trim()
    if (!name) return
    if (files().some((e) => e.path === name)) return edit(name)
    await call("create_file", { path: name })
    setQuery("")
    await search("")
    await edit(name)
  }
  function attach(name: string) {
    if (!attachments().includes(name)) {
      if (attachments().length >= 8) {
        notify(t("Up to 8 files", "До 8 файлов"))
        return
      }
      setAttachments([...attachments(), name])
    }
    setTab("chat")
    scroll()
  }
  function addImage(file?: File) {
    if (!file) return
    if (file.size >= 3100000 || !["image/png", "image/jpeg", "image/webp"].includes(file.type)) {
      notify("PNG, JPEG, WebP < 3 MB")
      return
    }
    const reader = new FileReader()
    reader.onload = () => setImage(String(reader.result))
    reader.onerror = () => notify(t("Cannot load image", "Ошибка чтения"))
    reader.readAsDataURL(file)
  }
  async function send() {
    const text = draft().trim()
    if (!text || busy() || loading()) return
    if (!configured()) {
      setPrefs(true)
      return
    }
    if (
      settings().provider === "server" &&
      !confirm(
        t(
          "Send to the remote OpenCode server? It controls tool permissions.",
          "Отправить запрос серверу OpenCode? Разрешениями управляет сервер.",
        ),
      )
    )
      return
    setBusy(true)
    const input = { text, mode: mode(), files: attachments(), image: image() }
    try {
      if (!id()) {
        setId(await call<number>("new", { title: text }))
        localStorage.setItem("session:" + project(), String(id()))
        setSessions(await call<Session[]>("sessions"))
      }
      setMessages([...messages(), { role: "user", text }])
      clearChat()
      scroll()
      await request("chat", { project: project(), id: id(), settings: settings(), prompt: input }, (e) => {
        if (e.resolved) setAsk(undefined)
        else if (e.ask) setAsk(e)
        else if (e.tool) setLog((l) => l + "\n› " + e.tool + "\n")
        else if (e.delta) setLog((l) => l + e.delta)
        scroll()
      })
    } catch (e) {
      notify(e)
      setDraft(text)
      setAttachments(input.files)
      setImage(input.image)
    } finally {
      setAsk(undefined)
      setLog("")
      await history().catch(notify)
      setBusy(false)
    }
  }
  async function answer(allow: boolean) {
    const event = ask()
    if (event?.ask) await decide(event.ask, allow)
    setAsk(undefined)
  }
  async function branch(name?: string) {
    const next = name || prompt(t("New branch name", "Имя новой ветки"))?.trim()
    if (!next || next === git()?.branch || !confirm(t("Switch to ", "Переключиться на ") + next + "?")) return
    await call("branch", { name: next, new: !name })
    await switchTab("git")
  }
  async function commit() {
    const message = prompt(t("Commit message", "Сообщение коммита"))
    if (!message) return
    const author = prompt(t("Author", "Автор"), localStorage.author || "")
    if (!author) return
    const email = prompt("Email", localStorage.email || "")
    if (
      !email ||
      !confirm(t("Commit all changes, including untracked files?", "Закоммитить все изменения, включая новые файлы?"))
    )
      return
    await call("commit", { message, author, email })
    localStorage.author = author
    localStorage.email = email
    await switchTab("git")
  }
  async function execute() {
    const command = cmd().trim()
    if (!command) return
    setCmd("")
    let result: string
    try {
      result = await call<string>("terminal", { command })
    } catch (e) {
      result = String(e)
    }
    setOutput((v) => (v + "\n$ " + command + "\n" + result + "\n").slice(-90000))
    scroll()
  }
  function changeTheme() {
    setDark(!dark())
    localStorage.theme = dark() ? "dark" : "light"
  }
  function changeLanguage() {
    setRu(!ru())
    localStorage.lang = ru() ? "ru" : "en"
    document.documentElement.lang = localStorage.lang
  }
  const tabs = () => [
    { id: "chat" as const, icon: MessageSquare, label: t("Chat", "Чат") },
    { id: "files" as const, icon: FolderOpen, label: t("Files", "Файлы") },
    { id: "git" as const, icon: GitBranch, label: "Git" },
    { id: "terminal" as const, icon: Terminal, label: t("Terminal", "Терминал") },
  ]
  const sidebar = () => (
    <aside classList={{ open: drawer() }}>
      <header>
        <b class="brand">
          <i class="mark" />
          opencode
        </b>
        <button class="phone" onClick={() => setDrawer(false)}>
          <X />
        </button>
      </header>
      <div class="scroll">
        <h4>{t("Projects", "Проекты")}</h4>
        <For each={projects()}>
          {(name) => (
            <button
              class="line"
              classList={{ selected: project() === name }}
              disabled={busy()}
              onClick={() => act(() => openProject(name))}
            >
              <Folder />
              <span>{name}</span>
              <Show when={name === project()}>
                <Check />
              </Show>
            </button>
          )}
        </For>
        <div class="actions">
          <button disabled={busy()} onClick={() => act(() => create("create"))}>
            <Plus />
            {t("New", "Новый")}
          </button>
          <button disabled={busy()} onClick={() => act(() => create("clone"))}>
            <GitFork />
            Clone
          </button>
          <button disabled={busy()} onClick={() => act(() => create("import"))}>
            <FolderInput />
            {t("Import", "Импорт")}
          </button>
          <button
            disabled={busy()}
            onClick={() =>
              act(async () => {
                if (
                  confirm(
                    t(
                      "Export all project files except .git to a new folder?",
                      "Экспортировать все файлы, кроме .git, в новую папку?",
                    ),
                  )
                ) {
                  await call("export")
                  notify(t("Exported", "Экспорт завершён"))
                }
              })
            }
          >
            <FolderOutput />
            {t("Export", "Экспорт")}
          </button>
        </div>
        <h4>{t("History", "История")}</h4>
        <button class="line" disabled={busy()} onClick={() => act(() => changeSession(0))}>
          <SquarePen />
          {t("New session", "Новый диалог")}
        </button>
        <For each={sessions()}>
          {(s) => (
            <button
              class="line"
              disabled={busy()}
              classList={{ selected: s.id === id() }}
              onClick={() => act(() => changeSession(s.id))}
            >
              <MessagesSquare />
              <span>{s.title}</span>
            </button>
          )}
        </For>
      </div>
      <footer class="row">
        <button onClick={changeLanguage}>
          <Languages />
          {ru() ? "EN" : "RU"}
        </button>
        <button onClick={changeTheme}>{dark() ? <Sun /> : <Moon />}</button>
        <button
          disabled={busy()}
          onClick={() => {
            setDrawer(false)
            setPrefs(true)
          }}
        >
          <Settings2 />
          {t("Model", "Модель")}
        </button>
      </footer>
    </aside>
  )
  return (
    <div class="app" classList={{ dark: dark() }}>
      <Show when={drawer()}>
        <div class="shade" onClick={() => setDrawer(false)} />
      </Show>
      {sidebar()}
      <main>
        <header class="top">
          <button class="phone" aria-label={t("Menu", "Меню")} onClick={() => setDrawer(true)}>
            <Menu />
          </button>
          <div class="title">
            <small>{project()}</small>
            <strong>{tab() === "chat" ? title() : tabs().find((x) => x.id === tab())?.label}</strong>
          </div>
          <button disabled={busy()} onClick={() => setPrefs(true)} aria-label={t("Settings", "Настройки")}>
            <Settings2 />
          </button>
          <button
            class="tonal"
            disabled={busy()}
            onClick={() => act(() => changeSession(0))}
            aria-label={t("New chat", "Новый чат")}
          >
            <SquarePen />
          </button>
        </header>
        <Switch>
          <Match when={tab() === "chat"}>
            <div ref={timeline} class="scroll chat">
              <Show when={!messages().length && !busy()}>
                <div class="empty">
                  <div class="logo">
                    <i class="mark" />
                  </div>
                  <h1>{t("What shall we build?", "Что создадим?")}</h1>
                  <p>{t("Work with your project on this device.", "Работайте с проектом на этом устройстве.")}</p>
                  <button
                    class="proposal"
                    onClick={() => {
                      setMode("plan")
                      setDraft(t("Explain the structure of this project.", "Объясни структуру проекта."))
                      composer.focus()
                    }}
                  >
                    <ListChecks />
                    {t("Explore the project", "Изучить проект")}
                    <ArrowUpRight />
                  </button>
                  <button
                    class="proposal"
                    onClick={() => {
                      setMode("build")
                      setDraft(t("Create a README.md describing the project.", "Создай README.md с описанием проекта."))
                      composer.focus()
                    }}
                  >
                    <Code2 />
                    {t("Write a README", "Написать README")}
                    <ArrowUpRight />
                  </button>
                  <Show when={!configured()}>
                    <button class="link" onClick={() => setPrefs(true)}>
                      {t("Connect a provider", "Подключить провайдера")}
                    </button>
                  </Show>
                </div>
              </Show>
              <For each={messages()}>
                {(item) => (
                  <article class={item.role}>
                    <Show when={item.role === "assistant"} fallback={<div>{item.text}</div>}>
                      <b class="brand">
                        <i class="mark" />
                        opencode
                      </b>
                      <Markdown text={item.text} copy={t("Copy", "Копировать")} />
                    </Show>
                  </article>
                )}
              </For>
              <Show when={busy()}>
                <article class="stream">
                  {log()}
                  <i class="pulse" />
                </article>
              </Show>
            </div>
            <section class="compose">
              <div class="attachments">
                <For each={attachments()}>
                  {(name) => (
                    <button onClick={() => setAttachments((v) => v.filter((f) => f !== name))}>
                      {name}
                      <X />
                    </button>
                  )}
                </For>
                <Show when={image()}>
                  <button onClick={() => setImage(undefined)}>
                    <img src={image()} />
                    <X />
                  </button>
                </Show>
              </div>
              <textarea
                ref={composer}
                rows={2}
                value={draft()}
                onInput={(e) => setDraft(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.ctrlKey && e.key === "Enter") void send()
                }}
                placeholder={t("Ask about your code…", "Спросите о коде…")}
              />
              <div class="row">
                <button
                  disabled={busy()}
                  class="mode"
                  classList={{ plan: mode() === "plan" }}
                  onClick={() => setMode(mode() === "build" ? "plan" : "build")}
                >
                  {mode() === "build" ? "Build" : "Plan"}
                  <ChevronDown size={15} />
                </button>
                <button class="model" disabled={busy()} onClick={() => setPrefs(true)}>
                  <span>{settings().model || "Server"}</span>
                </button>
                <button
                  disabled={busy()}
                  onClick={() => act(() => switchTab("files"))}
                  aria-label={t("Attach a file", "Прикрепить файл")}
                >
                  <Paperclip />
                </button>
                <input
                  type="file"
                  accept="image/png,image/jpeg,image/webp"
                  hidden
                  ref={imageInput}
                  onChange={(e) => {
                    addImage(e.currentTarget.files?.[0])
                    e.currentTarget.value = ""
                  }}
                />
                <button
                  disabled={busy() || settings().provider === "server"}
                  onClick={() => imageInput.click()}
                  aria-label={t("Image", "Фото")}
                >
                  <ImagePlus />
                </button>
                <button
                  class="primary send"
                  disabled={!busy() && !draft().trim()}
                  onClick={() => (busy() ? stop().catch(notify) : send())}
                  aria-label={t("Send or stop", "Отправить или остановить")}
                >
                  {busy() ? <Square /> : <ArrowUp />}
                </button>
              </div>
            </section>
          </Match>
          <Match when={tab() === "files"}>
            <Show
              when={path()}
              fallback={
                <>
                  <form
                    class="bar row"
                    onSubmit={(e) => {
                      e.preventDefault()
                      void act(() => search(query()))
                    }}
                  >
                    <input
                      type="search"
                      placeholder={t("Search source", "Поиск по коду")}
                      value={query()}
                      onInput={(e) => setQuery(e.currentTarget.value)}
                    />
                    <button aria-label={t("Search", "Искать")}>
                      <Search />
                    </button>
                    <button
                      type="button"
                      class="tonal"
                      onClick={() => act(newFile)}
                      aria-label={t("Create file", "Создать файл")}
                    >
                      <FilePlus2 />
                    </button>
                  </form>
                  <div class="scroll">
                    <For each={files()} fallback={<p class="muted">{t("No files found", "Файлы не найдены")}</p>}>
                      {(entry) => (
                        <div class="file row">
                          <button class="line" onClick={() => act(() => edit(entry.path))}>
                            <FileCode2 />
                            <span>
                              {entry.path}
                              <Show when={entry.line}>
                                <small>
                                  {entry.line} · {entry.text}
                                </small>
                              </Show>
                            </span>
                          </button>
                          <button onClick={() => attach(entry.path)} aria-label={t("Attach", "Прикрепить")}>
                            <Paperclip />
                          </button>
                        </div>
                      )}
                    </For>
                  </div>
                </>
              }
            >
              <div class="bar row">
                <button onClick={leave}>
                  <ArrowLeft />
                </button>
                <strong>
                  {path()}
                  {doc() !== original() ? " *" : ""}
                </strong>
                <button
                  class="primary"
                  disabled={doc() === original()}
                  onClick={() =>
                    act(async () => {
                      const content = doc()
                      await call("write", { path: path(), content })
                      setOriginal(content)
                      notify(t("Saved", "Сохранено"))
                    })
                  }
                >
                  <Save />
                  {t("Save", "Сохранить")}
                </button>
              </div>
              <Editor path={path()} doc={doc()} dark={dark()} change={setDoc} />
            </Show>
          </Match>
          <Match when={tab() === "git"}>
            <div class="bar row">
              <GitBranch />
              <select
                value={git()?.branch || ""}
                onChange={(e) => {
                  const v = e.currentTarget.value
                  e.currentTarget.value = git()?.branch || ""
                  void act(() => branch(v))
                }}
              >
                <Show when={!git()?.branch}>
                  <option value="">{t("No commits", "Нет коммитов")}</option>
                </Show>
                <For each={git()?.branches}>{(name) => <option selected={name === git()?.branch}>{name}</option>}</For>
              </select>
              <button disabled={!git()?.branch} onClick={() => act(() => branch())}>
                <Plus />
              </button>
              <button onClick={() => act(() => switchTab("git"))}>
                <RefreshCw />
              </button>
            </div>
            <div class="scroll">
              <Show when={git()?.diff} fallback={<p class="muted">{t("No changes", "Нет изменений")}</p>}>
                <pre class="diff">
                  <For each={git()?.diff.split("\n")}>
                    {(l) => (
                      <div
                        class={
                          l.startsWith("+") ? "add" : l.startsWith("-") ? "remove" : l.startsWith("@@") ? "hunk" : ""
                        }
                      >
                        {l || " "}
                      </div>
                    )}
                  </For>
                </pre>
              </Show>
            </div>
            <Show when={git()?.diff}>
              <footer>
                <button class="primary" onClick={() => act(commit)}>
                  <Check />
                  {t("Commit all", "Создать коммит")}
                </button>
              </footer>
            </Show>
          </Match>
          <Match when={tab() === "terminal"}>
            <div ref={timeline} class="scroll term">
              <small>
                {t(
                  "Built-in commands only. Type help to list them.",
                  "Только встроенные команды. Введите help для списка.",
                )}
              </small>
              <pre>{output()}</pre>
            </div>
            <form
              class="bar row"
              onSubmit={(e) => {
                e.preventDefault()
                void act(execute)
              }}
            >
              <code>$</code>
              <input
                autocapitalize="off"
                spellcheck={false}
                value={cmd()}
                placeholder="help"
                onInput={(e) => setCmd(e.currentTarget.value)}
              />
              <button class="primary">
                <ArrowUp />
              </button>
            </form>
          </Match>
        </Switch>
        <nav>
          <For each={tabs()}>
            {(item) => (
              <button
                disabled={busy()}
                classList={{ active: tab() === item.id }}
                onClick={() => act(() => switchTab(item.id))}
              >
                <span>
                  <item.icon />
                </span>
                {item.label}
              </button>
            )}
          </For>
        </nav>
      </main>
      <Show when={prefs()}>
        <div class="overlay">
          <Preferences
            project={project()}
            active={settings()}
            t={t}
            fail={notify}
            close={() => setPrefs(false)}
            apply={(s) => {
              localStorage.provider = s.provider
              setConfigured(true)
              setSettings(s)
            }}
          />
        </div>
      </Show>
      <Show when={ask()}>
        {(e) => (
          <div class="overlay">
            <section class="sheet approval">
              <header>
                <ShieldCheck />
                <h2>{t("Allow this action?", "Разрешить действие?")}</h2>
              </header>
              <div class="scroll">
                <b>{e().tool}</b>
                <For each={Object.entries(e().input || {})}>
                  {([name, value]) => (
                    <>
                      <h4>{name}</h4>
                      <pre>{typeof value === "string" ? value : JSON.stringify(value, null, 2)}</pre>
                    </>
                  )}
                </For>
              </div>
              <footer class="row">
                <button onClick={() => answer(false)}>{t("Deny", "Запретить")}</button>
                <button class="primary" onClick={() => answer(true)}>
                  {t("Allow once", "Разрешить один раз")}
                </button>
              </footer>
            </section>
          </div>
        )}
      </Show>
      <Show when={loading()}>
        <div class="progress" />
      </Show>
      <Show when={notice()}>
        <button class="toast" onClick={() => setNotice("")}>
          {notice()}
        </button>
      </Show>
    </div>
  )
}
render(App, document.getElementById("app")!)
document.getElementById("launch")?.remove()
