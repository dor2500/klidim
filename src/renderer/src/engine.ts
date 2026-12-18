// Audio engine: instruments, effects, live playing with sustain, song playback,
// the teacher's wait-for-the-right-note mode, and recording.
import * as Tone from 'tone'
import { makeSong, type Note, type Song } from './music'
import { INSTRUMENTS, type InstrumentId } from './instruments'

const SAMPLE_NAMES = ['A0', ...[1, 2, 3, 4, 5, 6, 7].flatMap((o) => ['C', 'Ds', 'Fs', 'A'].map((n) => n + o)), 'C8']
/** Wall clock in seconds; recording timing must not depend on the audio clock running. */
const wall = (): number => performance.now() / 1000
const toNoteName = (m: number): string => Tone.Frequency(m, 'midi').toNote()

type Listener = (midi: number, on: boolean) => void

/** The part of Tone's Sampler / PolySynth API the engine uses. */
type Voice = {
  triggerAttack(note: string, time?: number, velocity?: number): unknown
  triggerRelease(note: string, time?: number): unknown
  triggerAttackRelease(note: string, duration: number, time?: number, velocity?: number): unknown
  releaseAll(time?: number): unknown
}

export type Effects = {
  reverb: number
  delay: number
  delayTime: number
  brightness: number
  eqLow?: number
  eqMid?: number
  eqHigh?: number
}
export type GrooveId = 'click' | 'pop' | 'ballad' | 'bossa'
export type ArpMode = 'up' | 'down' | 'updown'
export type HarmonizeMode = 'off' | 'octave' | 'fifth' | 'triad'

export type TeachEvent =
  | { type: 'wait'; notes: number[]; index: number; total: number }
  | { type: 'hit'; streak: number; index: number; total: number }
  | { type: 'wrong'; midi: number; expected: number[] }
  | { type: 'done'; stats: LessonStats }

export type LessonStats = { notes: number; wrong: number; accuracy: number; seconds: number; bestStreak: number }

export type HitRating = 'perfect' | 'good' | 'ok' | 'miss'
export type ArcadeStats = {
  score: number
  combo: number
  bestCombo: number
  multiplier: number
  perfect: number
  good: number
  ok: number
  miss: number
  accuracy: number
}
export type ArcadeEvent =
  | { type: 'judge'; midi: number; rating: HitRating; points: number; stats: ArcadeStats }
  | { type: 'done'; stats: ArcadeStats }

type Group = { time: number; notes: number[] }

class Engine {
  private voices = new Map<InstrumentId, Voice>()
  private voice: Voice | null = null
  instrument: InstrumentId = 'piano'
  customSampleName: string | null = null
  layerInstrument: InstrumentId | 'none' = 'none'
  layerMix = 0.55
  private layerVoice: Voice | null = null
  private input!: Tone.Gain
  private comp!: Tone.Compressor
  private eq!: Tone.EQ3
  private filter!: Tone.Filter
  private distortion!: Tone.Distortion
  private chorusFx!: Tone.Chorus
  private phaserFx!: Tone.Phaser
  private delay!: Tone.FeedbackDelay
  private reverb!: Tone.Reverb
  private limiter!: Tone.Limiter
  private out!: Tone.Volume
  private mediaDest: MediaStreamAudioDestinationNode | null = null
  private analyser: Tone.Analyser | null = null
  tuningHz: 432 | 440 | 442 = 440
  ready = false

  private pitch(m: number): string | number {
    if (this.tuningHz === 440) return toNoteName(m)
    return 440 * Math.pow(2, (m - 69) / 12) * (this.tuningHz / 440)
  }

  // live playing
  private held = new Set<number>()
  private sounding = new Set<number>()
  private sustain = false
  private liveListeners = new Set<Listener>()

  // song playback
  song: Song | null = null
  playing = false
  loop = false
  loopA: number | null = null
  loopB: number | null = null
  speed = 1
  muted = new Set<number>()
  private offset = 0 // song seconds at anchor
  private anchor = 0 // AudioContext time at anchor
  private next = 0
  private timer: number | null = null
  onSongEnd: (() => void) | null = null

  // metronome & rhythm groove
  private metroSynth: Tone.Synth | null = null
  private kickSynth: Tone.MembraneSynth | null = null
  private snareSynth: Tone.NoiseSynth | null = null
  private hatSynth: Tone.NoiseSynth | null = null
  metronome = false
  groove: GrooveId = 'click'
  bpm = 100
  private metroTimer: number | null = null
  private metroStep = 0
  onBeat: ((beat: number) => void) | null = null

  // arpeggiator
  arpOn = false
  arpMode: ArpMode = 'up'
  private arpTimer: number | null = null
  private arpIdx = 0
  private arpDir = 1

  // smart harmonizer (1-finger chord voicing)
  harmonize: HarmonizeMode = 'off'
  private harmChildren = new Map<number, number[]>()

  // live overdub looper
  loopRec = false
  loopPlaying = false
  private loopStart = 0
  private loopLen = 0
  private loopEvents: { midi: number; offset: number; dur: number; vel: number }[] = []
  private loopOpen = new Map<number, { t: number; v: number }>()
  private loopTimer: number | null = null
  onLoopState: (() => void) | null = null

  // teacher (wait mode)
  learn = false
  practice = new Set<number>() // tracks the user plays
  private groups: Group[] = []
  private gi = 0
  waiting = false
  private hits = new Set<number>()
  private streak = 0
  private stats = { hit: 0, wrong: 0, best: 0, start: 0 }
  onTeach: ((e: TeachEvent) => void) | null = null

  // arcade (continuous rhythm scoring mode)
  arcade = false
  private arcadeTargets: { midi: number; time: number; judged: boolean }[] = []
  private arcadeNextMiss = 0
  private arcadeState = { score: 0, combo: 0, bestCombo: 0, perfect: 0, good: 0, ok: 0, miss: 0 }
  onArcade: ((e: ArcadeEvent) => void) | null = null

  // recording
  recording = false
  private recStart = 0
  private recOpen = new Map<number, { t: number; v: number }>()
  private recNotes: Note[] = []

  async init(fx: Effects): Promise<void> {
    Tone.setContext(new Tone.Context({ latencyHint: 'interactive', lookAhead: 0 }))
    this.limiter = new Tone.Limiter(-0.2).toDestination()
    this.out = new Tone.Volume(6).connect(this.limiter)
    this.comp = new Tone.Compressor({ threshold: -20, ratio: 3.5, attack: 0.004, release: 0.14 })
    this.reverb = new Tone.Reverb({ decay: 2.8, preDelay: 0.01 })
    await this.reverb.generate()
    this.delay = new Tone.FeedbackDelay({ delayTime: 0.25, feedback: 0.3 })
    this.distortion = new Tone.Distortion(0)
    this.chorusFx = new Tone.Chorus(1.5, 3.5, 0.4).start()
    this.chorusFx.wet.value = 0.1
    this.phaserFx = new Tone.Phaser({ frequency: 0.7, octaves: 3, baseFrequency: 350 })
    this.phaserFx.wet.value = 0
    this.filter = new Tone.Filter({ type: 'lowpass', frequency: 20000, rolloff: -12 })
    this.eq = new Tone.EQ3({ low: 0, mid: 0, high: 0 })
    // Makeup gain (2.6x) brings quiet Salamander MP3 samples up to true full volume
    this.input = new Tone.Gain(2.6)
    this.input.chain(this.eq, this.distortion, this.filter, this.chorusFx, this.phaserFx, this.delay, this.reverb, this.comp, this.out)
    this.setEffects(fx)

    const base = new URL('samples/', document.baseURI).href
    const urls: Record<string, string> = {}
    for (const n of SAMPLE_NAMES) urls[n.replace('s', '#')] = `${n}.mp3`
    const sampler = await new Promise<Tone.Sampler>((resolve, reject) => {
      const s: Tone.Sampler = new Tone.Sampler({ urls, baseUrl: base, release: 1.1, onload: () => resolve(s), onerror: reject })
    })
    sampler.connect(this.input)
    this.voices.set('piano', sampler)
    this.voice = sampler
    this.analyser = new Tone.Analyser('waveform', 64)
    this.out.connect(this.analyser)
    this.metroSynth = new Tone.Synth({
      oscillator: { type: 'triangle' },
      envelope: { attack: 0.001, decay: 0.04, sustain: 0, release: 0.03 }
    }).connect(this.out)
    this.metroSynth.volume.value = -8
    this.kickSynth = new Tone.MembraneSynth({
      pitchDecay: 0.04,
      octaves: 6,
      envelope: { attack: 0.001, decay: 0.22, sustain: 0, release: 0.05 }
    }).connect(this.out)
    this.kickSynth.volume.value = -6
    this.snareSynth = new Tone.NoiseSynth({
      noise: { type: 'white' },
      envelope: { attack: 0.001, decay: 0.14, sustain: 0, release: 0.04 }
    }).connect(this.out)
    this.snareSynth.volume.value = -14
    this.hatSynth = new Tone.NoiseSynth({
      noise: { type: 'white' },
      envelope: { attack: 0.001, decay: 0.03, sustain: 0, release: 0.01 }
    }).connect(this.out)
    this.hatSynth.volume.value = -20
    this.ready = true
  }

  /** Must be called from a user gesture in a browser; Electron allows autoplay. */
  async resume(): Promise<void> {
    if (Tone.getContext().state !== 'running') await Tone.start()
  }

  get now(): number {
    return Tone.now()
  }

  // ---------------- sound settings ----------------
  setVolume(v: number): void {
    if (this.out) this.out.volume.value = v <= 0 ? -Infinity : 20 * Math.log10(v) - 2
  }

  private getOrCreateVoice(id: InstrumentId): Voice | null {
    let v = this.voices.get(id)
    if (!v) {
      const made = INSTRUMENTS.find((i) => i.id === id)?.create?.()
      if (!made) return null
      made.output.connect(this.input)
      v = made.voice
      this.voices.set(id, v)
    }
    return v
  }

  setInstrument(id: InstrumentId): void {
    if (!this.ready) {
      this.instrument = id
      return
    }
    const v = this.getOrCreateVoice(id)
    if (!v) return
    this.voice?.releaseAll(Tone.now())
    this.sounding.clear()
    this.voice = v
    this.instrument = id
  }

  /** Loads any user audio recording (MP3/WAV/Mic) into a pitched 88-key sampler. */
  async setCustomSample(name: string, data: ArrayBuffer): Promise<void> {
    await this.resume()
    const rawCtx = Tone.getContext().rawContext as AudioContext
    const decoded = await rawCtx.decodeAudioData(data.slice(0))
    const sr = decoded.sampleRate
    const ch0 = decoded.getChannelData(0)

    // Trim leading silence so keys respond instantaneously
    let start = 0
    for (let i = 0; i < ch0.length; i++) {
      if (Math.abs(ch0[i]) > 0.015) {
        start = Math.max(0, i - Math.round(sr * 0.005))
        break
      }
    }
    const maxLen = Math.min(ch0.length - start, sr * 4)
    const trimmedLen = Math.max(Math.round(sr * 0.15), maxLen)
    const trimmed = rawCtx.createBuffer(decoded.numberOfChannels, trimmedLen, sr)
    const fadeSamples = Math.min(Math.round(sr * 0.04), trimmedLen)
    for (let c = 0; c < decoded.numberOfChannels; c++) {
      const src = decoded.getChannelData(c)
      const dst = trimmed.getChannelData(c)
      for (let i = 0; i < trimmedLen; i++) {
        const s = start + i < src.length ? src[start + i] : 0
        const fade = i > trimmedLen - fadeSamples ? (trimmedLen - i) / fadeSamples : 1
        dst[i] = s * fade
      }
    }

    const toneBuf = new Tone.ToneAudioBuffer(trimmed)
    const sampler = await new Promise<Tone.Sampler>((resolve) => {
      const s: Tone.Sampler = new Tone.Sampler({
        urls: { C4: toneBuf },
        release: 0.45,
        onload: () => resolve(s)
      })
    })
    sampler.connect(this.input)
    this.voices.set('custom', sampler)
    this.customSampleName = name
    this.voice?.releaseAll(Tone.now())
    this.sounding.clear()
    this.voice = sampler
    this.instrument = 'custom'
  }

  setLayer(id: InstrumentId | 'none', mix = this.layerMix): void {
    this.layerInstrument = id
    this.layerMix = Math.max(0.1, Math.min(1, mix))
    if (!this.ready || id === 'none') {
      this.layerVoice?.releaseAll(Tone.now())
      this.layerVoice = null
      return
    }
    this.layerVoice = this.getOrCreateVoice(id)
  }

  getWaveform(): Float32Array | null {
    if (!this.analyser) return null
    const val = this.analyser.getValue()
    return val instanceof Float32Array ? val : null
  }

  setEffects(fx: Effects): void {
    if (!this.reverb) return
    this.reverb.wet.rampTo(fx.reverb * 0.6, 0.05)
    this.delay.wet.rampTo(fx.delay * 0.5, 0.05)
    this.delay.feedback.rampTo(0.15 + fx.delay * 0.4, 0.05)
    this.delay.delayTime.rampTo(fx.delayTime, 0.05)
    this.filter.frequency.rampTo(600 * Math.pow(2, fx.brightness * 5.1), 0.05)
    if (this.eq) {
      this.eq.low.rampTo(fx.eqLow ?? 0, 0.05)
      this.eq.mid.rampTo(fx.eqMid ?? 0, 0.05)
      this.eq.high.rampTo(fx.eqHigh ?? 0, 0.05)
    }
  }

  setProFx(opts: { masterVol: number; drive: number; chorus: number; phaser: number }): void {
    if (this.out) {
      if (opts.masterVol <= 0.01) {
        this.out.mute = true
      } else {
        this.out.mute = false
        // mult 1.0 -> +6 dB, mult 2.5 -> +14 dB
        const db = 6 + 20 * Math.log10(opts.masterVol)
        this.out.volume.rampTo(Math.min(16, Math.max(-48, db)), 0.05)
      }
    }
    if (this.distortion) this.distortion.distortion = Math.max(0, Math.min(0.9, opts.drive * 0.8))
    if (this.chorusFx) this.chorusFx.wet.rampTo(opts.chorus * 0.7, 0.05)
    if (this.phaserFx) this.phaserFx.wet.rampTo(opts.phaser * 0.7, 0.05)
  }

  getAudioCaptureStream(): MediaStream | null {
    if (!this.limiter) return null
    if (!this.mediaDest) {
      const ctx = Tone.getContext().rawContext as AudioContext
      this.mediaDest = ctx.createMediaStreamDestination()
      this.limiter.connect(this.mediaDest as unknown as Tone.InputNode)
    }
    return this.mediaDest.stream
  }

  triggerDrum(pad: string): void {
    void this.resume()
    const now = Tone.now()
    if (pad === 'Kick' || pad === 'SubDrop') {
      this.kickSynth?.triggerAttackRelease(pad === 'SubDrop' ? 'G0' : 'C1', pad === 'SubDrop' ? '4n' : '8n', now, 0.95)
    } else if (pad === 'Snare' || pad === 'Clap' || pad === 'Rim') {
      this.snareSynth?.triggerAttackRelease(pad === 'Rim' ? '32n' : '16n', now, 0.85)
    } else if (pad === 'HatClosed' || pad === 'HatOpen' || pad === 'Crash' || pad === 'Ride' || pad === 'Shaker') {
      this.hatSynth?.triggerAttackRelease(pad === 'HatClosed' || pad === 'Shaker' ? '32n' : '8n', now, 0.65)
    } else {
      const note = pad === 'TomLow' ? 'G2' : pad === 'TomMid' ? 'C3' : pad === 'TomHigh' ? 'F3' : 'C4'
      this.kickSynth?.triggerAttackRelease(note, '16n', now, 0.8)
    }
  }

  // ---------------- live ----------------
  onLive(fn: Listener): () => void {
    this.liveListeners.add(fn)
    return () => this.liveListeners.delete(fn)
  }
  private emit(m: number, on: boolean): void {
    for (const fn of this.liveListeners) fn(m, on)
  }

  noteOn(m: number, velocity = 0.8): void {
    if (!this.voice || m < 21 || m > 108) return
    void this.resume()
    if (this.arpOn && !this.learn) {
      this.held.add(m)
      if (this.held.size === 1) this.startArp()
      this.emit(m, true)
      return
    }
    this.triggerSingleOn(m, velocity)
    if (!this.learn && this.harmonize !== 'off') {
      const extras =
        this.harmonize === 'octave'
          ? [m + 12]
          : this.harmonize === 'fifth'
            ? [m + 7]
            : [m + 4, m + 7]
      const valid = extras.filter((x) => x <= 108)
      this.harmChildren.set(m, valid)
      for (const x of valid) this.triggerSingleOn(x, velocity * 0.72)
    }
    if (this.learn && this.playing) this.checkInput(m)
    if (this.arcade && this.playing) this.checkArcadeInput(m)
  }

  private triggerSingleOn(m: number, velocity: number): void {
    if (!this.voice || m < 21 || m > 108) return
    if (this.sounding.has(m)) this.release(m)
    this.held.add(m)
    this.sounding.add(m)
    this.voice.triggerAttack(this.pitch(m) as never, Tone.now(), velocity)
    if (this.layerVoice && this.layerInstrument !== 'none' && this.layerInstrument !== this.instrument) {
      this.layerVoice.triggerAttack(this.pitch(m) as never, Tone.now(), velocity * this.layerMix)
    }
    if (this.recording) this.recOpen.set(m, { t: wall() - this.recStart, v: velocity })
    if (this.loopRec) this.loopOpen.set(m, { t: wall() - this.loopStart, v: velocity })
    this.emit(m, true)
  }

  noteOff(m: number): void {
    if (!this.held.delete(m)) return
    if (this.arpOn && !this.learn) {
      this.emit(m, false)
      if (this.held.size === 0) this.stopArp()
      return
    }
    if (!this.sustain) this.release(m)
    const extras = this.harmChildren.get(m)
    if (extras) {
      this.harmChildren.delete(m)
      for (const x of extras) {
        this.held.delete(x)
        if (!this.sustain) this.release(x)
      }
    }
  }

  private release(m: number): void {
    if (!this.sounding.delete(m)) return
    const t = Tone.now()
    this.voice?.triggerRelease(this.pitch(m) as never, t)
    if (this.layerVoice && this.layerInstrument !== 'none' && this.layerInstrument !== this.instrument) {
      this.layerVoice.triggerRelease(this.pitch(m) as never, t)
    }
    const open = this.recOpen.get(m)
    if (this.recording && open) {
      const end = wall() - this.recStart
      this.recNotes.push({ midi: m, time: open.t, duration: Math.max(0.05, end - open.t), velocity: open.v, track: 0 })
      this.recOpen.delete(m)
    }
    const lopen = this.loopOpen.get(m)
    if (this.loopRec && lopen) {
      const end = wall() - this.loopStart
      this.loopEvents.push({ midi: m, offset: lopen.t, dur: Math.max(0.06, end - lopen.t), vel: lopen.v })
      this.loopOpen.delete(m)
    }
    this.emit(m, false)
  }

  setSustain(on: boolean): void {
    this.sustain = on
    if (!on) for (const m of [...this.sounding]) if (!this.held.has(m)) this.release(m)
  }
  get sustainOn(): boolean {
    return this.sustain
  }

  get activeNotes(): number[] {
    return [...this.sounding]
  }

  setMetronome(on: boolean, bpm = this.bpm, groove = this.groove): void {
    this.metronome = on
    this.bpm = Math.max(40, Math.min(220, bpm))
    this.groove = groove
    if (this.metroTimer !== null) {
      clearInterval(this.metroTimer)
      this.metroTimer = null
    }
    if (!on) {
      this.metroStep = 0
      return
    }
    void this.resume()
    const tick = (): void => {
      const s = this.metroStep % 8
      this.metroStep++
      const now = Tone.now()
      if (this.ready) {
        if (this.groove === 'click') {
          if (s % 2 === 0 && this.metroSynth) {
            const b = s / 2
            this.metroSynth.triggerAttackRelease(b === 0 ? 'C6' : 'G5', 0.03, now, b === 0 ? 0.75 : 0.35)
          }
        } else if (this.groove === 'pop') {
          if (s === 0 || s === 4) this.kickSynth?.triggerAttackRelease('C1', '8n', now, 0.9)
          if (s === 2 || s === 6) this.snareSynth?.triggerAttackRelease('16n', now, 0.65)
          this.hatSynth?.triggerAttackRelease('32n', now, s % 2 === 0 ? 0.45 : 0.22)
        } else if (this.groove === 'ballad') {
          if (s === 0 || s === 3) this.kickSynth?.triggerAttackRelease('C1', '8n', now, 0.75)
          if (s === 4) this.snareSynth?.triggerAttackRelease('16n', now, 0.45)
          if (s % 2 === 0) this.hatSynth?.triggerAttackRelease('32n', now, 0.3)
        } else if (this.groove === 'bossa') {
          if (s === 0 || s === 3 || s === 4 || s === 7) this.kickSynth?.triggerAttackRelease('C1', '8n', now, 0.7)
          if (s === 1 || s === 4 || s === 6) this.snareSynth?.triggerAttackRelease('32n', now, 0.35)
          this.hatSynth?.triggerAttackRelease('32n', now, 0.28)
        }
      }
      if (s % 2 === 0) this.onBeat?.(s / 2)
    }
    tick()
    this.metroTimer = window.setInterval(tick, (60 / this.bpm / 2) * 1000)
  }

  setBpm(bpm: number): void {
    this.bpm = Math.max(40, Math.min(220, bpm))
    if (this.metronome) this.setMetronome(true, this.bpm, this.groove)
    if (this.arpOn && this.held.size > 0) this.startArp()
  }

  setGroove(groove: GrooveId): void {
    this.groove = groove
    if (this.metronome) this.setMetronome(true, this.bpm, groove)
  }

  setArp(on: boolean, mode = this.arpMode): void {
    this.arpOn = on
    this.arpMode = mode
    if (!on) this.stopArp()
    else if (this.held.size > 0) this.startArp()
  }

  private startArp(): void {
    this.stopArp()
    this.arpIdx = 0
    this.arpDir = 1
    const stepMs = (60 / this.bpm / 2) * 1000
    const step = (): void => {
      if (!this.arpOn || this.held.size === 0 || !this.voice) return
      const notes = [...this.held].sort((a, b) => a - b)
      if (!notes.length) return
      let m: number
      if (this.arpMode === 'down') {
        m = notes[notes.length - 1 - (this.arpIdx % notes.length)]
        this.arpIdx++
      } else if (this.arpMode === 'updown' && notes.length > 1) {
        const idx = Math.max(0, Math.min(notes.length - 1, this.arpIdx))
        m = notes[idx]
        this.arpIdx += this.arpDir
        if (this.arpIdx >= notes.length - 1) this.arpDir = -1
        else if (this.arpIdx <= 0) this.arpDir = 1
      } else {
        m = notes[this.arpIdx % notes.length]
        this.arpIdx++
      }
      const dur = Math.max(0.08, (60 / this.bpm / 2) * 0.85)
      this.voice.triggerAttackRelease(toNoteName(m), dur, Tone.now(), 0.75)
      if (this.layerVoice && this.layerInstrument !== 'none' && this.layerInstrument !== this.instrument) {
        this.layerVoice.triggerAttackRelease(toNoteName(m), dur, Tone.now(), 0.75 * this.layerMix)
      }
    }
    step()
    this.arpTimer = window.setInterval(step, stepMs)
  }

  private stopArp(): void {
    if (this.arpTimer !== null) {
      clearInterval(this.arpTimer)
      this.arpTimer = null
    }
  }

  // ---------------- live overdub looper ----------------
  toggleLiveLoop(): void {
    if (!this.loopRec && !this.loopPlaying) {
      this.loopEvents = []
      this.loopOpen.clear()
      this.loopStart = wall()
      this.loopRec = true
      this.loopPlaying = false
      this.onLoopState?.()
      return
    }
    if (this.loopRec) {
      const end = wall() - this.loopStart
      for (const [m, o] of this.loopOpen) {
        this.loopEvents.push({ midi: m, offset: o.t, dur: Math.max(0.06, end - o.t), vel: o.v })
      }
      this.loopOpen.clear()
      this.loopRec = false
      this.loopLen = Math.max(0.6, end)
      if (!this.loopEvents.length) {
        this.loopPlaying = false
        this.onLoopState?.()
        return
      }
      this.startLiveLoopPlayback()
      return
    }
    this.clearLiveLoop()
  }

  private startLiveLoopPlayback(): void {
    if (this.loopTimer !== null) clearInterval(this.loopTimer)
    this.loopPlaying = true
    const runCycle = (): void => {
      if (!this.loopPlaying || !this.voice) return
      const now = Tone.now()
      for (const ev of this.loopEvents) {
        this.voice.triggerAttackRelease(toNoteName(ev.midi), ev.dur, now + ev.offset, ev.vel * 0.72)
      }
    }
    runCycle()
    this.loopTimer = window.setInterval(runCycle, this.loopLen * 1000)
    this.onLoopState?.()
  }

  clearLiveLoop(): void {
    this.loopRec = false
    this.loopPlaying = false
    this.loopEvents = []
    this.loopOpen.clear()
    if (this.loopTimer !== null) {
      clearInterval(this.loopTimer)
      this.loopTimer = null
    }
    this.onLoopState?.()
  }

  allLiveOff(): void {
    this.held.clear()
    this.sustain = false
    for (const m of [...this.sounding]) this.release(m)
  }

  // ---------------- recording ----------------
  startRecording(): void {
    this.recording = true
    this.recStart = wall()
    this.recOpen.clear()
    this.recNotes = []
  }

  stopRecording(): Song | null {
    if (!this.recording) return null
    const end = wall() - this.recStart
    for (const [m, o] of this.recOpen) {
      this.recNotes.push({ midi: m, time: o.t, duration: Math.max(0.05, end - o.t), velocity: o.v, track: 0 })
    }
    this.recording = false
    this.recOpen.clear()
    if (!this.recNotes.length) return null
    const first = Math.min(...this.recNotes.map((n) => n.time))
    const notes = this.recNotes.map((n) => ({ ...n, time: n.time - first + 0.5 }))
    const d = new Date()
    const name = `הקלטה ${d.getHours()}:${String(d.getMinutes()).padStart(2, '0')}`
    return makeSong(name, notes, ['ההקלטה שלי'])
  }

  get recordingTime(): number {
    return this.recording ? wall() - this.recStart : 0
  }

  // ---------------- song playback ----------------
  load(song: Song | null): void {
    this.stop()
    this.song = song
    this.muted.clear()
    this.offset = 0
    this.next = 0
    this.setLearn(false)
    this.setArcade(false)
  }

  /** Current position in song seconds (holds still while the teacher waits). */
  get time(): number {
    if (!this.playing || this.waiting) return this.offset
    const t = this.offset + (Tone.now() - this.anchor) * this.speed
    if (this.learn && this.gi < this.groups.length) return Math.min(t, this.groups[this.gi].time)
    return t
  }

  play(): void {
    if (!this.song || this.playing || !this.voice) return
    void this.resume()
    if (this.offset >= this.song.duration) this.seek(0)
    if (this.learn && this.gi >= this.groups.length) this.seek(0)
    this.anchor = Tone.now() + 0.05
    this.playing = true
    this.waiting = false
    this.seekIndex(this.offset)
    if (this.learn && this.offset === 0) this.stats = { hit: 0, wrong: 0, best: 0, start: wall() }
    if (this.arcade && this.offset === 0) this.resetArcadeRun()
    this.timer = window.setInterval(() => this.schedule(), 20)
    this.schedule()
  }

  pause(): void {
    if (!this.playing) return
    this.offset = this.time
    this.playing = false
    this.waiting = false
    if (this.timer !== null) clearInterval(this.timer)
    this.timer = null
    this.voice?.releaseAll(Tone.now())
    this.sounding.clear()
  }

  stop(): void {
    this.pause()
    this.offset = 0
    this.next = 0
    this.gi = 0
    this.hits.clear()
    this.streak = 0
  }

  seek(t: number): void {
    const was = this.playing
    if (was) this.pause()
    this.offset = Math.max(0, Math.min(t, this.song?.duration ?? 0))
    this.seekIndex(this.offset)
    if (was) this.play()
  }

  setSpeed(s: number): void {
    if (this.playing && !this.waiting) {
      this.offset = this.time
      this.anchor = Tone.now()
    }
    this.speed = s
  }

  private seekIndex(t: number): void {
    const notes = this.song?.notes ?? []
    let i = 0
    while (i < notes.length && notes[i].time < t - 0.001) i++
    this.next = i
    let g = 0
    while (g < this.groups.length && this.groups[g].time < t - 0.001) g++
    this.gi = g
    this.hits.clear()
    let a = 0
    for (let k = 0; k < this.arcadeTargets.length; k++) {
      const passed = this.arcadeTargets[k].time < t - 0.34 * this.speed
      this.arcadeTargets[k].judged = passed
      if (passed) a = k + 1
    }
    this.arcadeNextMiss = a
  }

  private schedule(): void {
    const song = this.song
    if (!song || !this.playing || !this.voice) return
    const now = Tone.now()
    const t = this.time

    // teacher: stop the clock at the next note the user has to play
    if (this.learn && !this.waiting && this.gi < this.groups.length && t >= this.groups[this.gi].time) {
      this.offset = this.groups[this.gi].time
      this.waiting = true
      const g = this.groups[this.gi]
      this.onTeach?.({ type: 'wait', notes: g.notes, index: this.gi, total: this.groups.length })
    }

    let limit = this.time + 0.12 * this.speed
    if (this.learn && this.gi < this.groups.length) limit = Math.min(limit, this.groups[this.gi].time)
    while (this.next < song.notes.length && song.notes[this.next].time < limit) {
      const n = song.notes[this.next++]
      if (this.muted.has(n.track)) continue
      if ((this.learn || this.arcade) && this.practice.has(n.track)) continue // the user plays these
      let at = this.anchor + (n.time - this.offset) / this.speed
      if (this.waiting) at = now
      if (at < now - 0.05) continue
      at = Math.max(at, now)
      this.voice.triggerAttackRelease(this.pitch(n.midi) as never, n.duration / this.speed, at, n.velocity)
    }

    // arcade: detect missed notes that passed the hit window
    if (this.arcade) {
      const missLimit = t - 0.34 * this.speed
      while (this.arcadeNextMiss < this.arcadeTargets.length) {
        const target = this.arcadeTargets[this.arcadeNextMiss]
        if (target.time >= missLimit) break
        this.arcadeNextMiss++
        if (!target.judged) {
          target.judged = true
          this.arcadeState.miss++
          this.arcadeState.combo = 0
          this.onArcade?.({ type: 'judge', midi: target.midi, rating: 'miss', points: 0, stats: this.arcadeStats() })
        }
      }
    }

    if (this.loop && !this.learn && this.loopA !== null && this.loopB !== null && this.loopB > this.loopA + 0.2 && this.time >= this.loopB) {
      this.seek(this.loopA)
      return
    }

    if (this.time > song.duration + 0.6 && (!this.learn || this.gi >= this.groups.length)) {
      if (this.loop && !this.learn) {
        this.seek(this.loopA ?? 0)
        return
      }
      const wasLearn = this.learn
      const wasArcade = this.arcade
      this.stop()
      if (wasLearn) this.onTeach?.({ type: 'done', stats: this.lessonStats() })
      if (wasArcade) this.onArcade?.({ type: 'done', stats: this.arcadeStats() })
      this.onSongEnd?.()
    }
  }

  // ---------------- teacher ----------------
  /** Turns the wait-for-the-player mode on, with the given tracks played by the user. */
  setLearn(on: boolean, tracks: number[] = []): void {
    this.learn = on
    this.practice = new Set(on ? tracks : [])
    this.groups = []
    this.waiting = false
    this.streak = 0
    if (on && this.song) {
      const notes = this.song.notes.filter((n) => this.practice.has(n.track))
      for (const n of notes) {
        const last = this.groups[this.groups.length - 1]
        if (last && n.time - last.time < 0.045) {
          if (!last.notes.includes(n.midi)) last.notes.push(n.midi)
        } else this.groups.push({ time: n.time, notes: [n.midi] })
      }
    }
    this.seekIndex(this.offset)
  }

  /** The notes the user must play next (for highlighting the keys). */
  get expected(): number[] {
    if (!this.learn || this.gi >= this.groups.length) return []
    const g = this.groups[this.gi]
    return this.waiting || g.time - this.time < 1.2 ? g.notes : []
  }

  get lessonProgress(): { index: number; total: number } {
    return { index: this.gi, total: this.groups.length }
  }

  private checkInput(m: number): void {
    const g = this.groups[this.gi]
    if (!g) return
    const close = this.waiting || g.time - this.time < 0.3 * this.speed
    if (g.notes.includes(m) && close) {
      this.hits.add(m)
      if (g.notes.every((n) => this.hits.has(n))) {
        this.stats.hit += g.notes.length
        this.streak++
        this.stats.best = Math.max(this.stats.best, this.streak)
        this.gi++
        this.hits.clear()
        if (this.waiting) {
          this.waiting = false
          this.anchor = Tone.now()
        }
        this.onTeach?.({ type: 'hit', streak: this.streak, index: this.gi, total: this.groups.length })
      }
    } else if (this.waiting) {
      this.stats.wrong++
      this.streak = 0
      this.onTeach?.({ type: 'wrong', midi: m, expected: g.notes })
    }
  }

  private lessonStats(): LessonStats {
    const { hit, wrong, best, start } = this.stats
    return {
      notes: hit,
      wrong,
      accuracy: hit + wrong ? Math.round((hit / (hit + wrong)) * 100) : 100,
      seconds: Math.round(wall() - start),
      bestStreak: best
    }
  }

  // ---------------- arcade (rhythm mode) ----------------
  setArcade(on: boolean, tracks: number[] = []): void {
    this.arcade = on
    if (on) {
      this.learn = false
      this.waiting = false
      this.practice = new Set(tracks)
      this.arcadeTargets = this.song
        ? this.song.notes.filter((n) => this.practice.has(n.track)).map((n) => ({ midi: n.midi, time: n.time, judged: false }))
        : []
      this.resetArcadeRun()
    } else {
      this.arcadeTargets = []
      if (!this.learn) this.practice = new Set()
    }
    this.seekIndex(this.offset)
  }

  private resetArcadeRun(): void {
    this.arcadeState = { score: 0, combo: 0, bestCombo: 0, perfect: 0, good: 0, ok: 0, miss: 0 }
    this.arcadeNextMiss = 0
    for (const t of this.arcadeTargets) t.judged = false
  }

  private arcadeMultiplier(combo: number): number {
    return combo >= 24 ? 4 : combo >= 16 ? 3 : combo >= 8 ? 2 : 1
  }

  arcadeStats(): ArcadeStats {
    const { score, combo, bestCombo, perfect, good, ok, miss } = this.arcadeState
    const total = perfect + good + ok + miss
    const weighted = perfect + good * 0.75 + ok * 0.45
    return {
      score,
      combo,
      bestCombo,
      multiplier: this.arcadeMultiplier(combo),
      perfect,
      good,
      ok,
      miss,
      accuracy: total ? Math.round((weighted / total) * 100) : 100
    }
  }

  private checkArcadeInput(m: number): void {
    const t = this.time
    const windowSec = 0.34 * this.speed
    let bestIdx = -1
    let bestDelta = Infinity

    for (let i = this.arcadeNextMiss; i < this.arcadeTargets.length; i++) {
      const target = this.arcadeTargets[i]
      if (target.time > t + windowSec) break
      if (target.judged || target.midi !== m) continue
      const delta = Math.abs(target.time - t)
      if (delta <= windowSec && delta < bestDelta) {
        bestDelta = delta
        bestIdx = i
      }
    }

    if (bestIdx >= 0) {
      this.arcadeTargets[bestIdx].judged = true
      const norm = bestDelta / this.speed
      const rating: HitRating = norm <= 0.11 ? 'perfect' : norm <= 0.22 ? 'good' : 'ok'
      this.arcadeState.combo++
      this.arcadeState.bestCombo = Math.max(this.arcadeState.bestCombo, this.arcadeState.combo)
      this.arcadeState[rating]++
      const mult = this.arcadeMultiplier(this.arcadeState.combo)
      const base = rating === 'perfect' ? 100 : rating === 'good' ? 60 : 25
      const points = base * mult
      this.arcadeState.score += points
      this.onArcade?.({ type: 'judge', midi: m, rating, points, stats: this.arcadeStats() })
    } else {
      this.arcadeState.miss++
      this.arcadeState.combo = 0
      this.onArcade?.({ type: 'judge', midi: m, rating: 'miss', points: 0, stats: this.arcadeStats() })
    }
  }
}

export const engine = new Engine()
