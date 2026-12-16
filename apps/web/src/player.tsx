import { createContext } from 'preact';
import { useCallback, useContext, useEffect, useMemo, useRef, useState } from 'preact/hooks';
import type { ComponentChildren } from 'preact';
import { apiGet, apiSend, streamUrl } from './api';
import type { PlaybackEventName, PlayerSnapshot, RepeatMode, Track } from './types';

interface PlayerValue {
  queue: Track[];
  index: number;
  currentTrack: Track | null;
  playing: boolean;
  currentTime: number;
  duration: number;
  volume: number;
  shuffle: boolean;
  repeat: RepeatMode;
  audioError: string | null;
  queueOpen: boolean;
  queueNotice: { id: number; track: Track } | null;
  playTracks: (tracks: Track[], startIndex?: number) => void;
  addToQueue: (track: Track) => void;
  dismissQueueNotice: () => void;
  togglePlay: () => void;
  playIndex: (index: number) => void;
  next: () => void;
  previous: () => void;
  seek: (seconds: number) => void;
  setVolume: (volume: number) => void;
  toggleShuffle: () => void;
  cycleRepeat: () => void;
  setQueueOpen: (open: boolean) => void;
}

const PlayerContext = createContext<PlayerValue | null>(null);

function clampIndex(index: number, length: number): number {
  if (length <= 0) return 0;
  return Math.min(Math.max(0, index), length - 1);
}

export function PlayerProvider({ children }: { children: ComponentChildren }) {
  const audioRef = useRef<HTMLAudioElement>(null);
  const [queue, setQueue] = useState<Track[]>([]);
  const [index, setIndex] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [volume, setVolumeState] = useState(0.85);
  const [shuffle, setShuffle] = useState(false);
  const [repeat, setRepeat] = useState<RepeatMode>('off');
  const [audioError, setAudioError] = useState<string | null>(null);
  const [queueOpen, setQueueOpen] = useState(false);
  const [queueNotice, setQueueNotice] = useState<{ id: number; track: Track } | null>(null);
  const noticeIdRef = useRef(0);

  const currentTrack = queue[index] ?? null;

  const stateRef = useRef({ queue, index, volume, shuffle, repeat });
  stateRef.current = { queue, index, volume, shuffle, repeat };
  const currentTrackRef = useRef<Track | null>(currentTrack);
  currentTrackRef.current = currentTrack;
  const shouldAutoplayRef = useRef(false);
  const initialPositionRef = useRef(0);
  const playReportedRef = useRef<string | null>(null);
  const loadedRef = useRef(false);

  const persist = useCallback((overrides: Partial<PlayerSnapshot> = {}) => {
    const current = stateRef.current;
    const audio = audioRef.current;
    const snapshot: PlayerSnapshot = {
      queue: current.queue,
      index: current.index,
      position: audio?.currentTime ?? 0,
      volume: current.volume,
      shuffle: current.shuffle,
      repeat: current.repeat,
      ...overrides,
    };
    void apiSend('PUT', '/api/playback/state', snapshot).catch(() => undefined);
  }, []);

  const reportEvent = useCallback((event: PlaybackEventName, track: Track | null, position: number) => {
    if (!track) return;
    void apiSend('POST', '/api/playback/events', { event, track, position }).catch(() => undefined);
  }, []);

  // Restore the last queue and position once.
  useEffect(() => {
    let active = true;
    apiGet<PlayerSnapshot>('/api/playback/state')
      .then((snapshot) => {
        if (!active) return;
        const restoredQueue = Array.isArray(snapshot.queue) ? snapshot.queue : [];
        const restoredIndex = clampIndex(snapshot.index ?? 0, restoredQueue.length);
        setQueue(restoredQueue);
        setIndex(restoredIndex);
        setVolumeState(Math.min(1, Math.max(0, snapshot.volume ?? 0.85)));
        setShuffle(Boolean(snapshot.shuffle));
        setRepeat(snapshot.repeat === 'all' || snapshot.repeat === 'one' ? snapshot.repeat : 'off');
        if (restoredQueue.length > 0) {
          initialPositionRef.current = Math.max(0, snapshot.position ?? 0);
        }
        loadedRef.current = true;
      })
      .catch(() => {
        loadedRef.current = true;
      });
    return () => {
      active = false;
    };
  }, []);

  // Apply saved volume to the audio element.
  useEffect(() => {
    if (audioRef.current) audioRef.current.volume = volume;
  }, [volume]);

  // Load the current track into the audio element whenever its identity changes.
  useEffect(() => {
    const audio = audioRef.current;
    if (!audio || !loadedRef.current) return;
    if (!currentTrack) {
      audio.pause();
      audio.removeAttribute('src');
      delete audio.dataset.trackId;
      setPlaying(false);
      return;
    }
    if (audio.dataset.trackId === currentTrack.id) return;
    audio.dataset.trackId = currentTrack.id;
    audio.src = streamUrl(currentTrack.id);
    audio.load();
    setCurrentTime(0);
    setDuration(currentTrack.duration ?? 0);
    setAudioError(null);
    playReportedRef.current = null;
    if (shouldAutoplayRef.current) {
      shouldAutoplayRef.current = false;
      void audio.play().catch(() => {
        setPlaying(false);
        setAudioError('This track could not be played.');
      });
    }
  }, [currentTrack?.id]);

  // Keep the current position saved while music is playing.
  useEffect(() => {
    const timer = window.setInterval(() => {
      const audio = audioRef.current;
      if (audio && !audio.paused) persist();
    }, 5000);
    return () => {
      window.clearInterval(timer);
      persist();
    };
  }, [persist]);

  const playTracks = useCallback(
    (tracks: Track[], startIndex = 0) => {
      if (tracks.length === 0) return;
      const nextIndex = clampIndex(startIndex, tracks.length);
      const track = tracks[nextIndex];
      const audio = audioRef.current;
      const sameTrack = currentTrackRef.current?.id === track.id && stateRef.current.queue.length > 0;
      initialPositionRef.current = 0;
      setQueue(tracks);
      setIndex(nextIndex);
      setQueueOpen(false);
      if (sameTrack && audio) {
        if (audio.paused) {
          void audio.play().catch(() => {
            setAudioError('This track could not be played.');
          });
        }
      } else {
        shouldAutoplayRef.current = true;
      }
      persist({ queue: tracks, index: nextIndex, position: 0 });
    },
    [persist],
  );

  const addToQueue = useCallback(
    (track: Track) => {
      const state = stateRef.current;
      const startingFresh = state.queue.length === 0;
      const nextQueue = [...state.queue, track];
      const nextIndex = startingFresh ? 0 : state.index;
      stateRef.current = { ...state, queue: nextQueue, index: nextIndex };
      noticeIdRef.current += 1;
      setQueueNotice({ id: noticeIdRef.current, track });
      if (startingFresh) {
        initialPositionRef.current = 0;
        shouldAutoplayRef.current = true;
        setQueue(nextQueue);
        setIndex(0);
        persist({ queue: nextQueue, index: 0, position: 0 });
      } else {
        setQueue(nextQueue);
        persist({ queue: nextQueue });
      }
    },
    [persist],
  );

  const dismissQueueNotice = useCallback(() => {
    setQueueNotice(null);
  }, []);

  const togglePlay = useCallback(() => {
    const audio = audioRef.current;
    const track = currentTrackRef.current;
    if (!audio || !track) return;
    if (audio.paused) {
      void audio.play().catch(() => {
        setAudioError('This track could not be played.');
      });
    } else {
      audio.pause();
    }
  }, []);

  const goToIndex = useCallback(
    (nextIndex: number, autoplay = true) => {
      const state = stateRef.current;
      if (state.queue.length === 0) return;
      const target = clampIndex(nextIndex, state.queue.length);
      initialPositionRef.current = 0;
      shouldAutoplayRef.current = autoplay;
      setIndex(target);
      setCurrentTime(0);
      persist({ index: target, position: 0 });
    },
    [persist],
  );

  const advance = useCallback(
    (automatic = false) => {
      const state = stateRef.current;
      const length = state.queue.length;
      if (length === 0) return;
      if (state.shuffle && length > 1) {
        let nextIndex = state.index;
        while (nextIndex === state.index) nextIndex = Math.floor(Math.random() * length);
        goToIndex(nextIndex, true);
        return;
      }
      if (state.index + 1 < length) {
        goToIndex(state.index + 1, true);
      } else if (state.repeat === 'all') {
        goToIndex(0, true);
      } else if (!automatic) {
        goToIndex(0, true);
      } else {
        const audio = audioRef.current;
        if (audio) audio.pause();
        setPlaying(false);
        persist({ position: 0 });
      }
    },
    [goToIndex, persist],
  );

  const next = useCallback(() => {
    const audio = audioRef.current;
    const track = currentTrackRef.current;
    const position = audio?.currentTime ?? 0;
    if (track && audio && !audio.paused && position > 0 && position < Math.max(1, (audio.duration || track.duration || 0) * 0.5)) {
      reportEvent('skip', track, position);
    }
    advance(false);
  }, [advance, reportEvent]);

  const previous = useCallback(() => {
    const audio = audioRef.current;
    const state = stateRef.current;
    if (!audio) return;
    if (audio.currentTime > 3) {
      audio.currentTime = 0;
      setCurrentTime(0);
      return;
    }
    if (state.index > 0) {
      goToIndex(state.index - 1, true);
    } else if (state.repeat === 'all') {
      goToIndex(state.queue.length - 1, true);
    } else {
      audio.currentTime = 0;
      setCurrentTime(0);
    }
  }, [goToIndex]);

  const playIndex = useCallback(
    (target: number) => {
      goToIndex(target, true);
      setQueueOpen(false);
    },
    [goToIndex],
  );

  const seek = useCallback(
    (seconds: number) => {
      const audio = audioRef.current;
      if (!audio) return;
      const bounded = Math.max(0, Math.min(seconds, Number.isFinite(audio.duration) ? audio.duration : seconds));
      audio.currentTime = bounded;
      setCurrentTime(bounded);
      persist({ position: bounded });
    },
    [persist],
  );

  const setVolume = useCallback(
    (value: number) => {
      const nextVolume = Math.min(1, Math.max(0, value));
      setVolumeState(nextVolume);
      if (audioRef.current) audioRef.current.volume = nextVolume;
      persist({ volume: nextVolume });
    },
    [persist],
  );

  const toggleShuffle = useCallback(() => {
    const nextValue = !stateRef.current.shuffle;
    setShuffle(nextValue);
    persist({ shuffle: nextValue });
  }, [persist]);

  const cycleRepeat = useCallback(() => {
    const current = stateRef.current.repeat;
    const nextMode: RepeatMode = current === 'off' ? 'all' : current === 'all' ? 'one' : 'off';
    setRepeat(nextMode);
    persist({ repeat: nextMode });
  }, [persist]);

  const handleLoadedMetadata = () => {
    const audio = audioRef.current;
    if (!audio) return;
    const total = Number.isFinite(audio.duration) ? audio.duration : currentTrack?.duration ?? 0;
    setDuration(total);
    if (initialPositionRef.current > 0) {
      const target = Math.min(initialPositionRef.current, Math.max(0, total - 0.75));
      if (target > 0 && Number.isFinite(target)) audio.currentTime = target;
      initialPositionRef.current = 0;
      setCurrentTime(target > 0 ? target : 0);
    }
  };

  const handleEnded = () => {
    const track = currentTrackRef.current;
    const audio = audioRef.current;
    reportEvent('complete', track, audio?.duration ?? track?.duration ?? 0);
    playReportedRef.current = null;
    if (stateRef.current.repeat === 'one') {
      if (audio) {
        audio.currentTime = 0;
        setCurrentTime(0);
        void audio.play().catch(() => setPlaying(false));
      }
      return;
    }
    advance(true);
  };

  const value = useMemo<PlayerValue>(
    () => ({
      queue,
      index,
      currentTrack,
      playing,
      currentTime,
      duration,
      volume,
      shuffle,
      repeat,
      audioError,
      queueOpen,
      queueNotice,
      playTracks,
      addToQueue,
      dismissQueueNotice,
      togglePlay,
      playIndex,
      next,
      previous,
      seek,
      setVolume,
      toggleShuffle,
      cycleRepeat,
      setQueueOpen,
    }),
    [
      queue,
      index,
      currentTrack,
      playing,
      currentTime,
      duration,
      volume,
      shuffle,
      repeat,
      audioError,
      queueOpen,
      queueNotice,
      playTracks,
      addToQueue,
      dismissQueueNotice,
      togglePlay,
      playIndex,
      next,
      previous,
      seek,
      setVolume,
      toggleShuffle,
      cycleRepeat,
    ],
  );

  return (
    <PlayerContext.Provider value={value}>
      <audio
        ref={audioRef}
        preload="auto"
        onTimeUpdate={(event) => setCurrentTime((event.currentTarget as HTMLAudioElement).currentTime)}
        onLoadedMetadata={handleLoadedMetadata}
        onDurationChange={(event) => {
          const nextDuration = (event.currentTarget as HTMLAudioElement).duration;
          if (Number.isFinite(nextDuration)) setDuration(nextDuration);
        }}
        onPlay={() => {
          setPlaying(true);
          setAudioError(null);
          const track = currentTrackRef.current;
          if (track && playReportedRef.current !== track.id) {
            playReportedRef.current = track.id;
            reportEvent('play', track, audioRef.current?.currentTime ?? 0);
          }
          persist();
        }}
        onPause={() => {
          setPlaying(false);
          persist();
        }}
        onEnded={handleEnded}
        onError={() => {
          if (currentTrackRef.current) setAudioError('This track could not be played.');
        }}
      />
      {children}
    </PlayerContext.Provider>
  );
}

export function usePlayer(): PlayerValue {
  const context = useContext(PlayerContext);
  if (!context) throw new Error('usePlayer must be used inside PlayerProvider');
  return context;
}
