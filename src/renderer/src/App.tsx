import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  engine,
  type ArcadeEvent,
  type ArcadeStats,
  type ArpMode,
  type Effects,
  type GrooveId,
  type HarmonizeMode,
  type LessonStats,
  type TeachEvent
} from './engine'
import { INSTRUMENTS, type InstrumentId } from './instruments'
import { LESSONS, loadProgress, saveStars, starsFor, type Lesson } from './lessons'
import { connectMidiInputs, pickMidi, saveSong, songFromMidi } from './midi'
import {
  buildChordPads,
  buildKeymap,
  codeLabel,
  detectChord,
  fmtTime,
  isBlack,
  keyNote,
  noteName,
  pianoRange,
  SCALE_ROOTS,
  scalePitchClasses,
  SCALES,
  type ScaleId,
  type Song
} from './music'
import { BUILTIN } from './songs'
import { Stage, TRACK_COLORS, type JudgePopup, type VisualMode } from './Stage'
import { Icon } from './icons'
import { AI_STYLES, composeAiSong, generateAiReply, type AiLevel, type AiStyle } from './ai'
import { HarmonicWheel } from './HarmonicWheel'
import { pickAudioFile, songFromAudio } from './audioToMidi'
import { isRustDesktop, onRustEvent, rustSend } from './rustBridge'

const APP_VERSION = '2.0.1'

type DesktopApi = {
  isPortable?: boolean
  installUpdate?: (url: string, fileName: string) => Promise<{ ok: boolean; error?: string }>
  onUpdateProgress?: (cb: (pct: number) => void) => () => void
}
const desktopApi = (): DesktopApi | undefined => (window as unknown as { api?: DesktopApi }).api

type ReleaseAsset = { name: string; url: string; size: number }

function pickPlatformAsset(assets: ReleaseAsset[]): ReleaseAsset | null {
  if (!assets.length) return null
  if (/Android/i.test(navigator.userAgent)) {
    return assets.find((a) => /\.apk$/i.test(a.name)) ?? null
  }
  const api = desktopApi()
  if (api?.isPortable) {
    return assets.find((a) => /portable.*\.exe$/i.test(a.name)) ?? assets.find((a) => /\.exe$/i.test(a.name)) ?? null
  }
  return assets.find((a) => /setup.*\.exe$/i.test(a.name)) ?? assets.find((a) => /\.exe$/i.test(a.name)) ?? null
}
type UpdateState = {
  checking: boolean
  latest: string | null
  hasUpdate: boolean
  url: string
  notes: string
  assets: ReleaseAsset[]
  checkedAt: string | null
  error: string | null
}

function isNewerVersion(latest: string, current: string): boolean {
  const a = latest.replace(/^v/i, '').split('.').map(Number)
  const b = current.replace(/^v/i, '').split('.').map(Number)
  for (let i = 0; i < 3; i++) {
    if ((a[i] || 0) > (b[i] || 0)) return true
    if ((a[i] || 0) < (b[i] || 0)) return false
  }
  return false
}

type Labels = 'keys' | 'notes' | 'none'
type ThemeId = 'brass' | 'aurora' | 'rosewood' | 'cyber' | 'forest' | 'ivory'
type KeyStyle = 'classic' | 'neon' | 'wood'

type Prefs = Effects & {
  volume: number
  octave: number
  labels: Labels
  instrument: InstrumentId
  layerInstrument: InstrumentId | 'none'
  layerMix: number
  touch: number
  bpm: number
  groove: GrooveId
  arpMode: ArpMode
  harmonize: HarmonizeMode
  scaleId: ScaleId
  scaleRoot: number
  showNoteNames: boolean
  visualizer: boolean
  visualMode: VisualMode
  showWheel: boolean
  showPads: boolean
  tuningHz: 432 | 440 | 442
  autoCheckUpdates: boolean
  theme: ThemeId
  keyStyle: KeyStyle
}

const THEMES: { id: ThemeId; name: string; bg: string; accent: string }[] = [
  { id: 'brass', name: 'אולפן זהב', bg: '#0b0c10', accent: '#e5a93c' },
  { id: 'aurora', name: 'אורורה', bg: '#090d16', accent: '#8b7cf6' },
  { id: 'rosewood', name: 'עץ רוזווד', bg: '#140c0b', accent: '#e08e6d' },
  { id: 'cyber', name: 'ניאון סייבר', bg: '#070a10', accent: '#22d3ee' },
  { id: 'forest', name: 'אמרלד לילה', bg: '#08110e', accent: '#34d399' },
  { id: 'ivory', name: 'אולם מואר', bg: '#f3f0e8', accent: '#b45309' }
]

const GROOVES: { id: GrooveId; name: string }[] = [
  { id: 'click', name: 'קליק' },
  { id: 'pop', name: 'פופ / רוק' },
  { id: 'ballad', name: 'בלדה' },
  { id: 'bossa', name: 'בוסה נובה' }
]

const DEFAULT_FX: Effects = { reverb: 0.27, delay: 0, delayTime: 0.25, brightness: 1, eqLow: 0, eqMid: 0, eqHigh: 0 }
const DEFAULTS: Prefs = {
  volume: 0.8,
  octave: 0,
  labels: 'keys',
  instrument: 'piano',
  layerInstrument: 'none',
  layerMix: 0.55,
  touch: 0.78,
  bpm: 100,
  groove: 'click',
  arpMode: 'up',
  harmonize: 'off',
  scaleId: 'none',
  scaleRoot: 0,
  showNoteNames: true,
  visualizer: true,
  visualMode: 'galaxy',
  showWheel: false,
  showPads: false,
  tuningHz: 440,
  autoCheckUpdates: true,
  theme: 'brass',
  keyStyle: 'classic',
  ...DEFAULT_FX
}
const PREFS_KEY = 'klidim-prefs'
const REC_KEY = 'klidim-recordings'

function loadPrefs(): Prefs {
  try {
    const parsed = { ...DEFAULTS, ...JSON.parse(localStorage.getItem(PREFS_KEY) || '{}') }
    if (parsed.instrument === 'custom') parsed.instrument = 'piano'
    return parsed
  } catch {
    return DEFAULTS
  }
}

function loadRecordings(): Song[] {
  try {
    const raw = JSON.parse(localStorage.getItem(REC_KEY) || '[]')
    return Array.isArray(raw) ? raw : []
  } catch {
    return []
  }
}

function saveRecordings(list: Song[]): void {
  try {
    localStorage.setItem(REC_KEY, JSON.stringify(list.slice(0, 10)))
  } catch {
    /* ignore quota errors */
  }
}

const fxOf = (p: Prefs): Effects => ({
  reverb: p.reverb,
  delay: p.delay,
  delayTime: p.delayTime,
  brightness: p.brightness,
  eqLow: p.eqLow ?? 0,
  eqMid: p.eqMid ?? 0,
  eqHigh: p.eqHigh ?? 0
})

type Teacher = { text: string; tone: 'info' | 'good' | 'bad' }
const PRAISE = ['יופי!', 'מצוין!', 'כל הכבוד!', 'נהדר!', 'בדיוק ככה!', 'איזה כישרון!']

export function App(): React.JSX.Element {
  const [status, setStatus] = useState<'loading' | 'ready' | 'error'>('loading')
  const [prefs, setPrefs] = useState<Prefs>(loadPrefs)
  const [transpose, setTranspose] = useState(0)
  const [sustain, setSustain] = useState(false)
  const [song, setSong] = useState<Song | null>(null)
  const [playing, setPlaying] = useState(false)
  const [loop, setLoop] = useState(false)
  const [loopAB, setLoopAB] = useState<{ a: number | null; b: number | null }>({ a: null, b: null })
  const [time, setTime] = useState(0)
  const [speed, setSpeed] = useState(1)
  const [muted, setMuted] = useState<number[]>([])
  const [recording, setRecording] = useState(false)
  const [recTime, setRecTime] = useState(0)
  const [recordings, setRecordings] = useState<Song[]>(loadRecordings)
  const [devices, setDevices] = useState<string[] | null>(null)
  const [menu, setMenu] = useState(false)
  const [themeMenu, setThemeMenu] = useState(false)
  const [help, setHelp] = useState(false)
  const [settings, setSettings] = useState(false)
  const [aiOpen, setAiOpen] = useState(false)
  const [aiStyle, setAiStyle] = useState<AiStyle>('classical')
  const [aiBars, setAiBars] = useState(8)
  const [aiLevel, setAiLevel] = useState<AiLevel>('medium')
  const [aiJam, setAiJam] = useState(false)
  const [updatesOpen, setUpdatesOpen] = useState(false)
  const [updatePct, setUpdatePct] = useState<number | null>(null)
  const [updateState, setUpdateState] = useState<UpdateState>({
    checking: false,
    latest: null,
    hasUpdate: false,
    url: 'https://github.com/dor2500/klidim/releases/latest',
    notes: '',
    assets: [],
    checkedAt: null,
    error: null
  })
  const [played, setPlayed] = useState(false)
  const [toast, setToast] = useState<string | null>(null)
  const [screenRec, setScreenRec] = useState(false)
  const [wavRec, setWavRec] = useState(false)
  const [rustStudioOpen, setRustStudioOpen] = useState(false)
  const [masterVol, setMasterVol] = useState(1.25)
  const [proFx, setProFx] = useState({ drive: 0, chorus: 0.12, phaser: 0, pitchBend: 0, modWheel: 0 })
  const [splitCfg, setSplitCfg] = useState<{ enabled: boolean; note: number; left: InstrumentId }>({
    enabled: false,
    note: 60,
    left: 'bass'
  })
  const [sf2Name, setSf2Name] = useState<string | null>(null)
  const [earKind, setEarKind] = useState<'interval' | 'chord'>('interval')
  const [earQ, setEarQ] = useState<{ notes: number[]; options: string[]; correct: number }>({
    notes: [60, 64],
    options: ['טרצה קטנה', 'טרצה גדולה', 'קוורטה', 'קווינטה', 'אוקטבה'],
    correct: 1
  })
  const [earScore, setEarScore] = useState({ ok: 0, total: 0, msg: 'לחצו השמע ובחרו תשובה' })
  const [activeNotes, setActiveNotes] = useState<number[]>([])
  const [metroOn, setMetroOn] = useState(false)
  const [beat, setBeat] = useState<number | null>(null)
  const [arpOn, setArpOn] = useState(false)
  const [liveLoop, setLiveLoop] = useState<'idle' | 'rec' | 'play'>('idle')
  const [customSample, setCustomSample] = useState<string | null>(null)
  const [micRec, setMicRec] = useState(false)
  const micRecorder = useRef<MediaRecorder | null>(null)
const EMPTY_ARCADE: ArcadeStats = {
  score: 0,
  combo: 0,
  bestCombo: 0,
  multiplier: 1,
  perfect: 0,
  good: 0,
  ok: 0,
  miss: 0,
  accuracy: 100
}
const ARCADE_KEY = 'klidim-arcade-best'
function loadArcadeBest(): Record<string, number> {
  try {
    return JSON.parse(localStorage.getItem(ARCADE_KEY) || '{}')
  } catch {
    return {}
  }
}
function saveArcadeBest(songName: string, score: number): { map: Record<string, number>; isNewBest: boolean; best: number } {
  const map = loadArcadeBest()
  const prev = map[songName] ?? 0
  const isNewBest = score > prev && score > 0
  const best = Math.max(prev, score)
  if (isNewBest) {
    map[songName] = score
    try {
      localStorage.setItem(ARCADE_KEY, JSON.stringify(map))
    } catch {
      /* ignore */
    }
  }
  return { map, isNewBest, best }
}

  // teacher & arcade
  const [learn, setLearn] = useState(false)
  const [arcade, setArcade] = useState(false)
  const [arcadeStats, setArcadeStats] = useState<ArcadeStats>(EMPTY_ARCADE)
  const [arcadeJudge, setArcadeJudge] = useState<JudgePopup | null>(null)
  const [arcadeResult, setArcadeResult] = useState<(ArcadeStats & { isNewBest: boolean; best: number }) | null>(null)
  const [arcadeBest, setArcadeBest] = useState<Record<string, number>>(loadArcadeBest)
  const judgeSeq = useRef(0)
  const [mine, setMine] = useState<number[]>([0])
  const [lesson, setLesson] = useState<Lesson | null>(null)
  const [teacher, setTeacher] = useState<Teacher | null>(null)
  const [progress, setProgress] = useState({ index: 0, total: 0 })
  const [result, setResult] = useState<(LessonStats & { stars: number }) | null>(null)
  const [stars, setStars] = useState<Record<string, number>>(loadProgress)

  useEffect(() => {
    return onRustEvent((ev) => {
      if (ev.type === 'screen_rec') setScreenRec(Boolean(ev.active))
      if (ev.type === 'wav_rec') setWavRec(Boolean(ev.active))
      if (ev.type === 'sf2_loaded') setSf2Name((ev.name as string) || 'SoundFont.sf2')
      if (ev.type === 'toast' && typeof ev.msg === 'string') setToast(ev.msg)
    })
  }, [])
  const seeking = useRef(false)

  const say = useCallback((msg: string) => {
    setToast(msg)
    window.setTimeout(() => setToast((t) => (t === msg ? null : t)), 3200)
  }, [])

  const checkUpdates = useCallback(async (silent = false): Promise<void> => {
    setUpdateState((u) => ({ ...u, checking: true, error: null }))
    try {
      const res = await fetch('https://api.github.com/repos/dor2500/klidim/releases/latest', {
        headers: { Accept: 'application/vnd.github+json' }
      })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const data = (await res.json()) as {
        tag_name?: string
        html_url?: string
        body?: string
        assets?: { name: string; browser_download_url: string; size: number }[]
      }
      const latest = (data.tag_name || '').replace(/^v/i, '')
      const hasUpdate = Boolean(latest && isNewerVersion(latest, APP_VERSION))
      const assets: ReleaseAsset[] = (data.assets || []).map((a) => ({
        name: a.name,
        url: a.browser_download_url,
        size: a.size
      }))
      const nowStr = new Date().toLocaleTimeString('he-IL', { hour: '2-digit', minute: '2-digit' })
      setUpdateState({
        checking: false,
        latest: latest || APP_VERSION,
        hasUpdate,
        url: data.html_url || 'https://github.com/dor2500/klidim/releases/latest',
        notes: data.body || '',
        assets,
        checkedAt: nowStr,
        error: null
      })
      if (!silent) {
        say(hasUpdate ? `נמצאה גרסה חדשה: ${latest}!` : `התוכנה מעודכנת (v${APP_VERSION})`)
      } else if (hasUpdate && (desktopApi()?.installUpdate || /Windows/i.test(navigator.userAgent))) {
        setUpdatesOpen(true)
      }
    } catch {
      setUpdateState((u) => ({
        ...u,
        checking: false,
        error: silent ? null : 'לא ניתן לבדוק עדכונים כרגע (בדקו חיבור לאינטרנט)'
      }))
    }
  }, [say])

  useEffect(() => {
    if (loadPrefs().autoCheckUpdates) void checkUpdates(true)
  }, [checkUpdates])

  const platformAsset = useMemo(() => pickPlatformAsset(updateState.assets), [updateState.assets])

  const runSilentUpdate = async (): Promise<void> => {
    const api = desktopApi()
    if (!api?.installUpdate || !platformAsset) return
    setUpdatePct(1)
    const unsub = api.onUpdateProgress?.((pct) => setUpdatePct(pct))
    const res = await api.installUpdate(platformAsset.url, platformAsset.name)
    unsub?.()
    if (!res.ok) {
      setUpdatePct(null)
      say(res.error || 'שגיאה בהתקנת העדכון')
    }
  }

  useEffect(() => {
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify(prefs))
    } catch {
      /* ignore */
    }
    engine.setVolume(prefs.volume)
    engine.setEffects(fxOf(prefs))
    engine.setBpm(prefs.bpm)
    engine.setGroove(prefs.groove)
    engine.setArp(arpOn, prefs.arpMode)
    engine.harmonize = prefs.harmonize
    engine.tuningHz = prefs.tuningHz
  }, [prefs, arpOn])

  useEffect(() => {
    if (status === 'ready') {
      engine.setInstrument(prefs.instrument)
      engine.setLayer(prefs.layerInstrument, prefs.layerMix)
    }
  }, [prefs.instrument, prefs.layerInstrument, prefs.layerMix, status])

  // boot: samples + MIDI keyboards + live note listener for chord HUD
  useEffect(() => {
    const p = loadPrefs()
    engine
      .init(fxOf(p))
      .then(() => {
        engine.setVolume(p.volume)
        setStatus('ready')
      })
      .catch(() => setStatus('error'))
    engine.onSongEnd = () => setPlaying(false)
    engine.onLoopState = () => setLiveLoop(engine.loopRec ? 'rec' : engine.loopPlaying ? 'play' : 'idle')
    engine.onBeat = (b) => {
      setBeat(b)
      window.setTimeout(() => setBeat((cur) => (cur === b ? null : cur)), 140)
    }
    const unsubLive = engine.onLive(() => {
      setActiveNotes(engine.activeNotes.sort((a, b) => a - b))
    })
    void connectMidiInputs({
      noteOn: (m, v) => {
        engine.noteOn(m, v)
        setPlayed(true)
      },
      noteOff: (m) => engine.noteOff(m),
      sustain: (on) => {
        engine.setSustain(on)
        setSustain(on)
      },
      devices: setDevices
    }).then((ok) => {
      if (!ok) setDevices([])
    })
    return () => {
      unsubLive()
    }
  }, [])

  // AI Call & Response (תור ה-AI)
  const aiPhrase = useRef<number[]>([])
  const aiReplyLock = useRef(false)
  const aiTimer = useRef<number | null>(null)
  useEffect(() => {
    if (!aiJam) {
      aiPhrase.current = []
      return
    }
    return engine.onLive((m, on) => {
      if (!on || aiReplyLock.current || engine.playing) return
      aiPhrase.current.push(m)
      if (aiTimer.current !== null) clearTimeout(aiTimer.current)
      aiTimer.current = window.setTimeout(() => {
        const phrase = aiPhrase.current.slice(-8)
        aiPhrase.current = []
        if (phrase.length < 3) return
        const reply = generateAiReply(phrase)
        if (!reply.length) return
        aiReplyLock.current = true
        for (const step of reply) {
          window.setTimeout(() => engine.noteOn(step.midi, 0.72), step.delayMs)
          window.setTimeout(() => engine.noteOff(step.midi), step.delayMs + step.durMs)
        }
        const totalMs = reply[reply.length - 1].delayMs + reply[reply.length - 1].durMs + 160
        window.setTimeout(() => {
          aiReplyLock.current = false
        }, totalMs)
      }, 850)
    })
  }, [aiJam])

  // UI clock
  useEffect(() => {
    const id = window.setInterval(() => {
      if (!seeking.current) setTime(engine.time)
      if (engine.recording) setRecTime(engine.recordingTime)
    }, 100)
    return () => clearInterval(id)
  }, [])

  const keymap = useMemo(() => buildKeymap(prefs.octave, transpose), [prefs.octave, transpose])
  const [lo, hi] = useMemo(() => {
    const extra = [...keymap.values()]
    if (song) for (const n of song.notes) extra.push(n.midi)
    return pianoRange(extra)
  }, [keymap, song])

  const chord = useMemo(() => detectChord(activeNotes), [activeNotes])
  const scaleNotes = useMemo(() => scalePitchClasses(prefs.scaleRoot, prefs.scaleId), [prefs.scaleRoot, prefs.scaleId])
  const chordPads = useMemo(
    () => buildChordPads(prefs.scaleRoot, prefs.scaleId === 'minor' || prefs.scaleId === 'minorPent'),
    [prefs.scaleRoot, prefs.scaleId]
  )

  /** "רה4 · מקש W" – the note and the computer key that plays it. */
  const keyFor = useCallback(
    (m: number): string => {
      for (const [code, n] of keymap) if (n === m) return codeLabel(code)
      if (isBlack(m)) for (const [code, n] of keymap) if (n === m - 1) return `Shift+${codeLabel(code)}`
      return ''
    },
    [keymap]
  )
  const describe = useCallback(
    (notes: number[]): string =>
      notes
        .map((m) => {
          const k = keyFor(m)
          return k ? `${noteName(m)} · מקש ${k}` : `${noteName(m)} (הקליד המסומן)`
        })
        .join('  +  '),
    [keyFor]
  )

  // teacher events
  const lessonRef = useRef<Lesson | null>(null)
  lessonRef.current = lesson
  useEffect(() => {
    engine.onTeach = (e: TeachEvent) => {
      if (e.type === 'wait') {
        setProgress({ index: e.index, total: e.total })
        setTeacher((t) => ({
          text: `${t?.tone === 'good' ? t.text + '  ' : ''}נגנו: ${describe(e.notes)}`,
          tone: 'info'
        }))
      } else if (e.type === 'hit') {
        setProgress({ index: e.index, total: e.total })
        if (e.streak > 0 && e.streak % 8 === 0) {
          setTeacher({ text: `${PRAISE[(e.streak / 8) % PRAISE.length]} ${e.streak} ברצף 🔥`, tone: 'good' })
        } else setTeacher((t) => (t?.tone === 'bad' ? { text: PRAISE[e.index % PRAISE.length], tone: 'good' } : t))
      } else if (e.type === 'wrong') {
        setTeacher({ text: `זה ${noteName(e.midi)}. צריך: ${describe(e.expected)}`, tone: 'bad' })
      } else if (e.type === 'done') {
        const s = starsFor(e.stats.accuracy)
        const l = lessonRef.current
        if (l) setStars(saveStars(l.id, s))
        setResult({ ...e.stats, stars: s })
        setTeacher({ text: 'סיימתם! 🎉', tone: 'good' })
        setPlaying(false)
      }
    }
  }, [describe])

  // arcade events
  const songRef = useRef<Song | null>(null)
  songRef.current = song
  useEffect(() => {
    engine.onArcade = (e: ArcadeEvent) => {
      if (e.type === 'judge') {
        setArcadeStats(e.stats)
        setArcadeJudge({ midi: e.midi, rating: e.rating, points: e.points, seq: ++judgeSeq.current })
      } else if (e.type === 'done') {
        setArcadeStats(e.stats)
        const name = songRef.current?.name ?? ''
        const { map, isNewBest, best } = name ? saveArcadeBest(name, e.stats.score) : { map: arcadeBest, isNewBest: false, best: e.stats.score }
        setArcadeBest(map)
        setArcadeResult({ ...e.stats, isNewBest, best })
        setPlaying(false)
      }
    }
    return () => {
      engine.onArcade = null
    }
  }, [arcadeBest])

  // computer keyboard
  const pressed = useRef(new Map<string, number>())
  useEffect(() => {
    const isField = (e: KeyboardEvent): boolean =>
      e.target instanceof HTMLInputElement && e.target.type !== 'range' && e.target.type !== 'button'
    const down = (e: KeyboardEvent): void => {
      if (isField(e) || e.ctrlKey || e.altKey || e.metaKey) return
      if (e.code === 'Space') {
        e.preventDefault()
        if (!e.repeat) {
          engine.setSustain(true)
          setSustain(true)
        }
        return
      }
      if (e.code === 'ArrowLeft' || e.code === 'ArrowRight') {
        e.preventDefault()
        const d = e.code === 'ArrowRight' ? 1 : -1
        setPrefs((p) => ({ ...p, octave: Math.max(-2, Math.min(2, p.octave + d)) }))
        return
      }
      if (e.code === 'ArrowUp' || e.code === 'ArrowDown') {
        e.preventDefault()
        setTranspose((t) => Math.max(-11, Math.min(11, t + (e.code === 'ArrowUp' ? 1 : -1))))
        return
      }
      if (e.code === 'Escape') {
        engine.allLiveOff()
        setSustain(false)
        setMenu(false)
        setThemeMenu(false)
        setHelp(false)
        setSettings(false)
        setAiOpen(false)
        setUpdatesOpen(false)
        return
      }
      const base = keymap.get(e.code)
      if (base === undefined || e.repeat || pressed.current.has(e.code)) return
      const m = keyNote(base, e.shiftKey)
      e.preventDefault()
      pressed.current.set(e.code, m)
      engine.noteOn(m, prefs.touch)
      setPlayed(true)
    }
    const up = (e: KeyboardEvent): void => {
      if (e.code === 'Space') {
        engine.setSustain(false)
        setSustain(false)
        return
      }
      const m = pressed.current.get(e.code)
      if (m === undefined) return
      pressed.current.delete(e.code)
      engine.noteOff(m)
    }
    const blur = (): void => {
      for (const m of pressed.current.values()) engine.noteOff(m)
      pressed.current.clear()
    }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', up)
    window.addEventListener('blur', blur)
    return () => {
      window.removeEventListener('keydown', down)
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', blur)
    }
  }, [keymap, prefs.touch])

  // ---------- song actions ----------
  const loadSong = (s: Song | null): void => {
    engine.load(s)
    engine.loopA = null
    engine.loopB = null
    setLoopAB({ a: null, b: null })
    setSong(s)
    setPlaying(false)
    setTime(0)
    setMuted([])
    setSpeed(1)
    engine.setSpeed(1)
    setMenu(false)
    setLearn(false)
    setArcade(false)
    setArcadeStats(EMPTY_ARCADE)
    setArcadeJudge(null)
    setArcadeResult(null)
    setLesson(null)
    setTeacher(null)
    setResult(null)
  }
  const togglePlay = (): void => {
    if (!song) return
    if (engine.playing) engine.pause()
    else {
      setResult(null)
      setArcadeResult(null)
      if (arcade && engine.time === 0) setArcadeStats(EMPTY_ARCADE)
      engine.play()
    }
    setPlaying(engine.playing)
  }
  const stopSong = (): void => {
    engine.stop()
    setPlaying(false)
    setTime(0)
    if (engine.learn) setProgress(engine.lessonProgress)
    if (engine.arcade) setArcadeStats(engine.arcadeStats())
  }
  const toggleLoop = (): void => {
    const next = !loop
    engine.loop = next
    setLoop(next)
  }
  const cycleAB = (): void => {
    if (learn) return
    if (loopAB.a === null) {
      const a = engine.time
      engine.loopA = a
      setLoopAB({ a, b: null })
      say(`נקודה A נקבעה (${fmtTime(a)})`)
    } else if (loopAB.b === null) {
      const b = Math.max(loopAB.a + 0.5, engine.time)
      engine.loopB = b
      engine.loop = true
      setLoop(true)
      setLoopAB({ a: loopAB.a, b })
      say(`חזרה בין ${fmtTime(loopAB.a)} ל-${fmtTime(b)}`)
    } else {
      engine.loopA = null
      engine.loopB = null
      setLoopAB({ a: null, b: null })
      say('סימון A–B בוטל')
    }
  }
  const openFile = async (): Promise<void> => {
    setMenu(false)
    try {
      const s = await pickMidi()
      if (s) loadSong(s)
    } catch (e) {
      say(e instanceof Error && e.message.startsWith('אין') ? e.message : 'לא הצלחתי לקרוא את הקובץ')
    }
  }
  const openAudioAsMidi = async (): Promise<void> => {
    setMenu(false)
    const f = await pickAudioFile()
    if (!f) return
    say('ממיר MP3 ל-MIDI…')
    try {
      const s = await songFromAudio(f.name, f.data)
      loadSong(s)
      say(`ההמרה הושלמה (${s.notes.length} תווים)! אפשר לנגן או לשמור כ-MIDI`)
    } catch (e) {
      say(e instanceof Error ? e.message : 'לא הצלחתי להמיר את קובץ האודיו')
    }
  }
  const toggleTrack = (i: number): void => {
    if (engine.muted.has(i)) engine.muted.delete(i)
    else engine.muted.add(i)
    setMuted([...engine.muted])
  }

  // ---------- teacher & arcade ----------
  const setSongMode = (mode: 'listen' | 'arcade' | 'teach', tracks = mine): void => {
    if (!song) return
    const valid = tracks.filter((t) => t < song.tracks.length)
    const use = valid.length ? valid : [0]
    engine.stop()
    engine.setLearn(mode === 'teach', use)
    engine.setArcade(mode === 'arcade', use)
    if (mode !== 'listen') {
      engine.loop = false
      engine.loopA = null
      engine.loopB = null
      setLoop(false)
      setLoopAB({ a: null, b: null })
    }
    setPlaying(false)
    setTime(0)
    setLearn(mode === 'teach')
    setArcade(mode === 'arcade')
    setArcadeStats(EMPTY_ARCADE)
    setArcadeJudge(null)
    setArcadeResult(null)
    setMine(use)
    setResult(null)
    setProgress(engine.lessonProgress)
    setTeacher(
      mode === 'teach'
        ? { text: lesson?.intro ?? 'אני אחכה לכם בכל צליל. הקלידים שצריך לנגן יהבהבו בצהוב. לחצו ▶ כשאתם מוכנים.', tone: 'info' }
        : null
    )
  }
  const toggleMine = (i: number): void => {
    const next = mine.includes(i) ? mine.filter((t) => t !== i) : [...mine, i].sort()
    if (!next.length) return
    setSongMode(arcade ? 'arcade' : 'teach', next)
  }
  const startLesson = (l: Lesson): void => {
    const s = l.make()
    loadSong(s)
    engine.setLearn(true, l.play)
    engine.loop = false
    setLoop(false)
    setLesson(l)
    setLearn(true)
    setMine(l.play)
    setProgress(engine.lessonProgress)
    setTeacher({ text: l.intro, tone: 'info' })
  }
  const nextLesson = lesson ? LESSONS[LESSONS.findIndex((l) => l.id === lesson.id) + 1] : undefined
  const completedCount = LESSONS.filter((l) => (stars[l.id] ?? 0) > 0).length

  // drag & drop a .mid or audio (.mp3/.wav/.ogg/.m4a) file anywhere
  useEffect(() => {
    const over = (e: DragEvent): void => e.preventDefault()
    const drop = async (e: DragEvent): Promise<void> => {
      e.preventDefault()
      const f = e.dataTransfer?.files[0]
      if (!f) return
      try {
        if (/\.(mp3|wav|ogg|m4a|flac|aac)$/i.test(f.name) || f.type.startsWith('audio/')) {
          say('ממיר קובץ אודיו ל-MIDI…')
          const s = await songFromAudio(f.name, await f.arrayBuffer())
          loadSong(s)
          say(`ההמרה הושלמה (${s.notes.length} תווים)!`)
        } else {
          loadSong(songFromMidi(f.name, await f.arrayBuffer()))
        }
      } catch {
        say('אפשר לגרור לכאן קובצי MIDI או MP3/אודיו')
      }
    }
    window.addEventListener('dragover', over)
    window.addEventListener('drop', drop)
    return () => {
      window.removeEventListener('dragover', over)
      window.removeEventListener('drop', drop)
    }
  })

  // ---------- recording ----------
  const toggleRec = (): void => {
    if (!engine.recording) {
      engine.startRecording()
      setRecording(true)
      setRecTime(0)
      return
    }
    const s = engine.stopRecording()
    setRecording(false)
    if (!s) return say('לא נוגנו תווים, אין מה לשמור')
    setRecordings((prev) => {
      const next = [s, ...prev].slice(0, 10)
      saveRecordings(next)
      return next
    })
    loadSong(s)
    say('ההקלטה מוכנה ונשמרה ברשימה')
  }
  const deleteRecording = (idx: number, e: React.MouseEvent): void => {
    e.stopPropagation()
    setRecordings((prev) => {
      const next = prev.filter((_, i) => i !== idx)
      saveRecordings(next)
      return next
    })
  }
  const save = async (): Promise<void> => {
    if (!song) return
    const p = await saveSong(song)
    if (p) say('נשמר בהצלחה')
  }

  // ---------- metronome & arp ----------
  const toggleMetro = (): void => {
    const next = !metroOn
    engine.setMetronome(next, prefs.bpm, prefs.groove)
    setMetroOn(next)
    if (!next) setBeat(null)
  }
  const toggleArp = (): void => {
    const next = !arpOn
    setArpOn(next)
    engine.setArp(next, prefs.arpMode)
    say(next ? 'ארפג׳יאטור פעיל – החזיקו אקורד!' : 'ארפג׳יאטור כבוי')
  }

  const runAiCompose = (autoPlay = true): void => {
    const s = composeAiSong(aiStyle, aiBars, aiLevel)
    loadSong(s)
    setAiOpen(false)
    if (autoPlay) {
      engine.play()
      setPlaying(true)
    }
    say(`נוצרה יצירה חדשה: ${s.name}`)
  }

  // ---------- tap tempo ----------
  const tapTimes = useRef<number[]>([])
  const tapTempo = (): void => {
    const now = performance.now()
    const recent = tapTimes.current.filter((t) => now - t < 2000)
    recent.push(now)
    tapTimes.current = recent
    if (recent.length >= 2) {
      const intervals: number[] = []
      for (let i = 1; i < recent.length; i++) intervals.push(recent[i] - recent[i - 1])
      const avgMs = intervals.reduce((a, b) => a + b, 0) / intervals.length
      const nextBpm = Math.max(40, Math.min(220, Math.round(60000 / avgMs)))
      set('bpm', nextBpm)
    }
  }

  const toggleMicSample = async (): Promise<void> => {
    if (micRec && micRecorder.current) {
      micRecorder.current.stop()
      setMicRec(false)
      return
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
      const chunks: BlobPart[] = []
      const rec = new MediaRecorder(stream)
      rec.ondataavailable = (ev) => {
        if (ev.data.size > 0) chunks.push(ev.data)
      }
      rec.onstop = async () => {
        stream.getTracks().forEach((t) => t.stop())
        const blob = new Blob(chunks, { type: rec.mimeType || 'audio/webm' })
        try {
          const buf = await blob.arrayBuffer()
          await engine.setCustomSample('הקלטה מהמיקרופון', buf)
          setCustomSample('הקלטה מהמיקרופון')
          set('instrument', 'custom')
          say('ההקלטה נטענה! נגנו אותה עכשיו על כל הקלידים')
        } catch {
          say('לא הצלחתי לעבד את ההקלטה')
        }
      }
      micRecorder.current = rec
      rec.start()
      setMicRec(true)
      say('מקליט מהמיקרופון… שירו או השמיעו צליל ולחצו שוב לעצירה')
    } catch {
      say('אין גישה למיקרופון במכשיר')
    }
  }

  const uploadCustomSample = async (): Promise<void> => {
    const f = await pickAudioFile()
    if (!f) return
    try {
      const clean = f.name.replace(/\.(mp3|wav|ogg|m4a|flac|aac)$/i, '')
      await engine.setCustomSample(clean, f.data)
      setCustomSample(clean)
      set('instrument', 'custom')
      say(`נטען סמפלר אישי: ${clean}`)
    } catch {
      say('לא הצלחתי לטעון את קובץ ההקלטה')
    }
  }

  const setOct = (d: number): void => setPrefs((p) => ({ ...p, octave: Math.max(-2, Math.min(2, p.octave + d)) }))
  const set = <K extends keyof Prefs>(k: K, v: Prefs[K]): void => setPrefs((p) => ({ ...p, [k]: v }))
  const blurAfter = (e: React.MouseEvent): void => (e.currentTarget as HTMLElement).blur()
  const inst = INSTRUMENTS.find((i) => i.id === prefs.instrument) ?? INSTRUMENTS[0]
  const layerInst = prefs.layerInstrument !== 'none' ? INSTRUMENTS.find((i) => i.id === prefs.layerInstrument) : null

  return (
    <div className="app" data-theme={prefs.theme} data-keys={prefs.keyStyle} onMouseUp={blurAfter}>
      <header className="titlebar">
        <div className="brand">
          <span className="logo" aria-hidden>
            <Icon name="logo" />
          </span>
          <span className="brand-name">קלידים</span>
          <span className="brand-sub">STUDIO</span>
        </div>

        <div className="song-picker">
          <button className={`picker ${menu ? 'open' : ''}`} onClick={() => setMenu((v) => !v)}>
            <Icon name={lesson ? 'teacher' : 'music'} />
            <span className="picker-name">{lesson ? lesson.title : song ? song.name : 'בחירת שיר או שיעור'}</span>
            <Icon name="chevron" />
          </button>
          {menu && (
            <>
              <div className="scrim" onClick={() => setMenu(false)} />
              <div className="menu" role="menu">
                <div className="menu-head">
                  <span className="menu-label">שיעורים עם המורה</span>
                  <span className="menu-badge">{completedCount}/{LESSONS.length}</span>
                </div>
                <div className="lesson-list">
                  {LESSONS.map((l, i) => (
                    <button key={l.id} className={`menu-item lesson ${lesson?.id === l.id ? 'active' : ''}`} onClick={() => startLesson(l)}>
                      <span className="step">{i + 1}</span>
                      <span className="lesson-title">{l.title}</span>
                      <span className="stars" aria-label={`${stars[l.id] ?? 0} כוכבים`}>
                        {[1, 2, 3].map((n) => (
                          <span key={n} className={n <= (stars[l.id] ?? 0) ? 'on' : ''}>★</span>
                        ))}
                      </span>
                    </button>
                  ))}
                </div>

                <div className="menu-head">
                  <span className="menu-label">ספריית שירים</span>
                </div>
                <div className="song-grid">
                  {BUILTIN.map((b) => {
                    const s = b.make()
                    return (
                      <button key={b.id} className={`menu-item ${song?.name === s.name && !lesson ? 'active' : ''}`} onClick={() => loadSong(s)}>
                        <Icon name="note" />
                        <span className="lesson-title">{s.name}</span>
                        <span className="menu-meta">{fmtTime(s.duration)}</span>
                      </button>
                    )
                  })}
                </div>
                <button className="menu-item accent" onClick={openFile}>
                  <Icon name="folder" /> פתיחת קובץ MIDI מהמחשב…
                </button>
                <button className="menu-item accent" onClick={openAudioAsMidi}>
                  <Icon name="wave" /> המרת MP3 / אודיו ל-MIDI…
                </button>

                {recordings.length > 0 && (
                  <>
                    <div className="menu-head">
                      <span className="menu-label">ההקלטות שלי</span>
                    </div>
                    {recordings.map((r, i) => (
                      <div key={i} className="menu-row">
                        <button className="menu-item" onClick={() => loadSong(r)}>
                          <Icon name="mic" />
                          <span className="lesson-title">{r.name}</span>
                          <span className="menu-meta">{fmtTime(r.duration)}</span>
                        </button>
                        <button className="icon-del" onClick={(e) => deleteRecording(i, e)} title="מחיקת הקלטה" aria-label="מחיקת הקלטה">
                          <Icon name="trash" />
                        </button>
                      </div>
                    ))}
                  </>
                )}

                {song && (
                  <button className="menu-item muted" onClick={() => loadSong(null)}>
                    <Icon name="close" /> חזרה לנגינה חופשית
                  </button>
                )}
              </div>
            </>
          )}
        </div>

        <div className="title-actions">
          <div className="theme-pop-wrap">
            <button className={`title-btn ${themeMenu ? 'lit' : ''}`} onClick={() => setThemeMenu((v) => !v)} title="ערכות נושא וסגנון קלידים">
              <Icon name="palette" />
              <span>עיצוב</span>
            </button>
            {themeMenu && (
              <>
                <div className="scrim" onClick={() => setThemeMenu(false)} />
                <div className="theme-popover" role="menu">
                  <div className="menu-label" style={{ padding: '4px 6px 8px' }}>ערכות נושא</div>
                  <div className="theme-grid">
                    {THEMES.map((t) => (
                      <button
                        key={t.id}
                        className={`theme-card ${prefs.theme === t.id ? 'on' : ''}`}
                        onClick={() => set('theme', t.id)}
                      >
                        <span className="theme-swatch" style={{ background: t.bg, borderColor: t.accent }}>
                          <span style={{ background: t.accent }} />
                        </span>
                        <span>{t.name}</span>
                      </button>
                    ))}
                  </div>
                  <div className="menu-label" style={{ padding: '12px 6px 6px' }}>סגנון קלידים</div>
                  <div className="seg" style={{ width: '100%' }}>
                    {(
                      [
                        ['classic', 'שנהב'],
                        ['neon', 'ניאון'],
                        ['wood', 'עץ']
                      ] as const
                    ).map(([v, l]) => (
                      <button key={v} style={{ flex: 1 }} className={prefs.keyStyle === v ? 'on' : ''} onClick={() => set('keyStyle', v)}>
                        {l}
                      </button>
                    ))}
                  </div>
                </div>
              </>
            )}
          </div>
          <button className={`title-btn ${aiJam ? 'lit' : ''}`} onClick={() => setAiOpen(true)} title="מלחין AI ואלתור משותף">
            <Icon name="ai" />
            <span>סטודיו AI</span>
          </button>
          <button
            className={`title-btn ${screenRec ? 'has-update' : ''}`}
            style={screenRec ? { borderColor: '#ef4444', color: '#ef4444' } : undefined}
            onClick={() => {
              if (!isRustDesktop()) {
                say('הקלטת מסך זמינה באפליקציית הדסקטופ')
                return
              }
              rustSend({ type: 'toggle_screen_record' })
            }}
            title="הקלטת מסך + אודיו של התוכנה לקובץ MP4"
          >
            <span>{screenRec ? '⏹ עצור וידאו' : '🎬 הקלט מסך'}</span>
          </button>
          <button
            className="title-btn"
            onClick={() => setRustStudioOpen(true)}
            title="מכונת תופים, אימון שמיעה וייצוא WAV"
          >
            <span>🥁 תופים ואימון</span>
          </button>
          <button
            className={`title-btn ${updateState.hasUpdate ? 'has-update' : ''}`}
            onClick={() => {
              setUpdatesOpen(true)
              void checkUpdates(false)
            }}
            title="בדיקת עדכונים"
          >
            <Icon name="update" />
            <span>עדכונים</span>
            {updateState.hasUpdate && <span className="update-dot" aria-label="עדכון זמין" />}
          </button>
          <div className={`chip ${devices && devices.length ? 'on' : ''}`} title={devices?.join(', ') || ''}>
            <span className="chip-dot" aria-hidden />
            <Icon name="midi" />
            {devices === null ? 'מחפש MIDI…' : devices.length ? devices[0] : 'ללא מקלדת MIDI'}
          </div>
        </div>
      </header>

      <main className="main">
        {/* Live Chord & Note Detector HUD */}
        {activeNotes.length > 0 && (
          <div className="chord-hud" aria-live="off">
            {chord ? (
              <>
                <span className="chord-sym" dir="ltr">{chord.symbol}</span>
                <span className="chord-name">{chord.label}</span>
              </>
            ) : (
              <span className="chord-notes">{activeNotes.slice(0, 5).map(noteName).join(' · ')}</span>
            )}
          </div>
        )}

        {/* Live Circle of Fifths Harmonic Wheel */}
        {prefs.showWheel && !song && <HarmonicWheel activeNotes={activeNotes} />}

        {/* Smart Chord Pads */}
        {prefs.showPads && !song && (
          <div className="chord-pads">
            {chordPads.map((cp) => (
              <button
                key={cp.symbol}
                className="chord-pad"
                onPointerDown={() => {
                  setPlayed(true)
                  for (const m of cp.notes) engine.noteOn(m, 0.72)
                }}
                onPointerUp={() => {
                  for (const m of cp.notes) engine.noteOff(m)
                }}
                onPointerLeave={() => {
                  for (const m of cp.notes) engine.noteOff(m)
                }}
                title={cp.label}
              >
                <b dir="ltr">{cp.symbol}</b>
                <span>{cp.label}</span>
              </button>
            ))}
          </div>
        )}

        {/* Active Scale Pill when scale highlight is enabled */}
        {prefs.scaleId !== 'none' && (
          <button className="scale-hud" onClick={() => setSettings(true)} title="הדגשת סולם פעילה – לחצו לשינוי">
            סולם: {SCALE_ROOTS[prefs.scaleRoot]?.name} {SCALES.find((s) => s.id === prefs.scaleId)?.name}
          </button>
        )}

        {song && (
          <div className="top-stack">
            <div className="transport">
              <button className="round primary" onClick={togglePlay} title={playing ? 'השהיה' : 'ניגון'}>
                <Icon name={playing ? 'pause' : 'play'} />
              </button>
              <button className="round" onClick={stopSong} title="עצירה">
                <Icon name="stop" />
              </button>
              <button
                className={`round ${loop ? 'lit' : ''}`}
                onClick={toggleLoop}
                disabled={learn}
                title={learn ? 'חזרה אוטומטית זמינה במצב האזנה' : 'חזרה על השיר (Loop)'}
              >
                <Icon name="loop" />
              </button>
              <button
                className={`ab-btn ${loopAB.a !== null ? 'lit' : ''}`}
                onClick={cycleAB}
                disabled={learn}
                title="סימון קטע A–B לחזרה"
              >
                {loopAB.a === null ? 'A–B' : loopAB.b === null ? 'A…' : 'A⇄B'}
              </button>
              <span className="clock">{fmtTime(time)}</span>
              <input
                className="seek"
                type="range"
                dir="ltr"
                min={0}
                max={song.duration || 1}
                step={0.01}
                value={Math.min(time, song.duration)}
                onPointerDown={() => (seeking.current = true)}
                onPointerUp={() => (seeking.current = false)}
                onChange={(e) => {
                  const t = Number(e.target.value)
                  setTime(t)
                  engine.seek(t)
                }}
                style={{ ['--p' as string]: `${(Math.min(time, song.duration) / (song.duration || 1)) * 100}%` }}
              />
              <span className="clock dim">{fmtTime(song.duration)}</span>
              <div className="seg" title="מהירות">
                {[0.5, 0.75, 1, 1.25].map((s) => (
                  <button
                    key={s}
                    className={speed === s ? 'on' : ''}
                    onClick={() => {
                      setSpeed(s)
                      engine.setSpeed(s)
                    }}
                  >
                    {Math.round(s * 100)}%
                  </button>
                ))}
              </div>
              <div className="seg mode" title="איך לנגן את השיר">
                <button className={!learn && !arcade ? 'on' : ''} onClick={() => setSongMode('listen')}>האזנה</button>
                <button className={arcade ? 'on arcade' : ''} onClick={() => setSongMode('arcade')}>
                  <Icon name="sparkles" /> ארקייד
                </button>
                <button className={learn ? 'on teach' : ''} onClick={() => setSongMode('teach')}>
                  <Icon name="teacher" /> עם מורה
                </button>
              </div>
              <div className="tracks">
                {(learn || arcade) && <span className="tracks-label">אני מנגן:</span>}
                {song.tracks.map((t, i) =>
                  learn || arcade ? (
                    <button key={i} className={`track ${mine.includes(i) ? 'mine' : 'off'}`} onClick={() => toggleMine(i)}>
                      <span className="dot" style={{ background: TRACK_COLORS[i % TRACK_COLORS.length] }} />
                      {t.name}
                    </button>
                  ) : (
                    <button
                      key={i}
                      className={`track ${muted.includes(i) ? 'off' : ''}`}
                      onClick={() => toggleTrack(i)}
                      title={muted.includes(i) ? 'הפעלת הערוץ' : 'השתקת הערוץ'}
                    >
                      <span className="dot" style={{ background: TRACK_COLORS[i % TRACK_COLORS.length] }} />
                      {t.name}
                    </button>
                  )
                )}
              </div>
            </div>

            {arcade && (
              <div className="arcade-hud" role="status" aria-live="polite">
                <div className="arcade-stat">
                  <span>ניקוד</span>
                  <b dir="ltr">{arcadeStats.score.toLocaleString()}</b>
                </div>
                <div className={`arcade-stat combo ${arcadeStats.combo >= 8 ? 'hot' : ''}`}>
                  <span>רצף</span>
                  <b dir="ltr">
                    {arcadeStats.combo}
                    {arcadeStats.multiplier > 1 && <em> ×{arcadeStats.multiplier}</em>}
                  </b>
                </div>
                <div className="arcade-stat">
                  <span>דיוק</span>
                  <b dir="ltr">{arcadeStats.accuracy}%</b>
                </div>
                {(arcadeBest[song.name] ?? 0) > 0 && (
                  <div className="arcade-stat best">
                    <span>שיא</span>
                    <b dir="ltr">{arcadeBest[song.name].toLocaleString()}</b>
                  </div>
                )}
                {!playing && (
                  <button className="btn primary" onClick={togglePlay}>
                    <Icon name="play" /> התחל אתגר
                  </button>
                )}
              </div>
            )}

            {learn && teacher && (
              <div className={`teacher ${teacher.tone}`} role="status" aria-live="polite">
                <span className="teacher-avatar" aria-hidden>
                  <Icon name="teacher" />
                </span>
                <div className="teacher-body">
                  <div className="teacher-top">
                    <span className="teacher-name">המורה האישי</span>
                    {progress.total > 0 && (
                      <span className="teacher-count" dir="ltr">
                        {progress.index} / {progress.total}
                      </span>
                    )}
                  </div>
                  <div className="teacher-text">{teacher.text}</div>
                  {progress.total > 0 && (
                    <div className="teacher-progress">
                      <div style={{ width: `${(progress.index / progress.total) * 100}%` }} />
                    </div>
                  )}
                </div>
                {!playing && (
                  <button className="btn primary" onClick={togglePlay}>
                    <Icon name="play" />{' '}
                    {progress.index === 0 ? 'התחלה' : progress.index >= progress.total ? 'שוב מההתחלה' : 'המשך'}
                  </button>
                )}
              </div>
            )}
          </div>
        )}

        {!song && !played && status === 'ready' && (
          <div className="welcome">
            <div className="welcome-badge">
              <Icon name="sparkles" /> פסנתר כנף וסטודיו ללימוד
            </div>
            <h1>הבמה שלכם מוכנה</h1>
            <p>
              נגנו בחופשיות עם 10 כלי נגינה, שכבות צליל, ארפג׳יאטור, מקצבי תופים ומורה אישי צמוד.
            </p>
            <div className="key-guide" aria-hidden>
              <span><kbd>Z</kbd>–<kbd>1</kbd> ארבע אוקטבות</span>
              <span><kbd>Shift</kbd> קליד שחור</span>
              <span><kbd>רווח</kbd> דוושת הדהוד</span>
            </div>
            <div className="welcome-actions">
              <button className="btn primary" onClick={() => startLesson(LESSONS[0])}>
                <Icon name="teacher" /> שיעור ראשון עם המורה
              </button>
              <button className="btn" onClick={() => setAiOpen(true)}>
                <Icon name="ai" /> יצירה עם AI
              </button>
              <button className="btn" onClick={() => setMenu(true)}>
                <Icon name="music" /> שירים ושיעורים
              </button>
            </div>
          </div>
        )}
        {status === 'loading' && <div className="welcome"><div className="spinner" /><p>מכוון את פסנתר הכנף…</p></div>}
        {status === 'error' && <div className="welcome"><h1>הצליל לא נטען</h1><p>נסו לפתוח את התוכנה מחדש.</p></div>}

        <Stage
          lo={lo}
          hi={hi}
          keymap={keymap}
          labels={prefs.labels}
          showNoteNames={prefs.showNoteNames}
          visualizer={prefs.visualizer}
          visualMode={prefs.visualMode}
          scaleNotes={scaleNotes}
          scaleRoot={prefs.scaleRoot}
          arcadeJudge={arcade ? arcadeJudge : null}
          onPlayNote={() => setPlayed(true)}
        />
      </main>

      <footer className="controls">
        <div className="group">
          <button className={`rec ${recording ? 'on' : ''}`} onClick={toggleRec}>
            <span className="rec-dot" />
            {recording ? `עצירה · ${fmtTime(recTime)}` : 'הקלטה'}
          </button>
          <button className="btn ghost" onClick={save} disabled={!song || recording} title="שמירת השיר הפתוח כקובץ MIDI">
            <Icon name="save" /> שמירה
          </button>
        </div>

        <div className="group center-controls">
          <button className="inst-chip" onClick={() => setSettings(true)} title="החלפת כלי נגינה ושכבות">
            <span className="emoji" aria-hidden>{prefs.instrument === 'custom' ? '🎙️' : inst.emoji}</span>
            <span>{prefs.instrument === 'custom' ? (customSample || 'סמפלר אישי') : inst.name}{layerInst ? ` + ${layerInst.name}` : ''}</span>
          </button>
          <label className="ctl">
            <span>אוקטבה</span>
            <span className="stepper">
              <button onClick={() => setOct(-1)} aria-label="אוקטבה למטה">−</button>
              <b>{prefs.octave > 0 ? `+${prefs.octave}` : prefs.octave}</b>
              <button onClick={() => setOct(1)} aria-label="אוקטבה למעלה">+</button>
            </span>
          </label>
          <label className="ctl">
            <span>סולם</span>
            <span className="stepper">
              <button onClick={() => setTranspose((t) => Math.max(-11, t - 1))} aria-label="חצי טון למטה">−</button>
              <b>{transpose > 0 ? `+${transpose}` : transpose}</b>
              <button onClick={() => setTranspose((t) => Math.min(11, t + 1))} aria-label="חצי טון למעלה">+</button>
            </span>
          </label>
          <div className="metro-group">
            <button className={`pedal ${metroOn ? 'on' : ''}`} onClick={toggleMetro} title="מטרונום ומקצב">
              <span className={`beat-led ${beat === 0 ? 'accent' : beat !== null ? 'on' : ''}`} />
              <Icon name={prefs.groove === 'click' ? 'metronome' : 'drum'} /> {prefs.bpm}
            </button>
            <div className="stepper compact">
              <button onClick={() => set('bpm', Math.max(40, prefs.bpm - 5))} aria-label="האט מטרונום">−</button>
              <button onClick={() => set('bpm', Math.min(220, prefs.bpm + 5))} aria-label="האץ מטרונום">+</button>
            </div>
            <button className="ab-btn" onClick={tapTempo} title="הקישו בקצב כדי לזהות BPM (Tap Tempo)">
              Tap
            </button>
          </div>
          <button className={`pedal ${arpOn ? 'on' : ''}`} onClick={toggleArp} title="ארפג׳יאטור – מפרק אקורדים אוטומטית לפי הקצב">
            <Icon name="arp" /> ארפג׳יו
          </button>
          <button
            className={`pedal ${liveLoop === 'rec' ? 'rec-loop' : liveLoop === 'play' ? 'on' : ''}`}
            onClick={() => engine.toggleLiveLoop()}
            title="לופר חי: הקליטו משפט מוזיקלי ונגנו עליו שכבות"
          >
            <Icon name="loop" /> {liveLoop === 'rec' ? 'מקליט לופ…' : liveLoop === 'play' ? 'לופ פעיל (נקה)' : 'לופר חי'}
          </button>
          <button
            className={`pedal ${sustain ? 'on' : ''}`}
            onPointerDown={() => {
              engine.setSustain(!engine.sustainOn)
              setSustain(engine.sustainOn)
            }}
            title="דוושת הדהוד (רווח)"
          >
            <Icon name="pedal" /> דוושה
          </button>
        </div>

        <div className="group">
          <label className="ctl vol">
            <Icon name="volume" />
            <input
              type="range"
              dir="ltr"
              min={0}
              max={1}
              step={0.01}
              value={prefs.volume}
              onChange={(e) => set('volume', Number(e.target.value))}
              style={{ ['--p' as string]: `${prefs.volume * 100}%` }}
            />
          </label>
          <button className="round" onClick={() => setSettings(true)} title="הגדרות סטודיו">
            <Icon name="gear" />
          </button>
          <button className="round" onClick={() => setHelp(true)} title="קיצורי מקלדת">
            <Icon name="help" />
          </button>
        </div>
      </footer>

      {settings && (
        <div className="drawer-wrap" onClick={() => setSettings(false)}>
          <aside className="drawer" onClick={(e) => e.stopPropagation()} aria-label="הגדרות">
            <div className="drawer-head">
              <h2>הגדרות סטודיו</h2>
              <button className="round" onClick={() => setSettings(false)} aria-label="סגירה">
                <Icon name="close" />
              </button>
            </div>

            <section>
              <h3><Icon name="palette" /> ערכת נושא</h3>
              <div className="theme-grid">
                {THEMES.map((t) => (
                  <button
                    key={t.id}
                    className={`theme-card ${prefs.theme === t.id ? 'on' : ''}`}
                    onClick={() => set('theme', t.id)}
                  >
                    <span className="theme-swatch" style={{ background: t.bg, borderColor: t.accent }}>
                      <span style={{ background: t.accent }} />
                    </span>
                    <span>{t.name}</span>
                  </button>
                ))}
              </div>
            </section>

            <section>
              <h3>כלי נגינה ראשי</h3>
              <div className="inst-grid">
                {INSTRUMENTS.map((i) => (
                  <button key={i.id} className={`inst ${prefs.instrument === i.id ? 'on' : ''}`} onClick={() => set('instrument', i.id)}>
                    <span className="emoji" aria-hidden>{i.emoji}</span>
                    <span className="inst-name">{i.name}</span>
                    <span className="inst-hint">{i.hint}</span>
                  </button>
                ))}
              </div>
              <div className={`sampler-card ${prefs.instrument === 'custom' ? 'on' : ''}`}>
                <div className="sampler-head">
                  <b>🎙️ סמפלר אישי (הקלטה של מישהו)</b>
                  <span>{customSample ? `נטען: ${customSample}` : 'העלו הקלטה או הקליטו במיקרופון ונגנו אותה על כל הקלידים'}</span>
                </div>
                <div className="sampler-actions">
                  {customSample && (
                    <button
                      className={`btn ${prefs.instrument === 'custom' ? 'primary' : ''}`}
                      onClick={() => set('instrument', 'custom')}
                    >
                      נגן סמפלר
                    </button>
                  )}
                  <button className="btn" onClick={() => void uploadCustomSample()}>
                    <Icon name="folder" /> העלה הקלטה
                  </button>
                  <button className={`btn ${micRec ? 'primary' : ''}`} onClick={() => void toggleMicSample()}>
                    <Icon name="mic" /> {micRec ? 'עצור ושמור' : 'הקלט ממיקרופון'}
                  </button>
                </div>
              </div>
            </section>

            <section>
              <h3><Icon name="layers" /> שכבת צליל שנייה (Dual Layer)</h3>
              <div className="layer-chips">
                <button
                  className={`chip-btn ${prefs.layerInstrument === 'none' ? 'on' : ''}`}
                  onClick={() => set('layerInstrument', 'none')}
                >
                  ללא
                </button>
                {INSTRUMENTS.filter((i) => i.id !== prefs.instrument).map((i) => (
                  <button
                    key={i.id}
                    className={`chip-btn ${prefs.layerInstrument === i.id ? 'on' : ''}`}
                    onClick={() => set('layerInstrument', i.id)}
                  >
                    {i.emoji} {i.name}
                  </button>
                ))}
              </div>
              {prefs.layerInstrument !== 'none' && (
                <Slider label="עוצמת השכבה השנייה" hint="איזון בין הכלי הראשי לשכבה" value={prefs.layerMix} onChange={(v) => set('layerMix', v)} />
              )}
            </section>

            <section>
              <h3>אפקטים ואקוסטיקה</h3>
              <Slider label="הד (ריוורב)" hint="כמה החדר מהדהד" value={prefs.reverb} onChange={(v) => set('reverb', v)} />
              <Slider label="השהייה (אקו)" hint="חזרות של הצליל אחרי הנגינה" value={prefs.delay} onChange={(v) => set('delay', v)} />
              <div className="row">
                <span>זמן ההשהייה</span>
                <div className="seg">
                  {(
                    [
                      [0.12, 'קצר'],
                      [0.25, 'בינוני'],
                      [0.42, 'ארוך']
                    ] as const
                  ).map(([v, l]) => (
                    <button key={v} className={prefs.delayTime === v ? 'on' : ''} onClick={() => set('delayTime', v)} disabled={prefs.delay === 0}>
                      {l}
                    </button>
                  ))}
                </div>
              </div>
              <Slider label="בהירות" hint="שמאלה: צליל רך ועמום. ימינה: צליל חד" value={prefs.brightness} onChange={(v) => set('brightness', v)} />
              <div className="eq-grid">
                <label className="eq-band">
                  <span>בס</span>
                  <input
                    type="range"
                    dir="ltr"
                    min={-12}
                    max={12}
                    step={1}
                    value={prefs.eqLow ?? 0}
                    onChange={(e) => set('eqLow', Number(e.target.value))}
                    style={{ ['--p' as string]: `${(((prefs.eqLow ?? 0) + 12) / 24) * 100}%` }}
                  />
                  <b>{(prefs.eqLow ?? 0) > 0 ? `+${prefs.eqLow}` : prefs.eqLow ?? 0}dB</b>
                </label>
                <label className="eq-band">
                  <span>אמצע</span>
                  <input
                    type="range"
                    dir="ltr"
                    min={-12}
                    max={12}
                    step={1}
                    value={prefs.eqMid ?? 0}
                    onChange={(e) => set('eqMid', Number(e.target.value))}
                    style={{ ['--p' as string]: `${(((prefs.eqMid ?? 0) + 12) / 24) * 100}%` }}
                  />
                  <b>{(prefs.eqMid ?? 0) > 0 ? `+${prefs.eqMid}` : prefs.eqMid ?? 0}dB</b>
                </label>
                <label className="eq-band">
                  <span>טרבל</span>
                  <input
                    type="range"
                    dir="ltr"
                    min={-12}
                    max={12}
                    step={1}
                    value={prefs.eqHigh ?? 0}
                    onChange={(e) => set('eqHigh', Number(e.target.value))}
                    style={{ ['--p' as string]: `${(((prefs.eqHigh ?? 0) + 12) / 24) * 100}%` }}
                  />
                  <b>{(prefs.eqHigh ?? 0) > 0 ? `+${prefs.eqHigh}` : prefs.eqHigh ?? 0}dB</b>
                </label>
              </div>
              <div className="row">
                <span>תדר כוונון (A4)</span>
                <div className="seg">
                  {([432, 440, 442] as const).map((hz) => (
                    <button key={hz} className={prefs.tuningHz === hz ? 'on' : ''} onClick={() => set('tuningHz', hz)}>
                      {hz}Hz
                    </button>
                  ))}
                </div>
              </div>
            </section>

            <section>
              <h3>מקצב, ארפג׳יו וסולם</h3>
              <div className="row">
                <span>סגנון מטרונום</span>
                <div className="seg">
                  {GROOVES.map((g) => (
                    <button key={g.id} className={prefs.groove === g.id ? 'on' : ''} onClick={() => set('groove', g.id)}>
                      {g.name}
                    </button>
                  ))}
                </div>
              </div>
              <div className="row">
                <span>דפוס ארפג׳יו</span>
                <div className="seg">
                  {(
                    [
                      ['up', 'עולה'],
                      ['down', 'יורד'],
                      ['updown', 'הלוך-חזור']
                    ] as const
                  ).map(([v, l]) => (
                    <button key={v} className={prefs.arpMode === v ? 'on' : ''} onClick={() => set('arpMode', v)}>
                      {l}
                    </button>
                  ))}
                </div>
              </div>
              <div className="row">
                <span>הדגשת סולם</span>
                <div className="scale-pick">
                  <select value={prefs.scaleRoot} onChange={(e) => set('scaleRoot', Number(e.target.value))} disabled={prefs.scaleId === 'none'}>
                    {SCALE_ROOTS.map((r) => (
                      <option key={r.pc} value={r.pc}>{r.name}</option>
                    ))}
                  </select>
                  <select value={prefs.scaleId} onChange={(e) => set('scaleId', e.target.value as ScaleId)}>
                    {SCALES.map((s) => (
                      <option key={s.id} value={s.id}>{s.name}</option>
                    ))}
                  </select>
                </div>
              </div>
            </section>

            <section>
              <h3>נגינה ותצוגה</h3>
              <Slider label="עוצמת הקשה מהמקלדת" hint="כמה חזק נשמע מקש במקלדת המחשב" value={(prefs.touch - 0.3) / 0.7} onChange={(v) => set('touch', 0.3 + v * 0.7)} />
              <div className="row">
                <span>מה כתוב על הקלידים</span>
                <div className="seg">
                  {(
                    [
                      ['keys', 'מקשים'],
                      ['notes', 'תווים'],
                      ['none', 'ללא']
                    ] as const
                  ).map(([v, l]) => (
                    <button key={v} className={prefs.labels === v ? 'on' : ''} onClick={() => set('labels', v)}>
                      {l}
                    </button>
                  ))}
                </div>
              </div>
              <div className="row">
                <span>שמות תווים על קוביות נופלות</span>
                <div className="seg">
                  <button className={prefs.showNoteNames ? 'on' : ''} onClick={() => set('showNoteNames', true)}>מוצג</button>
                  <button className={!prefs.showNoteNames ? 'on' : ''} onClick={() => set('showNoteNames', false)}>מוסתר</button>
                </div>
              </div>
              <div className="row">
                <span>אקורד בלחיצה אחת (הרמוניה)</span>
                <div className="seg">
                  {(
                    [
                      ['off', 'כבוי'],
                      ['octave', 'אוקטבה'],
                      ['fifth', 'כוח 5'],
                      ['triad', 'אקורד']
                    ] as const
                  ).map(([v, l]) => (
                    <button key={v} className={prefs.harmonize === v ? 'on' : ''} onClick={() => set('harmonize', v)}>
                      {l}
                    </button>
                  ))}
                </div>
              </div>
              <div className="row">
                <span>סגנון במה (ויזואל)</span>
                <div className="seg">
                  {(
                    [
                      ['classic', 'קלאסי'],
                      ['galaxy', 'גלקסיה'],
                      ['mirror', 'מראה']
                    ] as const
                  ).map(([v, l]) => (
                    <button key={v} className={prefs.visualMode === v ? 'on' : ''} onClick={() => set('visualMode', v)}>
                      {l}
                    </button>
                  ))}
                </div>
              </div>
              <div className="row">
                <span>סגנון קלידים</span>
                <div className="seg">
                  {(
                    [
                      ['classic', 'שנהב'],
                      ['neon', 'ניאון'],
                      ['wood', 'עץ']
                    ] as const
                  ).map(([v, l]) => (
                    <button key={v} className={prefs.keyStyle === v ? 'on' : ''} onClick={() => set('keyStyle', v)}>
                      {l}
                    </button>
                  ))}
                </div>
              </div>
              <div className="row">
                <span>פאד אקורדים מהיר</span>
                <div className="seg">
                  <button className={prefs.showPads ? 'on' : ''} onClick={() => set('showPads', true)}>מוצג</button>
                  <button className={!prefs.showPads ? 'on' : ''} onClick={() => set('showPads', false)}>מוסתר</button>
                </div>
              </div>
              <div className="row">
                <span>מעגל הקווינטות החי</span>
                <div className="seg">
                  <button className={prefs.showWheel ? 'on' : ''} onClick={() => set('showWheel', true)}>מוצג</button>
                  <button className={!prefs.showWheel ? 'on' : ''} onClick={() => set('showWheel', false)}>מוסתר</button>
                </div>
              </div>
              <div className="row">
                <span>גל קול חי (Visualizer)</span>
                <div className="seg">
                  <button className={prefs.visualizer ? 'on' : ''} onClick={() => set('visualizer', true)}>פעיל</button>
                  <button className={!prefs.visualizer ? 'on' : ''} onClick={() => set('visualizer', false)}>כבוי</button>
                </div>
              </div>
            </section>

            <section>
              <h3>🎛️ מנוע Rust ואפקטים מתקדמים</h3>
              <div className="row">
                <span>עוצמה ראשית ({Math.round(masterVol * 100)}%)</span>
                <input
                  type="range"
                  min={0}
                  max={3}
                  step={0.05}
                  value={masterVol}
                  onChange={(e) => {
                    const v = Number(e.target.value)
                    setMasterVol(v)
                    rustSend({ type: 'set_pro_fx', masterVol: v, ...proFx })
                  }}
                />
              </div>
              <div className="row">
                <span>חום / דיסטורשן (Drive)</span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={proFx.drive}
                  onChange={(e) => {
                    const n = { ...proFx, drive: Number(e.target.value) }
                    setProFx(n)
                    rustSend({ type: 'set_pro_fx', masterVol, ...n })
                  }}
                />
              </div>
              <div className="row">
                <span>קורוס (Chorus)</span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={proFx.chorus}
                  onChange={(e) => {
                    const n = { ...proFx, chorus: Number(e.target.value) }
                    setProFx(n)
                    rustSend({ type: 'set_pro_fx', masterVol, ...n })
                  }}
                />
              </div>
              <div className="row">
                <span>פייזר (Phaser)</span>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={proFx.phaser}
                  onChange={(e) => {
                    const n = { ...proFx, phaser: Number(e.target.value) }
                    setProFx(n)
                    rustSend({ type: 'set_pro_fx', masterVol, ...n })
                  }}
                />
              </div>
              <div className="row">
                <span>Pitch Bend ({proFx.pitchBend.toFixed(1)})</span>
                <input
                  type="range"
                  min={-2}
                  max={2}
                  step={0.1}
                  value={proFx.pitchBend}
                  onChange={(e) => {
                    const n = { ...proFx, pitchBend: Number(e.target.value) }
                    setProFx(n)
                    rustSend({ type: 'set_pro_fx', masterVol, ...n })
                  }}
                />
              </div>
              <div className="row">
                <span>פיצול מקלדת (Split)</span>
                <div className="seg">
                  <button
                    className={splitCfg.enabled ? 'on' : ''}
                    onClick={() => {
                      const n = { ...splitCfg, enabled: true }
                      setSplitCfg(n)
                      rustSend({ type: 'set_split', ...n })
                    }}
                  >
                    פעיל
                  </button>
                  <button
                    className={!splitCfg.enabled ? 'on' : ''}
                    onClick={() => {
                      const n = { ...splitCfg, enabled: false }
                      setSplitCfg(n)
                      rustSend({ type: 'set_split', ...n })
                    }}
                  >
                    כבוי
                  </button>
                </div>
              </div>
              {splitCfg.enabled && (
                <div className="row">
                  <span>כלי ליד שמאל</span>
                  <select
                    value={splitCfg.left}
                    onChange={(e) => {
                      const n = { ...splitCfg, left: e.target.value as InstrumentId }
                      setSplitCfg(n)
                      rustSend({ type: 'set_split', ...n })
                    }}
                  >
                    {INSTRUMENTS.map((ins) => (
                      <option key={ins.id} value={ins.id}>
                        {ins.emoji} {ins.name}
                      </option>
                    ))}
                  </select>
                </div>
              )}
              <div className="row">
                <span>SoundFont (.sf2)</span>
                <button className="btn" onClick={() => rustSend({ type: 'load_sf2' })}>
                  {sf2Name ? `📦 ${sf2Name}` : '📦 טען קובץ SF2'}
                </button>
              </div>
            </section>

            <section>
              <h3><Icon name="update" /> עדכונים וגרסה (GitHub Releases)</h3>
              <div className="update-drawer-card">
                <div className="row" style={{ marginBottom: 8 }}>
                  <span>גרסה נוכחית</span>
                  <b dir="ltr">v{APP_VERSION}</b>
                </div>
                <div className="row" style={{ marginBottom: 10 }}>
                  <span>בדיקה אוטומטית בהפעלה</span>
                  <div className="seg">
                    <button className={prefs.autoCheckUpdates ? 'on' : ''} onClick={() => set('autoCheckUpdates', true)}>פעיל</button>
                    <button className={!prefs.autoCheckUpdates ? 'on' : ''} onClick={() => set('autoCheckUpdates', false)}>כבוי</button>
                  </div>
                </div>
                <button
                  className="btn primary"
                  style={{ width: '100%', justifyContent: 'center' }}
                  onClick={() => void checkUpdates(false)}
                  disabled={updateState.checking}
                >
                  <Icon name="update" /> {updateState.checking ? 'בודק מול GitHub Releases…' : 'בדוק עדכונים עכשיו'}
                </button>
                {updateState.error && <p className="err-text" style={{ margin: '8px 0 0', fontSize: 12.5 }}>{updateState.error}</p>}
                {!updateState.checking && !updateState.error && updateState.latest && (
                  <div className={`update-box ${updateState.hasUpdate ? 'new' : ''}`} style={{ marginTop: 10, padding: 10, fontSize: 12.5 }}>
                    {updateState.hasUpdate ? (
                      <>
                        <b>נמצאה גרסה חדשה: v{updateState.latest}!</b>
                        {updatePct !== null ? (
                          <div style={{ marginTop: 10 }}>
                            <div style={{ marginBottom: 6 }}>מוריד ומפעיל התקנה… {updatePct}%</div>
                            <div className="teacher-progress" style={{ marginTop: 0 }}>
                              <div style={{ width: `${updatePct}%` }} />
                            </div>
                          </div>
                        ) : platformAsset ? (
                          <div className="release-assets">
                            {desktopApi()?.installUpdate ? (
                              <button className="btn primary" style={{ width: '100%', justifyContent: 'center' }} onClick={() => void runSilentUpdate()}>
                                עדכן והתקן עכשיו
                              </button>
                            ) : (
                              <a className="asset-link" href={platformAsset.url} target="_blank" rel="noreferrer">
                                ⬇ הורדת עדכון ({platformAsset.name})
                              </a>
                            )}
                          </div>
                        ) : (
                          <div className="release-assets">
                            <a className="asset-link" href={updateState.url} target="_blank" rel="noreferrer">
                              פתיחת דף ההורדות ב-GitHub
                            </a>
                          </div>
                        )}
                      </>
                    ) : (
                      <span>
                        התוכנה מעודכנת (גרסה אחרונה ב-Releases: <bdi dir="ltr">v{updateState.latest}</bdi>)
                        {updateState.checkedAt ? ` · נבדק ב-${updateState.checkedAt}` : ''}
                      </span>
                    )}
                  </div>
                )}
              </div>
            </section>

            <button
              className="btn ghost reset"
              onClick={() =>
                setPrefs((p) => ({
                  ...p,
                  ...DEFAULT_FX,
                  touch: DEFAULTS.touch,
                  instrument: 'piano',
                  layerInstrument: 'none',
                  scaleId: 'none',
                  showNoteNames: true,
                  visualizer: true,
                  theme: 'brass'
                }))
              }
            >
              איפוס להגדרות ברירת המחדל
            </button>
          </aside>
        </div>
      )}

      {arcadeResult && (
        <div className="modal-wrap" onClick={() => setArcadeResult(null)}>
          <div className="modal result arcade-result" onClick={(e) => e.stopPropagation()}>
            <div className="arcade-grade" data-grade={arcadeResult.accuracy >= 95 ? 'S' : arcadeResult.accuracy >= 85 ? 'A' : arcadeResult.accuracy >= 70 ? 'B' : 'C'}>
              {arcadeResult.accuracy >= 95 ? 'S' : arcadeResult.accuracy >= 85 ? 'A' : arcadeResult.accuracy >= 70 ? 'B' : 'C'}
            </div>
            <h2>
              {arcadeResult.isNewBest ? 'שיא חדש! 🏆' : arcadeResult.accuracy >= 85 ? 'ביצוע אדיר!' : 'סיכום מצב ארקייד'}
            </h2>
            <div className="stats">
              <div><b>{arcadeResult.score.toLocaleString()}</b><span>ניקוד סופי</span></div>
              <div><b>{arcadeResult.accuracy}%</b><span>דיוק</span></div>
              <div><b>{arcadeResult.bestCombo}</b><span>רצף שיא</span></div>
              <div><b>{arcadeResult.best.toLocaleString()}</b><span>שיא בשיר</span></div>
            </div>
            <div className="arcade-breakdown">
              <span className="perf">מושלם: {arcadeResult.perfect}</span>
              <span className="good">טוב: {arcadeResult.good}</span>
              <span className="ok">כמעט: {arcadeResult.ok}</span>
              <span className="miss">פספוס: {arcadeResult.miss}</span>
            </div>
            <div className="modal-actions">
              <button
                className="btn primary"
                onClick={() => {
                  setArcadeResult(null)
                  setArcadeStats(EMPTY_ARCADE)
                  engine.seek(0)
                  engine.play()
                  setPlaying(true)
                }}
              >
                שחק שוב
              </button>
              <button className="btn" onClick={() => setArcadeResult(null)}>סגור</button>
            </div>
          </div>
        </div>
      )}

      {result && (
        <div className="modal-wrap" onClick={() => setResult(null)}>
          <div className="modal result" onClick={(e) => e.stopPropagation()}>
            <div className="big-stars" aria-label={`${result.stars} כוכבים`}>
              {[1, 2, 3].map((n) => (
                <span key={n} className={n <= result.stars ? 'on' : ''} style={{ animationDelay: `${n * 0.12}s` }}>★</span>
              ))}
            </div>
            <h2>{result.stars === 3 ? 'מושלם!' : result.stars === 2 ? 'כל הכבוד!' : 'סיימתם! עוד קצת תרגול'}</h2>
            <div className="stats">
              <div><b>{result.accuracy}%</b><span>דיוק</span></div>
              <div><b>{result.notes}</b><span>צלילים נכונים</span></div>
              <div><b>{result.wrong}</b><span>טעויות</span></div>
              <div><b>{result.bestStreak}</b><span>הרצף הכי ארוך</span></div>
            </div>
            <p className="dim">
              {result.stars === 3
                ? 'ניגנתם כמעט בלי טעויות. אפשר לנסות במהירות גבוהה יותר או לעבור לשיעור הבא.'
                : 'נסו שוב לאט. המורה מחכה בכל צליל, אז אין צורך למהר.'}
            </p>
            <div className="welcome-actions">
              {nextLesson && (
                <button className="btn primary" onClick={() => startLesson(nextLesson)}>
                  השיעור הבא: {nextLesson.title}
                </button>
              )}
              <button
                className={`btn ${nextLesson ? '' : 'primary'}`}
                onClick={() => {
                  setResult(null)
                  stopSong()
                  setTeacher({ text: 'עוד פעם מההתחלה. לחצו ▶ כשאתם מוכנים.', tone: 'info' })
                }}
              >
                שוב
              </button>
            </div>
          </div>
        </div>
      )}

      {rustStudioOpen && (
        <div className="modal-wrap" onClick={() => setRustStudioOpen(false)}>
          <div className="modal" style={{ maxWidth: 560 }} onClick={(e) => e.stopPropagation()}>
            <h2>🥁 תופים, אימון שמיעה והקלטת WAV</h2>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 8, margin: '12px 0' }}>
              {[
                ['Kick', 'בייס'],
                ['Snare', 'סנר'],
                ['HatClosed', 'היי-הט סגור'],
                ['HatOpen', 'היי-הט פתוח'],
                ['Clap', 'כף'],
                ['TomLow', 'טום נמוך'],
                ['TomMid', 'טום אמצעי'],
                ['TomHigh', 'טום גבוה'],
                ['Rim', 'רים'],
                ['Crash', 'Crash'],
                ['Ride', 'Ride'],
                ['Cowbell', 'פעמון'],
                ['Shaker', 'שייקר'],
                ['Conga', 'קונגה'],
                ['Clave', 'קלאווה'],
                ['SubDrop', 'סאב דרופ']
              ].map(([pad, lbl]) => (
                <button
                  key={pad}
                  className="btn"
                  style={{ justifyContent: 'center', padding: '10px 6px' }}
                  onPointerDown={() => rustSend({ type: 'trigger_drum', pad })}
                >
                  {lbl}
                </button>
              ))}
            </div>

            <div style={{ borderTop: '1px solid rgba(255,255,255,0.1)', paddingTop: 12, marginTop: 12 }}>
              <h3 style={{ margin: '0 0 8px', fontSize: 15 }}>🎧 אימון שמיעה ({earScore.ok}/{earScore.total})</h3>
              <div style={{ display: 'flex', gap: 8, marginBottom: 8, flexWrap: 'wrap' }}>
                <button
                  className={`btn ${earKind === 'interval' ? 'primary' : ''}`}
                  onClick={() => {
                    setEarKind('interval')
                    const root = 55 + Math.floor(Math.random() * 12)
                    const ivs = [3, 4, 5, 7, 12]
                    const idx = Math.floor(Math.random() * ivs.length)
                    const notes = [root, root + ivs[idx]]
                    setEarQ({ notes, options: ['טרצה קטנה', 'טרצה גדולה', 'קוורטה', 'קווינטה', 'אוקטבה'], correct: idx })
                    notes.forEach((m) => {
                      engine.noteOn(m, 0.78)
                      setTimeout(() => engine.noteOff(m), 500)
                    })
                  }}
                >
                  מרווחים
                </button>
                <button
                  className={`btn ${earKind === 'chord' ? 'primary' : ''}`}
                  onClick={() => {
                    setEarKind('chord')
                    const root = 55 + Math.floor(Math.random() * 12)
                    const chs = [
                      [0, 4, 7],
                      [0, 3, 7],
                      [0, 3, 6],
                      [0, 4, 8],
                      [0, 4, 7, 10]
                    ]
                    const idx = Math.floor(Math.random() * chs.length)
                    const notes = chs[idx].map((iv) => root + iv)
                    setEarQ({ notes, options: ['מז׳ור', 'מינור', 'מוקטן', 'מוגדל', 'דומיננט 7'], correct: idx })
                    notes.forEach((m) => {
                      engine.noteOn(m, 0.75)
                      setTimeout(() => engine.noteOff(m), 650)
                    })
                  }}
                >
                  אקורדים
                </button>
                <button
                  className="btn"
                  onClick={() =>
                    earQ.notes.forEach((m) => {
                      engine.noteOn(m, 0.78)
                      setTimeout(() => engine.noteOff(m), 550)
                    })
                  }
                >
                  🔊 השמע שוב
                </button>
              </div>
              <p className="dim" style={{ margin: '4px 0 8px' }}>{earScore.msg}</p>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                {earQ.options.map((opt, idx) => (
                  <button
                    key={opt}
                    className="btn"
                    onClick={() => {
                      const ok = idx === earQ.correct
                      setEarScore((s) => ({
                        ok: s.ok + (ok ? 1 : 0),
                        total: s.total + 1,
                        msg: ok ? 'נכון מאוד! ✨' : `לא מדויק — התשובה: ${earQ.options[earQ.correct]}`
                      }))
                    }}
                  >
                    {opt}
                  </button>
                ))}
              </div>
            </div>

            <div style={{ borderTop: '1px solid rgba(255,255,255,0.1)', paddingTop: 12, marginTop: 12, display: 'flex', gap: 8 }}>
              <button
                className={`btn ${wavRec ? 'primary' : ''}`}
                onClick={() => rustSend({ type: 'toggle_wav_record' })}
              >
                {wavRec ? '⏹ עצור הקלטת WAV' : '🎙 הקלט אודיו (WAV)'}
              </button>
              <button className="btn" onClick={() => rustSend({ type: 'export_wav' })}>
                💿 ייצא קובץ WAV
              </button>
              <button className="btn" style={{ marginRight: 'auto' }} onClick={() => setRustStudioOpen(false)}>
                סגירה
              </button>
            </div>
          </div>
        </div>
      )}

      {help && (
        <div className="modal-wrap" onClick={() => setHelp(false)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <h2>איך מנגנים</h2>
            <ul className="help">
              <li>כל שורה במקלדת היא סולם שעולה משמאל לימין, ומתחילה בדו</li>
              <li><kbd>Z</kbd> אוקטבה 2, <kbd>A</kbd> אוקטבה 3, <kbd>Q</kbd> אוקטבה 4, <kbd>1</kbd> אוקטבה 5</li>
              <li><kbd>Shift</kbd> + מקש: הקליד השחור שמעליו (דיאז)</li>
              <li><kbd>רווח</kbd> דוושת הדהוד (להחזיק)</li>
              <li><kbd>←</kbd> <kbd>→</kbd> הזזת אוקטבה</li>
              <li><kbd>↑</kbd> <kbd>↓</kbd> העלאה או הורדה בחצי טון</li>
              <li><kbd>Esc</kbd> השתקת כל הצלילים</li>
            </ul>
            <p className="dim">
              <b>המורה:</b> בחרו שיעור בתפריט למעלה, או פתחו שיר ובחרו "עם מורה". השיר עוצר בכל צליל שלכם ומחכה
              שתנגנו את הקליד שמהבהב בצהוב.
            </p>
            <p className="credit">
              צליל הפסנתר: <bdi dir="ltr">Salamander Grand Piano · Alexander Holm · CC BY 3.0</bdi>
            </p>
            <button className="btn primary" onClick={() => setHelp(false)}>הבנתי</button>
          </div>
        </div>
      )}

      {aiOpen && (
        <div className="modal-wrap" onClick={() => setAiOpen(false)}>
          <div className="modal ai-modal" onClick={(e) => e.stopPropagation()}>
            <div className="drawer-head">
              <h2><Icon name="ai" /> סטודיו AI</h2>
              <button className="round" onClick={() => setAiOpen(false)} aria-label="סגירה">
                <Icon name="close" />
              </button>
            </div>

            <div className="ai-jam-card">
              <div>
                <b>אלתור משותף (תור ה-AI)</b>
                <p>נגנו משפט של 3+ צלילים ועצרו לרגע — ה-AI יאזין לסולם שלכם ויענה בנגינה חיה על הפסנתר.</p>
              </div>
              <button
                className={`btn ${aiJam ? 'primary' : ''}`}
                onClick={() => {
                  const next = !aiJam
                  setAiJam(next)
                  say(next ? 'מצב תור ה-AI הופעל — נגנו משפט קצר!' : 'מצב תור ה-AI כובה')
                }}
              >
                {aiJam ? 'פעיל ✓' : 'הפעלה'}
              </button>
            </div>

            <h3 className="ai-sub">מלחין AI — יצירת קטע חדש בשתי ידיים</h3>
            <div className="ai-styles">
              {AI_STYLES.map((s) => (
                <button
                  key={s.id}
                  className={`inst ${aiStyle === s.id ? 'on' : ''}`}
                  onClick={() => setAiStyle(s.id)}
                >
                  <span className="inst-name">{s.name}</span>
                  <span className="inst-hint">{s.hint}</span>
                </button>
              ))}
            </div>

            <div className="row" style={{ marginTop: 14 }}>
              <span>אורך היצירה</span>
              <div className="seg">
                {[4, 8, 12].map((b) => (
                  <button key={b} className={aiBars === b ? 'on' : ''} onClick={() => setAiBars(b)}>
                    {b} תיבות
                  </button>
                ))}
              </div>
            </div>

            <div className="row">
              <span>רמת מורכבות</span>
              <div className="seg">
                {(
                  [
                    ['easy', 'קל'],
                    ['medium', 'בינוני'],
                    ['rich', 'עשיר']
                  ] as const
                ).map(([v, l]) => (
                  <button key={v} className={aiLevel === v ? 'on' : ''} onClick={() => setAiLevel(v)}>
                    {l}
                  </button>
                ))}
              </div>
            </div>

            <div className="welcome-actions" style={{ marginTop: 18 }}>
              <button className="btn primary" onClick={() => runAiCompose(true)}>
                <Icon name="sparkles" /> צור יצירה ונגן
              </button>
              <button className="btn" onClick={() => runAiCompose(false)}>
                צור לתרגול עם מורה
              </button>
            </div>
          </div>
        </div>
      )}

      {updatesOpen && (
        <div className="modal-wrap" onClick={() => setUpdatesOpen(false)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <div className="drawer-head">
              <h2><Icon name="update" /> עדכוני תוכנה</h2>
              <button className="round" onClick={() => setUpdatesOpen(false)} aria-label="סגירה">
                <Icon name="close" />
              </button>
            </div>
            <p className="dim" style={{ marginTop: 6 }}>
              גרסה מותקנת: <bdi dir="ltr"><b>v{APP_VERSION}</b></bdi>
            </p>
            {updateState.checking && <p>בודק עדכונים מול GitHub…</p>}
            {!updateState.checking && updateState.error && <p className="err-text">{updateState.error}</p>}
            {!updateState.checking && !updateState.error && updateState.hasUpdate && (
              <div className="update-box new">
                <b>גרסה חדשה זמינה: v{updateState.latest}!</b>
                {updateState.notes && <pre className="release-notes">{updateState.notes.slice(0, 420)}</pre>}
                {updatePct !== null ? (
                  <div style={{ marginTop: 12 }}>
                    <div style={{ marginBottom: 6 }}>מוריד ומפעיל התקנה… {updatePct}%</div>
                    <div className="teacher-progress" style={{ marginTop: 0 }}>
                      <div style={{ width: `${updatePct}%` }} />
                    </div>
                  </div>
                ) : (
                  <div className="welcome-actions" style={{ justifyContent: 'flex-start', marginTop: 12 }}>
                    {desktopApi()?.installUpdate && platformAsset ? (
                      <button className="btn primary" onClick={() => void runSilentUpdate()}>
                        עדכן והתקן עכשיו
                      </button>
                    ) : (
                      <a className="btn primary" href={platformAsset?.url || updateState.url} target="_blank" rel="noreferrer">
                        הורדת הגרסה החדשה{platformAsset ? ` (${platformAsset.name})` : ''}
                      </a>
                    )}
                  </div>
                )}
              </div>
            )}
            {!updateState.checking && !updateState.error && !updateState.hasUpdate && updateState.latest && (
              <div className="update-box">
                <b>התוכנה מעודכנת!</b> אתם משתמשים בגרסה האחרונה (<bdi dir="ltr">v{updateState.latest}</bdi>).
              </div>
            )}
            <div className="welcome-actions" style={{ marginTop: 16 }}>
              <button className="btn" onClick={() => void checkUpdates(false)} disabled={updateState.checking}>
                <Icon name="update" /> בדוק שוב
              </button>
              <button className="btn primary" onClick={() => setUpdatesOpen(false)}>סגירה</button>
            </div>
          </div>
        </div>
      )}

      {toast && <div className="toast">{toast}</div>}
    </div>
  )
}

function Slider({ label, hint, value, onChange }: { label: string; hint: string; value: number; onChange: (v: number) => void }): React.JSX.Element {
  return (
    <label className="slider">
      <span className="slider-top">
        <span>{label}</span>
        <b>{Math.round(value * 100)}%</b>
      </span>
      <input
        type="range"
        dir="ltr"
        min={0}
        max={1}
        step={0.01}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        style={{ ['--p' as string]: `${value * 100}%` }}
      />
      <span className="slider-hint">{hint}</span>
    </label>
  )
}
