import { useEffect, useState } from 'preact/hooks';
import {
  AlertCircle,
  Check,
  CheckCircle2,
  CircleAlert,
  Image as ImageIcon,
  KeyRound,
  Loader2,
  LockKeyhole,
  Server,
  Trash2,
  Wifi,
  WifiOff,
} from 'lucide-preact';
import { apiGet, apiSend, errorMessage } from '../api';
import { ErrorState, Skeleton } from '../components';
import { useConnection } from '../connection';
import { usePageTitle, useResource } from '../hooks';
import { Link } from '../router';
import type { NavidromeSettings, Preferences, ServerInfo, TestResponse } from '../types';
import { ArtistPhotoAccess } from './ArtistPhotoAccess';
import { SftpPanel } from './SftpPanel';

interface TestFeedback {
  ok: boolean;
  message: string;
  detail?: string;
}

function serverDetail(server: ServerInfo): string {
  const parts: string[] = [];
  if (server.apiVersion) parts.push(`Subsonic API ${server.apiVersion}`);
  if (server.openSubsonic) parts.push('OpenSubsonic');
  if (server.kind) parts.push(server.kind);
  return parts.join(' · ');
}

export function SettingsPage() {
  usePageTitle('Connections');
  const connection = useConnection();
  const settings = useResource('navidrome-settings', (signal) =>
    apiGet<NavidromeSettings>('/api/settings/navidrome', signal),
  );
  const preferences = useResource('preferences', (signal) =>
    apiGet<Preferences>('/api/settings/preferences', signal),
  );

  const [externalArtistImages, setExternalArtistImages] = useState(true);
  const [savingPreference, setSavingPreference] = useState(false);
  const [preferenceError, setPreferenceError] = useState<string | null>(null);

  const [baseUrl, setBaseUrl] = useState('');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [hydrated, setHydrated] = useState(false);

  const [testing, setTesting] = useState(false);
  const [testFeedback, setTestFeedback] = useState<TestFeedback | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  const [confirmRemove, setConfirmRemove] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [removeError, setRemoveError] = useState<string | null>(null);

  useEffect(() => {
    if (!hydrated && settings.status === 'success' && settings.data) {
      setBaseUrl(settings.data.baseUrl ?? '');
      setUsername(settings.data.username ?? '');
      setHydrated(true);
    }
  }, [hydrated, settings.status, settings.data]);

  useEffect(() => {
    if (preferences.status === 'success' && preferences.data) {
      setExternalArtistImages(preferences.data.externalArtistImages);
    }
  }, [preferences.status, preferences.data]);

  async function handleExternalImages(enabled: boolean) {
    if (savingPreference) return;
    setSavingPreference(true);
    setPreferenceError(null);
    try {
      const saved = await apiSend<Preferences>('PUT', '/api/settings/preferences', {
        externalArtistImages: enabled,
      });
      setExternalArtistImages(saved.externalArtistImages);
      preferences.reload();
    } catch (error) {
      setPreferenceError(errorMessage(error));
    } finally {
      setSavingPreference(false);
    }
  }

  const passwordIsSaved = Boolean(settings.data?.passwordConfigured);

  const touched = () => {
    setSaved(false);
    setSaveError(null);
    setTestFeedback(null);
    setRemoveError(null);
  };

  async function handleTest() {
    if (testing || saving) return;
    setTestFeedback(null);
    setSaved(false);
    if (!baseUrl.trim() || !username.trim()) {
      setTestFeedback({ ok: false, message: 'Enter the server address and username first.' });
      return;
    }
    if (!password && !passwordIsSaved) {
      setTestFeedback({ ok: false, message: 'Enter the Navidrome password to test the connection.' });
      return;
    }
    setTesting(true);
    try {
      const response = await apiSend<TestResponse>('POST', '/api/settings/navidrome/test', {
        baseUrl: baseUrl.trim(),
        username: username.trim(),
        ...(password ? { password } : {}),
      });
      if (response.ok && response.server) {
        setTestFeedback({
          ok: true,
          message: response.server.serverVersion
            ? `Connected to Navidrome ${response.server.serverVersion}`
            : 'Connected to Navidrome',
          detail: serverDetail(response.server),
        });
      } else {
        setTestFeedback({
          ok: false,
          message: response.error?.message ?? 'Navidrome did not accept this connection.',
        });
      }
    } catch (error) {
      setTestFeedback({ ok: false, message: errorMessage(error) });
    } finally {
      setTesting(false);
    }
  }

  async function handleSave(event: Event) {
    event.preventDefault();
    if (saving || testing) return;
    setSaveError(null);
    setSaved(false);
    if (!password && !passwordIsSaved) {
      setSaveError('Enter the Navidrome password before saving.');
      return;
    }
    setSaving(true);
    try {
      await apiSend<NavidromeSettings>('PUT', '/api/settings/navidrome', {
        baseUrl: baseUrl.trim(),
        username: username.trim(),
        ...(password ? { password } : {}),
      });
      setPassword('');
      setSaved(true);
      setTestFeedback(null);
      setHydrated(true);
      await connection.refresh();
      settings.reload();
    } catch (error) {
      setSaveError(errorMessage(error));
    } finally {
      setSaving(false);
    }
  }

  async function handleRemove() {
    if (removing) return;
    setRemoving(true);
    setRemoveError(null);
    try {
      await apiSend('DELETE', '/api/settings/navidrome');
      setBaseUrl('');
      setUsername('');
      setPassword('');
      setConfirmRemove(false);
      setSaved(false);
      setTestFeedback(null);
      setHydrated(true);
      await connection.refresh();
      settings.reload();
    } catch (error) {
      setRemoveError(errorMessage(error));
    } finally {
      setRemoving(false);
    }
  }

  return (
    <div class="page page--settings">
      <header class="page-intro">
        <div class="page-intro__copy">
          <p class="eyebrow">Preferences</p>
          <h1>Connections</h1>
          <p class="page-intro__note">
            Navidrome is the only library source. Its login and any future publishing credentials
            stay separate, and every secret lives in macOS Keychain.
          </p>
        </div>
        <div class="page-intro__aside">
          <div class={`connection-summary connection-summary--${summaryTone(connection.status, connection.serviceError)}`}>
            <span class="connection-summary__icon" aria-hidden="true">
              {connection.status?.connected ? (
                <Wifi size={19} strokeWidth={1.8} />
              ) : (
                <WifiOff size={19} strokeWidth={1.8} />
              )}
            </span>
            <span>
              <small>Navidrome</small>
              <strong>{summaryLabel(connection.status, connection.serviceError)}</strong>
            </span>
          </div>
        </div>
      </header>

      <div class="settings-grid">
        <section class="panel settings-panel" aria-labelledby="navidrome-settings-title">
          <header class="settings-panel__head">
            <div class="settings-panel__icon" aria-hidden="true">
              <Server size={21} strokeWidth={1.7} />
            </div>
            <div class="settings-panel__heading">
              <h2 id="navidrome-settings-title">Navidrome server</h2>
              <p>Read your artists, albums, playlists, artwork and streams directly from Navidrome.</p>
            </div>
            <span class="tag tag--keychain">
              <KeyRound size={13} strokeWidth={1.8} aria-hidden="true" />
              Keychain
            </span>
          </header>

          {settings.status === 'error' && !settings.data && settings.error ? (
            <ErrorState error={settings.error} onRetry={settings.reload} />
          ) : !hydrated ? (
            <div class="settings-skeleton" role="status" aria-live="polite">
              <Skeleton className="skeleton--line skeleton--line-short" />
              <Skeleton className="skeleton--input" />
              <div class="settings-skeleton__row">
                <Skeleton className="skeleton--input" />
                <Skeleton className="skeleton--input" />
              </div>
              <Skeleton className="skeleton--button" />
              <span class="sr-only">Loading connection settings</span>
            </div>
          ) : (
            <form class="connection-form" onSubmit={handleSave} noValidate>
              <div class="field">
                <label for="navidrome-url">Server address</label>
                <input
                  id="navidrome-url"
                  name="navidrome-url"
                  type="url"
                  inputMode="url"
                  placeholder="http://your-server:4533"
                  value={baseUrl}
                  onInput={(event) => {
                    setBaseUrl((event.currentTarget as HTMLInputElement).value);
                    touched();
                  }}
                  autoComplete="off"
                  spellcheck={false}
                  aria-describedby="navidrome-url-help"
                  disabled={saving}
                />
                <p class="field__help" id="navidrome-url-help">
                  Use the address of your Navidrome server on Tailscale. No credentials in the URL.
                </p>
              </div>

              <div class="field-row">
                <div class="field">
                  <label for="navidrome-username">Username</label>
                  <input
                    id="navidrome-username"
                    name="navidrome-username"
                    type="text"
                    placeholder="your Navidrome user"
                    value={username}
                    onInput={(event) => {
                      setUsername((event.currentTarget as HTMLInputElement).value);
                      touched();
                    }}
                    autoComplete="off"
                    spellcheck={false}
                    disabled={saving}
                  />
                </div>

                <div class="field">
                  <label for="navidrome-password">Password</label>
                  <input
                    id="navidrome-password"
                    name="navidrome-password"
                    type="password"
                    placeholder={passwordIsSaved ? 'Saved — leave blank to keep' : 'Navidrome password'}
                    value={password}
                    onInput={(event) => {
                      setPassword((event.currentTarget as HTMLInputElement).value);
                      touched();
                    }}
                    autoComplete="off"
                    disabled={saving}
                    aria-describedby="navidrome-password-help"
                  />
                  <p class="field__help" id="navidrome-password-help">
                    {passwordIsSaved
                      ? 'A password is saved. Type a new one only to replace it.'
                      : 'Stored in macOS Keychain, never in the database or this page.'}
                  </p>
                </div>
              </div>

              {testFeedback ? (
                <div
                  class={`form-feedback${testFeedback.ok ? ' form-feedback--ok' : ' form-feedback--error'}`}
                  role={testFeedback.ok ? 'status' : 'alert'}
                >
                  {testFeedback.ok ? (
                    <CheckCircle2 size={19} strokeWidth={1.9} aria-hidden="true" />
                  ) : (
                    <AlertCircle size={19} strokeWidth={1.9} aria-hidden="true" />
                  )}
                  <div>
                    <strong>{testFeedback.message}</strong>
                    {testFeedback.detail ? <span>{testFeedback.detail}</span> : null}
                  </div>
                </div>
              ) : null}

              {saveError ? (
                <div class="form-feedback form-feedback--error" role="alert">
                  <AlertCircle size={19} strokeWidth={1.9} aria-hidden="true" />
                  <div>
                    <strong>Connection not saved</strong>
                    <span>{saveError}</span>
                  </div>
                </div>
              ) : null}

              {saved ? (
                <div class="form-feedback form-feedback--ok" role="status">
                  <CheckCircle2 size={19} strokeWidth={1.9} aria-hidden="true" />
                  <div>
                    <strong>Connection saved</strong>
                    <span>
                      Your library is ready. <Link href="/">Open the home view</Link>
                    </span>
                  </div>
                </div>
              ) : null}

              <div class="form-actions">
                <button
                  class="btn btn--ghost"
                  type="button"
                  onClick={() => void handleTest()}
                  disabled={testing || saving}
                >
                  {testing ? (
                    <Loader2 class="spin" size={16} strokeWidth={1.9} aria-hidden="true" />
                  ) : (
                    <Wifi size={16} strokeWidth={1.9} aria-hidden="true" />
                  )}
                  {testing ? 'Testing…' : 'Test connection'}
                </button>
                <button class="btn btn--primary" type="submit" disabled={saving || testing}>
                  {saving ? (
                    <Loader2 class="spin" size={16} strokeWidth={1.9} aria-hidden="true" />
                  ) : (
                    <Check size={16} strokeWidth={2.1} aria-hidden="true" />
                  )}
                  {saving ? 'Saving…' : 'Save connection'}
                </button>
              </div>
            </form>
          )}

          <footer class="settings-panel__foot">
            <div class="keychain-note">
              <span class="keychain-note__icon" aria-hidden="true">
                <LockKeyhole size={17} strokeWidth={1.8} />
              </span>
              <p>
                <strong>Kept out of reach.</strong> The backend reads the password from macOS
                Keychain, hashes it into a salted token for each Navidrome request, and never sends
                it back to this page.
              </p>
            </div>

            {settings.data?.username ? (
              <div class="danger-zone">
                {!confirmRemove ? (
                  <button
                    class="text-button text-button--danger"
                    type="button"
                    onClick={() => {
                      setConfirmRemove(true);
                      setRemoveError(null);
                    }}
                  >
                    <Trash2 size={15} strokeWidth={1.8} aria-hidden="true" />
                    Remove saved connection
                  </button>
                ) : (
                  <div class="confirm-remove" role="alertdialog" aria-label="Remove saved connection">
                    <p>
                      Remove this connection and its Keychain password? Your Navidrome library and
                      music are not touched.
                    </p>
                    <div class="confirm-remove__actions">
                      <button
                        class="btn btn--danger btn--small"
                        type="button"
                        onClick={() => void handleRemove()}
                        disabled={removing}
                      >
                        {removing ? <Loader2 class="spin" size={15} aria-hidden="true" /> : <Trash2 size={15} aria-hidden="true" />}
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
                )}
                {removeError ? (
                  <p class="inline-error" role="alert">
                    <CircleAlert size={15} strokeWidth={1.9} aria-hidden="true" />
                    {removeError}
                  </p>
                ) : null}
              </div>
            ) : null}
          </footer>
        </section>

        <section class="panel settings-panel preferences-panel" aria-labelledby="artist-images-title">
          <header class="settings-panel__head">
            <div class="settings-panel__icon" aria-hidden="true">
              <ImageIcon size={21} strokeWidth={1.7} />
            </div>
            <div class="settings-panel__heading">
              <h2 id="artist-images-title">Artist photos</h2>
              <p>Portraits for the artists in your library.</p>
            </div>
          </header>
          <div class="preference-row">
            <div class="preference-row__copy">
              <strong>Find portraits online</strong>
              <p>
                Searches enabled artist directories first, then falls back to Navidrome artwork,
                an album cover, or a generated initials avatar. You can also choose a specific
                photo on any artist page.
              </p>
            </div>
            <button
              type="button"
              class={`switch${externalArtistImages ? ' is-on' : ''}`}
              role="switch"
              aria-checked={externalArtistImages}
              aria-label="Find artist portraits online"
              disabled={savingPreference || preferences.status === 'loading'}
              onClick={() => void handleExternalImages(!externalArtistImages)}
            >
              <span aria-hidden="true" />
            </button>
          </div>
          {preferenceError ? (
            <p class="inline-error" role="alert">
              <CircleAlert size={15} strokeWidth={1.9} aria-hidden="true" />
              {preferenceError}
            </p>
          ) : null}
          <p class="preference-row__note">
            Only the artist name is sent to enabled public directories (Spotify when connected,
            plus Deezer and Wikipedia). Images are cached on this Mac, and turning this off keeps
            automatic lookups inside Navidrome.
          </p>
          <ArtistPhotoAccess />
        </section>

        <SftpPanel />
      </div>

      <aside class="security-strip" aria-label="Security model">
        <div>
          <span class="security-strip__icon" aria-hidden="true">
            <KeyRound size={17} strokeWidth={1.8} />
          </span>
          <p>
            <strong>Two credentials, two jobs.</strong>{' '}
            Navidrome login for the library; SFTP key for publishing. Neither is shared with the
            other, and neither lives in Git.
          </p>
        </div>
      </aside>
    </div>
  );
}

function summaryTone(
  status: ReturnType<typeof useConnection>['status'],
  serviceError: string | null,
): 'ok' | 'warn' | 'idle' | 'bad' {
  if (serviceError) return 'bad';
  if (status?.connected) return 'ok';
  if (status?.configured) return 'warn';
  return 'idle';
}

function summaryLabel(
  status: ReturnType<typeof useConnection>['status'],
  serviceError: string | null,
): string {
  if (serviceError) return 'Local service offline';
  if (status?.connected) {
    return status.server?.serverVersion ? `Connected · ${status.server.serverVersion}` : 'Connected';
  }
  if (status?.configured) return 'Saved, not reachable';
  return 'Not connected';
}
