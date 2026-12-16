import { useEffect, useState } from 'preact/hooks';
import {
  CheckCircle2,
  CircleAlert,
  KeyRound,
  Loader2,
  RefreshCw,
  Trash2,
  Wifi,
} from 'lucide-preact';
import { apiGet, apiSend, errorMessage } from '../api';
import type { PhotoProviderTestResponse, SpotifyPhotoSettings } from '../types';

interface Feedback {
  ok: boolean;
  message: string;
}

export function ArtistPhotoAccess() {
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadNonce, setReloadNonce] = useState(0);
  const [configured, setConfigured] = useState(false);
  const [replacing, setReplacing] = useState(false);
  const [clientId, setClientId] = useState('');
  const [clientSecret, setClientSecret] = useState('');
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const busy = saving || testing || removing;

  useEffect(() => {
    const controller = new AbortController();
    setLoading(true);
    setLoadError(null);
    apiGet<SpotifyPhotoSettings>('/api/settings/artist-photos/spotify', controller.signal)
      .then((data) => {
        if (controller.signal.aborted) return;
        setConfigured(data.configured);
        setReplacing(false);
      })
      .catch((error: unknown) => {
        if (controller.signal.aborted) return;
        setLoadError(errorMessage(error));
      })
      .finally(() => {
        if (!controller.signal.aborted) setLoading(false);
      });
    return () => controller.abort();
  }, [reloadNonce]);

  async function runTest() {
    setTesting(true);
    setFeedback(null);
    try {
      const result = await apiSend<PhotoProviderTestResponse>(
        'POST',
        '/api/settings/artist-photos/spotify/test',
      );
      setFeedback({
        ok: result.ok,
        message:
          result.message ??
          (result.ok
            ? 'Spotify accepted these credentials.'
            : 'Spotify did not accept these credentials.'),
      });
    } catch (error) {
      setFeedback({ ok: false, message: errorMessage(error) });
    } finally {
      setTesting(false);
    }
  }

  async function handleSave(event: Event) {
    event.preventDefault();
    if (busy) return;
    setFormError(null);
    setFeedback(null);
    if (!clientId.trim() || !clientSecret.trim()) {
      setFormError('Enter both the Spotify Client ID and Client Secret.');
      return;
    }
    setSaving(true);
    try {
      const saved = await apiSend<SpotifyPhotoSettings>(
        'PUT',
        '/api/settings/artist-photos/spotify',
        { clientId: clientId.trim(), clientSecret },
      );
      setConfigured(saved.configured);
      setReplacing(false);
      setClientId('');
      setClientSecret('');
    } catch (error) {
      setFormError(errorMessage(error));
      setSaving(false);
      return;
    }
    setSaving(false);
    await runTest();
  }

  async function handleRemove() {
    if (busy) return;
    setRemoving(true);
    setFormError(null);
    setFeedback(null);
    try {
      const result = await apiSend<SpotifyPhotoSettings>(
        'DELETE',
        '/api/settings/artist-photos/spotify',
      );
      setConfigured(result.configured);
      setReplacing(false);
      setConfirmRemove(false);
      setClientId('');
      setClientSecret('');
      setFeedback({ ok: true, message: 'Spotify credentials removed.' });
    } catch (error) {
      setFormError(errorMessage(error));
    } finally {
      setRemoving(false);
    }
  }

  return (
    <div class="photo-access">
      <div class="photo-access__head">
        <div>
          <span class="photo-access__eyebrow">
            <KeyRound size={12} strokeWidth={1.9} aria-hidden="true" />
            Optional source
          </span>
          <strong>Spotify photos</strong>
          <p>
            Use the same artist photos as Spotify. Create a free app in the Spotify Developer
            Dashboard and paste its Client ID and Client Secret. Only the artist name is sent to
            Spotify.
          </p>
        </div>
        <span class={`photo-access__status${configured ? ' is-on' : ''}`}>
          {loading ? 'Checking…' : configured ? 'Connected' : 'Not connected'}
        </span>
      </div>

      {loadError ? (
        <div class="form-feedback form-feedback--error" role="alert">
          <CircleAlert size={19} strokeWidth={1.9} aria-hidden="true" />
          <div>
            <strong>Could not read Spotify settings</strong>
            <span>{loadError}</span>
          </div>
          <button
            class="btn btn--ghost btn--small"
            type="button"
            onClick={() => setReloadNonce((value) => value + 1)}
          >
            <RefreshCw size={14} strokeWidth={1.9} aria-hidden="true" />
            Retry
          </button>
        </div>
      ) : loading ? (
        <div class="photo-access__loading" role="status">
          <Loader2 class="spin" size={16} strokeWidth={1.9} aria-hidden="true" />
          Checking Spotify connection…
        </div>
      ) : (
        <>
          {configured && !replacing ? (
            <div class="photo-access__connected">
              <p>
                <CheckCircle2 size={16} strokeWidth={1.9} aria-hidden="true" />
                Credentials saved in Keychain. Spotify is tried before Deezer and Wikipedia.
              </p>
              <div class="photo-access__actions">
                <button
                  class="btn btn--ghost btn--small"
                  type="button"
                  onClick={() => void runTest()}
                  disabled={busy}
                >
                  {testing ? (
                    <Loader2 class="spin" size={15} strokeWidth={1.9} aria-hidden="true" />
                  ) : (
                    <Wifi size={15} strokeWidth={1.9} aria-hidden="true" />
                  )}
                  {testing ? 'Testing…' : 'Test connection'}
                </button>
                <button
                  class="btn btn--ghost btn--small"
                  type="button"
                  onClick={() => {
                    setReplacing(true);
                    setFeedback(null);
                    setFormError(null);
                  }}
                  disabled={busy}
                >
                  Replace credentials
                </button>
                <button
                  class="text-button text-button--danger"
                  type="button"
                  onClick={() => {
                    setConfirmRemove(true);
                    setFeedback(null);
                  }}
                  disabled={busy}
                >
                  <Trash2 size={15} strokeWidth={1.8} aria-hidden="true" />
                  Remove
                </button>
              </div>
              {confirmRemove ? (
                <div class="confirm-remove" role="alertdialog" aria-label="Remove Spotify credentials">
                  <p>
                    Remove the Spotify Client ID and Client Secret from Keychain? Artist photos
                    fall back to Deezer and Wikipedia.
                  </p>
                  <div class="confirm-remove__actions">
                    <button
                      class="btn btn--danger btn--small"
                      type="button"
                      onClick={() => void handleRemove()}
                      disabled={busy}
                    >
                      {removing ? (
                        <Loader2 class="spin" size={15} strokeWidth={1.9} aria-hidden="true" />
                      ) : (
                        <Trash2 size={15} strokeWidth={1.9} aria-hidden="true" />
                      )}
                      {removing ? 'Removing…' : 'Remove'}
                    </button>
                    <button
                      class="btn btn--ghost btn--small"
                      type="button"
                      onClick={() => setConfirmRemove(false)}
                      disabled={removing}
                    >
                      Cancel
                    </button>
                  </div>
                </div>
              ) : null}
            </div>
          ) : (
            <form class="connection-form photo-access__form" onSubmit={handleSave} noValidate>
              <div class="field-row">
                <div class="field">
                  <label for="spotify-client-id">Client ID</label>
                  <input
                    id="spotify-client-id"
                    name="spotify-client-id"
                    type="text"
                    placeholder="Spotify app Client ID"
                    value={clientId}
                    onInput={(event) => {
                      setClientId((event.currentTarget as HTMLInputElement).value);
                      setFormError(null);
                    }}
                    autoComplete="off"
                    spellcheck={false}
                    disabled={busy}
                  />
                </div>
                <div class="field">
                  <label for="spotify-client-secret">Client Secret</label>
                  <input
                    id="spotify-client-secret"
                    name="spotify-client-secret"
                    type="password"
                    placeholder="Spotify app Client Secret"
                    value={clientSecret}
                    onInput={(event) => {
                      setClientSecret((event.currentTarget as HTMLInputElement).value);
                      setFormError(null);
                    }}
                    autoComplete="off"
                    disabled={busy}
                  />
                </div>
              </div>
              <p class="field__help photo-access__help">
                Stored in macOS Keychain. Neither value is written to the database or shown again
                after saving.
              </p>
              {formError ? (
                <div class="form-feedback form-feedback--error" role="alert">
                  <CircleAlert size={19} strokeWidth={1.9} aria-hidden="true" />
                  <div>
                    <strong>Spotify not saved</strong>
                    <span>{formError}</span>
                  </div>
                </div>
              ) : null}
              <div class="form-actions">
                {configured && replacing ? (
                  <button
                    class="btn btn--ghost"
                    type="button"
                    onClick={() => {
                      setReplacing(false);
                      setClientId('');
                      setClientSecret('');
                      setFormError(null);
                    }}
                    disabled={busy}
                  >
                    Cancel
                  </button>
                ) : null}
                <button class="btn btn--primary" type="submit" disabled={busy}>
                  {saving || testing ? (
                    <Loader2 class="spin" size={16} strokeWidth={2} aria-hidden="true" />
                  ) : (
                    <KeyRound size={16} strokeWidth={1.9} aria-hidden="true" />
                  )}
                  {saving ? 'Saving…' : testing ? 'Testing…' : 'Save & test'}
                </button>
              </div>
            </form>
          )}

          {feedback ? (
            <div
              class={`form-feedback${feedback.ok ? ' form-feedback--ok' : ' form-feedback--error'}`}
              role={feedback.ok ? 'status' : 'alert'}
            >
              {feedback.ok ? (
                <CheckCircle2 size={19} strokeWidth={1.9} aria-hidden="true" />
              ) : (
                <CircleAlert size={19} strokeWidth={1.9} aria-hidden="true" />
              )}
              <div>
                <strong>{feedback.message}</strong>
                {!feedback.ok ? (
                  <span>Check the Client ID and Client Secret, or replace them above.</span>
                ) : null}
              </div>
            </div>
          ) : null}

          {formError && (configured || !loading) && !loadError && configured && !replacing ? (
            <p class="inline-error" role="alert">
              <CircleAlert size={15} strokeWidth={1.9} aria-hidden="true" />
              {formError}
            </p>
          ) : null}
        </>
      )}
    </div>
  );
}
