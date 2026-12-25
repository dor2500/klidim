import { contextBridge, ipcRenderer } from 'electron'

type Request = { name: string; data: Uint8Array } | { song: string } | { stop: true } | { failed: true }

contextBridge.exposeInMainWorld('api', {
  openMidi: (): Promise<{ name: string; data: Uint8Array } | null> => ipcRenderer.invoke('open-midi'),
  saveMidi: (name: string, data: Uint8Array): Promise<string | null> =>
    ipcRenderer.invoke('save-midi', name, data),
  takeRequest: (): Promise<Request | null> => ipcRenderer.invoke('take-request'),
  onRequest: (cb: () => void): (() => void) => {
    const listener = (): void => cb()
    ipcRenderer.on('request', listener)
    return () => ipcRenderer.removeListener('request', listener)
  },
  isPortable: Boolean(process.env.PORTABLE_EXECUTABLE_FILE),
  getScreenSource: (): Promise<string | null> => ipcRenderer.invoke('get-screen-source'),
  saveMedia: (defaultName: string, ext: string, data: Uint8Array): Promise<string | null> =>
    ipcRenderer.invoke('save-media', defaultName, ext, data),
  installUpdate: (url: string, fileName: string): Promise<{ ok: boolean; error?: string }> =>
    ipcRenderer.invoke('install-update', url, fileName),
  onUpdateProgress: (cb: (pct: number) => void): (() => void) => {
    const listener = (_e: unknown, pct: number): void => cb(pct)
    ipcRenderer.on('update-progress', listener)
    return () => ipcRenderer.removeListener('update-progress', listener)
  }
})
