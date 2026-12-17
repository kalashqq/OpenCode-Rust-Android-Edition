import { Channel, invoke } from "@tauri-apps/api/core"
export type Action = { resolved?: number; ask?: number; tool?: string; input?: Record<string, string>; delta?: string }
export type Entry = { path: string; line?: number; text?: string }
export type Message = { role: string; text: string }
export type Session = { id: number; title: string }
export type GitState = { branch: string | null; branches: string[]; diff: string }
export type Config = { model?: string; mcp: string[]; default_agent?: string }
export function request<T>(op: string, data: Record<string, unknown>, onEvent?: (e: Action) => void) {
  const events = new Channel<Action>()
  if (onEvent) events.onmessage = onEvent
  return invoke<T>("request", { op, data, events })
}
export const decide = (id: number, allow: boolean) => invoke("decide", { id, allow })
export const stop = () => invoke("stop")
