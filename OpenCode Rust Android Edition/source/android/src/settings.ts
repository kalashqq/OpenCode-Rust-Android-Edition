export const providers: Record<string, string[]> = {
  openai: ["OpenAI", "https://api.openai.com/v1", "gpt-4.1-mini"],
  anthropic: ["Anthropic", "https://api.anthropic.com/v1", "claude-sonnet-4-5"],
  google: ["Google Gemini", "https://generativelanguage.googleapis.com/v1beta", "gemini-2.5-flash"],
  openrouter: ["OpenRouter", "https://openrouter.ai/api/v1", "openai/gpt-4.1-mini"],
  deepseek: ["DeepSeek", "https://api.deepseek.com", "deepseek-chat"],
  xai: ["xAI", "https://api.x.ai/v1", "grok-4"],
  groq: ["Groq", "https://api.groq.com/openai/v1", "llama-3.3-70b-versatile"],
  mistral: ["Mistral", "https://api.mistral.ai/v1", "mistral-small-latest"],
  ollama: ["Ollama", "http://192.168.1.10:11434/v1", "llama3.2"],
  custom: ["OpenAI Compatible", "", ""],
  server: ["OpenCode Server", "", ""],
}
export function preset(provider: string) {
  const [, base, model] = providers[provider]
  return {
    provider,
    base,
    model,
    temperature: null as number | null,
    max_tokens: 4096,
    effort: "",
    auto_read: false,
    plugins: false,
    mcp: "",
    directory: "",
  }
}
export type Settings = ReturnType<typeof preset>
export function profile(id: string): Settings {
  const s = localStorage.getItem("profile:" + id)
  return s ? JSON.parse(s) : preset(id)
}
