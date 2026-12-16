import { useEffect } from 'preact/hooks';
import {
  ListMusic,
  ListPlus,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
  X,
} from 'lucide-preact';
import { Artwork } from './components';
import { formatDuration } from './format';
import { usePlayer } from './player';

function QueueToast() {
  const player = usePlayer();
  const notice = player.queueNotice;
  const dismiss = player.dismissQueueNotice;

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => dismiss(), 3200);
    return () => window.clearTimeout(timer);
  }, [notice?.id, dismiss]);

  return (
    <div class="queue-toast-region" role="status" aria-live="polite">
      {notice ? (
        <div class="queue-toast" key={notice.id}>
          <span class="queue-toast__icon" aria-hidden="true">
            <ListPlus size={17} strokeWidth={1.9} />
          </span>
          <span class="queue-toast__copy">
            <strong>Added to queue</strong>
            <small title={notice.track.title}>{notice.track.title}</small>
          </span>
          <button
            type="button"
            class="queue-toast__action"
            onClick={() => {
              player.setQueueOpen(true);
              dismiss();
            }}
          >
            Open queue
          </button>
        </div>
      ) : null}
    </div>
  );
}

export function PlayerBar() {
  const player = usePlayer();
  const track = player.currentTrack;
  if (!track) {
    return (
      <div class="player-dock">
        <QueueToast />
      </div>
    );
  }

  const duration = Number.isFinite(player.duration) && player.duration > 0
    ? player.duration
    : track.duration ?? 0;
  const progress = Math.min(player.currentTime, duration || 0);
  const muted = player.volume === 0;

  return (
    <div class="player-dock">
      <QueueToast />
      {player.queueOpen ? (
        <aside class="queue-panel" aria-label="Playback queue">
          <header class="queue-panel__head">
            <div>
              <p class="eyebrow">Up next</p>
              <h2>{player.queue.length} in queue</h2>
            </div>
            <button
              class="icon-button"
              type="button"
              aria-label="Close queue"
              onClick={() => player.setQueueOpen(false)}
            >
              <X size={18} strokeWidth={1.9} aria-hidden="true" />
            </button>
          </header>
          <ol class="queue-panel__list">
            {player.queue.map((item, itemIndex) => (
              <li key={`${item.id}-${itemIndex}`}>
                <button
                  type="button"
                  class={`queue-item${itemIndex === player.index ? ' is-current' : ''}`}
                  onClick={() => player.playIndex(itemIndex)}
                  aria-current={itemIndex === player.index ? 'true' : undefined}
                >
                  <span class="queue-item__index" aria-hidden="true">
                    {itemIndex === player.index && player.playing ? (
                      <span class="playing-bars"><i /><i /><i /></span>
                    ) : (
                      String(itemIndex + 1).padStart(2, '0')
                    )}
                  </span>
                  <Artwork coverArt={item.coverArt} name={item.album ?? item.title} requestSize={96} alt="" />
                  <span class="queue-item__copy">
                    <strong>{item.title}</strong>
                    <small>{item.artist ?? 'Unknown artist'}</small>
                  </span>
                  <span class="queue-item__time">{formatDuration(item.duration)}</span>
                </button>
              </li>
            ))}
          </ol>
        </aside>
      ) : null}

      <section class="player-bar" aria-label="Player">
        <div class="player-bar__now">
          <Artwork
            coverArt={track.coverArt}
            name={track.album ?? track.title}
            requestSize={160}
            className="player-bar__art"
            alt={`${track.album ?? track.title} artwork`}
          />
          <div class="player-bar__meta">
            <strong title={track.title}>{track.title}</strong>
            <span title={track.artist ?? ''}>{track.artist ?? 'Unknown artist'}</span>
            {player.audioError ? <em role="alert">{player.audioError}</em> : null}
          </div>
        </div>

        <div class="player-bar__center">
          <div class="player-controls">
            <button
              type="button"
              class={`player-button player-button--small${player.shuffle ? ' is-active' : ''}`}
              aria-label="Shuffle"
              aria-pressed={player.shuffle}
              onClick={player.toggleShuffle}
            >
              <Shuffle size={17} strokeWidth={1.9} aria-hidden="true" />
            </button>
            <button
              type="button"
              class="player-button"
              aria-label="Previous track"
              onClick={player.previous}
            >
              <SkipBack size={20} strokeWidth={1.9} aria-hidden="true" />
            </button>
            <button
              type="button"
              class="player-button player-button--play"
              aria-label={player.playing ? 'Pause' : 'Play'}
              onClick={player.togglePlay}
            >
              {player.playing ? (
                <Pause size={20} strokeWidth={1.9} aria-hidden="true" />
              ) : (
                <Play size={20} strokeWidth={1.9} aria-hidden="true" />
              )}
            </button>
            <button type="button" class="player-button" aria-label="Next track" onClick={player.next}>
              <SkipForward size={20} strokeWidth={1.9} aria-hidden="true" />
            </button>
            <button
              type="button"
              class={`player-button player-button--small${player.repeat !== 'off' ? ' is-active' : ''}`}
              aria-label={`Repeat: ${player.repeat}`}
              aria-pressed={player.repeat !== 'off'}
              onClick={player.cycleRepeat}
            >
              {player.repeat === 'one' ? (
                <Repeat1 size={17} strokeWidth={1.9} aria-hidden="true" />
              ) : (
                <Repeat size={17} strokeWidth={1.9} aria-hidden="true" />
              )}
            </button>
          </div>
          <div class="player-seek">
            <span>{formatDuration(progress)}</span>
            <input
              type="range"
              min="0"
              max={duration || 1}
              step="0.1"
              value={Math.min(progress, duration || 1)}
              aria-label="Seek"
              disabled={!duration}
              onInput={(event) => player.seek(Number((event.currentTarget as HTMLInputElement).value))}
            />
            <span>{formatDuration(duration)}</span>
          </div>
        </div>

        <div class="player-bar__side">
          <button
            type="button"
            class="player-button player-button--small"
            aria-label={muted ? 'Unmute' : 'Mute'}
            onClick={() => player.setVolume(muted ? 0.6 : 0)}
          >
            {muted ? (
              <VolumeX size={18} strokeWidth={1.8} aria-hidden="true" />
            ) : (
              <Volume2 size={18} strokeWidth={1.8} aria-hidden="true" />
            )}
          </button>
          <input
            class="player-volume"
            type="range"
            min="0"
            max="1"
            step="0.01"
            value={player.volume}
            aria-label="Volume"
            onInput={(event) => player.setVolume(Number((event.currentTarget as HTMLInputElement).value))}
          />
          <button
            type="button"
            class={`icon-button${player.queueOpen ? ' is-active' : ''}`}
            aria-label="Playback queue"
            aria-pressed={player.queueOpen}
            onClick={() => player.setQueueOpen(!player.queueOpen)}
          >
            <ListMusic size={19} strokeWidth={1.8} aria-hidden="true" />
          </button>
        </div>
      </section>
    </div>
  );
}
