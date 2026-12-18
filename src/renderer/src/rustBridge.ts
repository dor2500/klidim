// Bridge between the Klidim React UI and the 100% Rust klidim-core backend (via wry IPC).

export const isRustDesktop = (): boolean =>
  Boolean((window as unknown as { __KLIDIM_RUST__?: boolean }).__KLIDIM_RUST__)

export function rustSend(cmd: Record<string, unknown>): void {
  const w = window as unknown as { ipc?: { postMessage: (s: string) => void } }
  if (w.ipc?.postMessage) {
    w.ipc.postMessage(JSON.stringify(cmd))
  }
}

export type RustEventHandler = (ev: { type: string; [key: string]: unknown }) => void

const listeners = new Set<RustEventHandler>()

export function onRustEvent(fn: RustEventHandler): () => void {
  listeners.add(fn)
  return () => listeners.delete(fn)
}

;(window as unknown as { __onRustEvent?: (ev: { type: string; [key: string]: unknown }) => void }).__onRustEvent = (
  ev
) => {
  for (const fn of listeners) fn(ev)
}
