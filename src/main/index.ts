import { app, BrowserWindow, desktopCapturer, dialog, ipcMain, net, protocol, session, shell } from 'electron'
import { basename, join, normalize, resolve, sep } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createWriteStream } from 'node:fs'
import { readFile, stat, writeFile } from 'node:fs/promises'

// The renderer is served from app://piano/ so that fetch() can load the piano samples.
protocol.registerSchemesAsPrivileged([
  { scheme: 'app', privileges: { standard: true, secure: true, supportFetchAPI: true, stream: true } }
])
app.commandLine.appendSwitch('autoplay-policy', 'no-user-gesture-required')

const BG = '#0b0c10'
const MAX_MIDI_BYTES = 5_000_000

// ---------- requests from other programs ----------
// Klidim.exe song.mid          open the file and play it
// Klidim.exe --play=hatikvah   play a built-in song
// Klidim.exe --stop            stop the song
// A second launch hands its request to the window that is already open.
type Request = { file: string } | { song: string } | { stop: true }
let waiting: Request | null = null

function requestFrom(argv: string[], folder: string): Request | null {
  for (const arg of argv.slice(1)) {
    if (arg === '--stop') return { stop: true }
    if (arg.startsWith('--play=')) return { song: arg.slice('--play='.length) }
    if (!arg.startsWith('-') && /\.midi?$/i.test(arg)) return { file: resolve(folder, arg) }
  }
  return null
}

if (app.requestSingleInstanceLock()) waiting = requestFrom(process.argv, process.cwd())
else app.exit()

app.on('second-instance', (_e, argv, folder) => {
  const request = requestFrom(argv, folder)
  const win = BrowserWindow.getAllWindows()[0]
  if (request) waiting = request
  if (!win) return
  if (!request || !('stop' in request)) {
    if (win.isMinimized()) win.restore()
    win.focus()
  }
  if (request) win.webContents.send('request')
})

function createWindow(): void {
  const win = new BrowserWindow({
    width: 1440,
    height: 920,
    minWidth: 1024,
    minHeight: 660,
    show: false,
    backgroundColor: BG,
    title: 'קלידים',
    titleBarStyle: 'hidden',
    titleBarOverlay: { color: BG, symbolColor: '#d6d3cd', height: 48 },
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      // A song keeps its beat while another window covers this one.
      backgroundThrottling: false,
      sandbox: false
    }
  })
  win.once('ready-to-show', () => win.show())
  if (process.env['ELECTRON_RENDERER_URL']) win.loadURL(process.env['ELECTRON_RENDERER_URL'])
  else win.loadURL('app://piano/index.html')
}

app.whenReady().then(() => {
  const root = normalize(join(__dirname, '../renderer'))
  protocol.handle('app', (req) => {
    const p = normalize(join(root, decodeURIComponent(new URL(req.url).pathname)))
    if (p !== root && !p.startsWith(root + sep)) return new Response('forbidden', { status: 403 })
    return net.fetch(pathToFileURL(p).toString())
  })

  const allowPerm = (perm: string): boolean =>
    perm === 'midi' || perm === 'midiSysex' || perm === 'media' || perm === 'display-capture'
  session.defaultSession.setPermissionRequestHandler((_wc, perm, cb) => cb(allowPerm(perm)))
  session.defaultSession.setPermissionCheckHandler((_wc, perm) => allowPerm(perm))
  session.defaultSession.setDisplayMediaRequestHandler(async (_request, callback) => {
    const sources = await desktopCapturer.getSources({ types: ['window'] })
    const match = sources.find((s) => s.name.includes('קלידים') || s.name.includes('Klidim')) ?? sources[0]
    if (match) callback({ video: match })
    else callback({})
  })

  ipcMain.handle('open-midi', async (e) => {
    const win = BrowserWindow.fromWebContents(e.sender)!
    const r = await dialog.showOpenDialog(win, {
      title: 'פתיחת שיר',
      properties: ['openFile'],
      filters: [{ name: 'קובצי MIDI', extensions: ['mid', 'midi'] }]
    })
    if (r.canceled || !r.filePaths[0]) return null
    const data = await readFile(r.filePaths[0])
    return { name: basename(r.filePaths[0]), data: new Uint8Array(data) }
  })

  ipcMain.handle('take-request', async () => {
    const request = waiting
    waiting = null
    if (!request || !('file' in request)) return request
    try {
      if ((await stat(request.file)).size > MAX_MIDI_BYTES) return { failed: true }
      return { name: basename(request.file), data: new Uint8Array(await readFile(request.file)) }
    } catch {
      return { failed: true }
    }
  })

  ipcMain.handle('save-midi', async (e, name: string, data: Uint8Array) => {
    const win = BrowserWindow.fromWebContents(e.sender)!
    const r = await dialog.showSaveDialog(win, {
      title: 'שמירת ההקלטה',
      defaultPath: name,
      filters: [{ name: 'קובץ MIDI', extensions: ['mid'] }]
    })
    if (r.canceled || !r.filePath) return null
    await writeFile(r.filePath, Buffer.from(data))
    return r.filePath
  })

  ipcMain.handle('install-update', async (e, url: string, fileName: string) => {
    try {
      const parsed = new URL(url)
      const allowed =
        parsed.protocol === 'https:' &&
        (parsed.hostname === 'github.com' ||
          parsed.hostname.endsWith('.githubusercontent.com') ||
          parsed.hostname === 'github.com')
      if (!allowed) return { ok: false, error: 'כתובת הורדה לא מורשית' }

      const res = await net.fetch(url)
      if (!res.ok || !res.body) return { ok: false, error: `שגיאת הורדה (${res.status})` }

      const total = Number(res.headers.get('content-length') || 0)
      const safeName = basename(fileName).replace(/[^\w.\-]/g, '_')
      const dest = join(app.getPath('temp'), safeName)

      const reader = res.body.getReader()
      const stream = createWriteStream(dest)
      let loaded = 0
      while (true) {
        const { done, value } = await reader.read()
        if (done) break
        if (value) {
          loaded += value.byteLength
          stream.write(value)
          if (total > 0) e.sender.send('update-progress', Math.min(99, Math.round((loaded / total) * 100)))
        }
      }
      await new Promise<void>((resolve, reject) => {
        stream.end(() => resolve())
        stream.on('error', reject)
      })
      e.sender.send('update-progress', 100)

      const openErr = await shell.openPath(dest)
      if (openErr) return { ok: false, error: openErr }
      setTimeout(() => app.quit(), 600)
      return { ok: true }
    } catch (err) {
      return { ok: false, error: err instanceof Error ? err.message : 'שגיאה בהתקנת העדכון' }
    }
  })

  ipcMain.handle('get-screen-source', async () => {
    const sources = await desktopCapturer.getSources({ types: ['window'] })
    const match = sources.find((s) => s.name.includes('קלידים') || s.name.includes('Klidim')) ?? sources[0]
    return match ? match.id : null
  })

  ipcMain.handle('save-media', async (e, defaultName: string, ext: string, data: Uint8Array) => {
    const win = BrowserWindow.fromWebContents(e.sender)!
    const r = await dialog.showSaveDialog(win, {
      title: 'שמירת הקלטה',
      defaultPath: defaultName,
      filters: [{ name: ext.toUpperCase(), extensions: [ext] }]
    })
    if (r.canceled || !r.filePath) return null
    await writeFile(r.filePath, Buffer.from(data))
    return r.filePath
  })

  createWindow()
})

app.on('window-all-closed', () => app.quit())
