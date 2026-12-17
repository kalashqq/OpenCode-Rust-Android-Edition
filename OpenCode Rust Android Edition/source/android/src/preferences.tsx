import { createSignal, For, Show } from "solid-js"
import { createStore, reconcile } from "solid-js/store"
import { Check, RefreshCw, ShieldCheck, X } from "lucide-solid"
import { providers, profile, Settings } from "./settings"
import { request, Config } from "./api"

export default function Preferences(props: {
  t: (en: string, ru: string) => string
  project: string
  active: Settings
  close: () => void
  apply: (s: Settings) => void
  fail: (error: unknown) => void
}) {
  const t = props.t
  const [s, update] = createStore({ ...props.active })
  const [key, setKey] = createSignal("")
  const [headers, setHeaders] = createSignal("")
  const [clear, setClear] = createSignal(false)
  const [models, setModels] = createSignal<string[]>([])
  const [loading, setLoading] = createSignal(false)
  const [suggestions, setSuggestions] = createSignal<Config>()
  const select = (id: string) => {
    update(reconcile(profile(id)))
    setModels([])
    setKey("")
    setHeaders("")
    setClear(false)
  }
  const server = () => s.provider === "server"
  async function save(discover: boolean) {
    if (loading()) return
    setLoading(true)
    try {
      const settings = { ...s, base: s.base.trim().replace(/\/+$/, ""), model: s.model.trim() }
      const params = { settings, project: props.project }
      await request("save", { ...params, key: key().trim(), headers: headers().trim(), clear: clear() })
      setKey("")
      setHeaders("")
      setClear(false)
      localStorage.setItem("profile:" + s.provider, JSON.stringify(settings))
      if (discover) {
        setModels(await request<string[]>("models", params))
      } else {
        props.apply(settings)
        props.close()
      }
    } catch (e) {
      props.fail(e)
    } finally {
      setLoading(false)
    }
  }
  async function load() {
    try {
      setSuggestions(await request<Config>("config", { project: props.project }))
    } catch (e) {
      props.fail(e)
    }
  }
  function useModel(value: string) {
    const [id, ...rest] = value.split("/")
    if (Object.keys(providers).includes(id) && rest.length) select(id)
    update("model", rest.length ? rest.join("/") : id)
  }
  return (
    <section class="sheet">
      <header>
        <h2>{t("Model settings", "Настройки модели")}</h2>
        <button onClick={props.close}>
          <X />
        </button>
      </header>
      <div class="scroll fields">
        <label>
          {t("Provider", "Провайдер")}
          <select value={s.provider} onChange={(e) => select(e.currentTarget.value)}>
            <For each={Object.keys(providers)}>
              {(id) => (
                <option selected={s.provider === id} value={id}>
                  {providers[id][0]}
                </option>
              )}
            </For>
          </select>
        </label>
        <label>
          Base URL
          <input
            type="url"
            value={s.base}
            onInput={(e) => update("base", e.currentTarget.value)}
            autocapitalize="off"
            spellcheck={false}
          />
        </label>
        <label>
          {server() ? t("Server password", "Пароль сервера") : "API Key"}
          <input
            autocomplete="new-password"
            type="password"
            value={key()}
            onInput={(e) => setKey(e.currentTarget.value)}
            placeholder={t("Leave blank to keep", "Пусто — оставить прежний")}
          />
        </label>
        <small>
          <ShieldCheck size={16} /> Android Keystore ·{" "}
          {t("Credentials are tied to this URL", "Секреты привязаны к этому URL")}
        </small>
        <Show
          when={!server()}
          fallback={
            <>
              <label>
                {t("Remote directory", "Папка на сервере")}
                <input value={s.directory} onInput={(e) => update("directory", e.currentTarget.value)} />
              </label>
              <small>
                {t(
                  "The server controls execution and permissions. Use only a trusted host.",
                  "Сервер управляет выполнением и разрешениями. Используйте доверенный сервер.",
                )}
              </small>
            </>
          }
        >
          <label>
            Model ID
            <div class="row">
              <input value={s.model} onInput={(e) => update("model", e.currentTarget.value)} autocapitalize="off" />
              <button
                class="tonal"
                disabled={loading()}
                onClick={() => save(true)}
                aria-label={t("Save and fetch models", "Сохранить и загрузить модели")}
              >
                <RefreshCw classList={{ spin: loading() }} />
              </button>
            </div>
          </label>
          <Show when={models().length}>
            <select onChange={(e) => update("model", e.currentTarget.value)}>
              <option disabled selected>
                {t("Choose a model", "Выбрать модель")}
              </option>
              <For each={models()}>{(m) => <option>{m}</option>}</For>
            </select>
          </Show>
          <div class="row">
            <label>
              Temperature
              <input
                type="number"
                placeholder="Auto"
                value={s.temperature ?? ""}
                min="0"
                max="2"
                step="0.1"
                onChange={(e) =>
                  update("temperature", e.currentTarget.value === "" ? null : Number(e.currentTarget.value))
                }
              />
            </label>
            <label>
              Max tokens
              <input
                type="number"
                min="1"
                max="131072"
                value={s.max_tokens}
                onChange={(e) => update("max_tokens", Number(e.currentTarget.value))}
              />
            </label>
          </div>
          <label>
            Reasoning effort
            <select onChange={(e) => update("effort", e.currentTarget.value)}>
              <For each={["", "minimal", "low", "medium", "high", "xhigh"]}>
                {(v) => (
                  <option selected={s.effort === v} value={v}>
                    {v || "Auto"}
                  </option>
                )}
              </For>
            </select>
          </label>
          <label>
            MCP · Streamable HTTP
            <input
              type="url"
              placeholder="https://…"
              value={s.mcp}
              onInput={(e) => update("mcp", e.currentTarget.value)}
            />
          </label>
          <label class="check">
            <input
              type="checkbox"
              checked={s.auto_read}
              onChange={(e) => update("auto_read", e.currentTarget.checked)}
            />
            {t("Let this model read project files without asking", "Разрешить модели читать проект без подтверждения")}
          </label>
          <label class="check">
            <input type="checkbox" checked={s.plugins} onChange={(e) => update("plugins", e.currentTarget.checked)} />
            {t("Enable sandboxed WebAssembly tools", "Включить изолированные инструменты WebAssembly")}
          </label>
          <button class="tonal" onClick={load}>
            {t("Read project settings", "Настройки из проекта")} · opencode.json
          </button>
          <Show when={suggestions()}>
            {(v) => (
              <div class="fields">
                <Show when={v().model}>
                  {(model) => (
                    <button class="tonal" onClick={() => useModel(model())}>
                      {model()}
                    </button>
                  )}
                </Show>
                <For each={v().mcp}>
                  {(url) => (
                    <button class="tonal" onClick={() => update("mcp", url)}>
                      {url}
                    </button>
                  )}
                </For>
                <Show when={!v().model && !v().mcp.length}>
                  <small>{t("No model or MCP URL found", "Нет модели или URL MCP")}</small>
                </Show>
              </div>
            )}
          </Show>
        </Show>
        <label>
          {t("HTTP headers · JSON", "HTTP-заголовки · JSON")}
          <input
            type="password"
            autocomplete="new-password"
            value={headers()}
            onInput={(e) => setHeaders(e.currentTarget.value)}
            placeholder='{"X-Header":"value"}'
          />
        </label>
        <label class="check">
          <input type="checkbox" checked={clear()} onChange={(e) => setClear(e.currentTarget.checked)} />
          {t("Clear stored credentials on save", "Удалить прежние секреты при сохранении")}
        </label>
      </div>
      <footer>
        <button class="primary" disabled={loading() || !s.base || (!s.model && !server())} onClick={() => save(false)}>
          <Check />
          {t("Save", "Сохранить")}
        </button>
      </footer>
    </section>
  )
}
