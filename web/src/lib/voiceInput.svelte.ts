import { api } from '$lib/api';
import { MAX_AUDIO_BYTES, pickAudioType } from '$lib/voice';

export type VoiceState = 'idle' | 'recording' | 'transcribing' | 'failed';

export function createVoiceInput(options: {
  insert: (spoken: string) => void;
  onError: (message: string) => void;
}) {
  let state = $state<VoiceState>('idle');
  let error = $state('');
  let audio = $state<Blob | null>(null);
  let elapsed = $state(0);
  let busy = $state(false);
  let recorder: MediaRecorder | null = null;
  let stream: MediaStream | null = null;
  let chunks: Blob[] = [];
  let generation = 0;

  const recording = $derived(state === 'recording');
  const clock = $derived(`${Math.floor(elapsed / 60)}:${String(elapsed % 60).padStart(2, '0')}`);

  $effect(() => {
    if (!recording) return;
    let lock: WakeLockSentinel | null = null;
    const request = async () => {
      try {
        lock = (await navigator.wakeLock?.request('screen')) ?? null;
      } catch {
        lock = null;
      }
    };
    const onVisible = () => {
      if (document.visibilityState === 'visible' && !lock) void request();
    };
    void request();
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      document.removeEventListener('visibilitychange', onVisible);
      void lock?.release().catch(() => {});
    };
  });

  $effect(() => {
    if (state !== 'recording') return;
    elapsed = 0;
    const timer = setInterval(() => (elapsed += 1), 1000);
    return () => clearInterval(timer);
  });

  function releaseMic() {
    stream?.getTracks().forEach((track) => track.stop());
    stream = null;
  }

  function discard() {
    generation += 1;
    busy = false;
    audio = null;
    error = '';
  }

  function cancel() {
    generation += 1;
    busy = false;
    audio = null;
    error = '';
    if (recorder?.state === 'recording') {
      recorder.onstop = null;
      recorder.stop();
    }
    state = 'idle';
    releaseMic();
  }

  async function transcribe(blob: Blob) {
    const mine = ++generation;
    state = 'transcribing';
    error = '';
    busy = true;
    try {
      const { text: spoken } = await api.transcribe(blob);
      if (mine !== generation) return;
      if (!spoken) throw new Error('No speech was recognized.');
      options.insert(spoken);
      audio = null;
      state = 'idle';
    } catch (cause) {
      if (mine !== generation) return;
      audio = blob;
      error = cause instanceof Error ? cause.message : String(cause);
      state = 'failed';
    } finally {
      if (mine === generation) busy = false;
    }
  }

  async function finish(mimeType: string) {
    state = 'idle';
    releaseMic();
    const blob = new Blob(chunks, { type: mimeType || 'audio/webm' });
    chunks = [];
    if (blob.size > MAX_AUDIO_BYTES) {
      options.onError('Recording is over 25 MB. Record a shorter note.');
      return;
    }
    await transcribe(blob);
  }

  async function toggle() {
    if (recording) {
      recorder?.stop();
      return;
    }
    if (state === 'transcribing') return;
    discard();
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const type = pickAudioType((candidate) => MediaRecorder.isTypeSupported(candidate));
      const current = new MediaRecorder(stream, type ? { mimeType: type } : undefined);
      chunks = [];
      current.ondataavailable = (event) => {
        if (event.data.size) chunks.push(event.data);
      };
      current.onstop = () => void finish(current.mimeType);
      current.start();
      recorder = current;
      state = 'recording';
    } catch (cause) {
      releaseMic();
      options.onError(cause instanceof Error ? cause.message : String(cause));
    }
  }

  return {
    get state() { return state; },
    get error() { return error; },
    get audio() { return audio; },
    get busy() { return busy; },
    get recording() { return recording; },
    get clock() { return clock; },
    toggle,
    retry() { if (audio) return transcribe(audio); },
    discard,
    cancel
  };
}
