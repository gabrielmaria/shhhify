import { useEffect, useRef, useState } from 'preact/hooks';
import {
  AlertCircle,
  Check,
  CheckCircle2,
  CircleAlert,
  Copy,
  Fingerprint,
  HardDrive,
  KeyRound,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Trash2,
} from 'lucide-preact';
import { apiGet, apiSend, errorMessage } from '../api';
import { ErrorState, Skeleton } from '../components';
import { useResource } from '../hooks';
import type { SftpKeyInfo, SftpSettings, SftpTestInfo, SftpTestResponse } from '../types';

interface TestFeedback {
  ok: boolean;
  message: string;
  detail?: string;
}

function testDetail(info: SftpTestInfo): string {
  const parts = [
    `Music folder ${info.libraryPathResolved} (${info.libraryEntries} entries)`,
    'staging is writable',
  ];
  if (info.hostKeyNewlyPinned) {
    parts.push('SSH host key pinned on this first successful connection');
  }
  return parts.join(' · ');
}

function parsePort(value: string): number | null {
  if (!/^\d{1,5}$/.test(value.trim())) return null;
  const port = Number(value);
  return port >= 1 && port <= 65535 ? port : null;
}

export function SftpPanel() {
  const resource = useResource('sftp-settings', (signal) =>
    apiGet<SftpSettings>('/api/settings/sftp', signal),
  );

  const [host, setHost] = useState('');
  const [port, setPort] = useState('22');
  const [username, setUsername] = useState('');
  const [libraryPath, setLibraryPath] = useState('/Music');
  const [stagingPath, setStagingPath] = useState('/.music-incoming');
  const [hydrated, setHydrated] = useState(false);

  const [generatedKey, setGeneratedKey] = useState<SftpKeyInfo | null>(null);
  const [generating, setGenerating] = useState(false);
  const [confirmRegen, setConfirmRegen] = useState(false);
  const [keyMessage, setKeyMessage] = useState<string | null>(null);
  const [keyError, setKeyError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<number | null>(null);

  const [testing, setTesting] = useState(false);
  const [testFeedback, setTestFeedback] = useState<TestFeedback | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  const [confirmRemove, setConfirmRemove] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [removeError, setRemoveError] = useState<string | null>(null);

  useEffect(() => {
    if (!hydrated && resource.status === 'success' && resource.data) {
      const config = resource.data.config;
      if (config) {
        setHost(config.host);
        setPort(String(config.port));
        setUsername(config.username);
        setLibraryPath(config.libraryPath);
        setStagingPath(config.stagingPath);
      }
      setHydrated(true);
    }
  }, [hydrated, resource.status, resource.data]);

  useEffect(
    () => () => {
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
    },
    [],
  );

  const key = generatedKey ?? resource.data?.key ?? null;
  const savedConfig = resource.data?.config ?? null;

  const touched = () => {
    setSaved(false);
    setSaveError(null);
    setTestFeedback(null);
    setRemoveError(null);
  };

  async function handleGenerateKey() {
    if (generating) return;
    setGenerating(true);
    setKeyError(null);
    setKeyMessage(null);
    setConfirmRegen(false);
    setTestFeedback(null);
    setSaved(false);
    try {
      const created = await apiSend<SftpKeyInfo>('POST', '/api/settings/sftp/key');
      setGeneratedKey(created);
      setKeyMessage(
        'New publisher key generated. Install its public line on the server before testing.',
      );
      setCopied(false);
      resource.reload();
    } catch (error) {
      setKeyError(errorMessage(error));
    } finally {
      setGenerating(false);
    }
  }

  async function copyPublicKey() {
    if (!key) return;
    try {
      await navigator.clipboard.writeText(key.publicKey);
      setCopied(true);
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(false), 2200);
    } catch {
      setKeyError('Could not copy automatically. Select the public key and copy it manually.');
    }
  }

  function formPayload() {
    return {
      host: host.trim(),
      port: Number(port),
      username: username.trim(),
      libraryPath: libraryPath.trim(),
      stagingPath: stagingPath.trim(),
    };
  }

  async function handleTest() {
    if (testing || saving) return;
    setTestFeedback(null);
    setSaved(false);
    setSaveError(null);
    if (!host.trim() || !username.trim()) {
      setTestFeedback({ ok: false, message: 'Enter the SFTP host and username first.' });
      return;
    }
    if (parsePort(port) === null) {
      setTestFeedback({ ok: false, message: 'The SFTP port must be a number between 1 and 65535.' });
      return;
    }
    if (!libraryPath.trim().startsWith('/') || !stagingPath.trim().startsWith('/')) {
      setTestFeedback({
        ok: false,
        message: 'The music and staging folders must be absolute paths, such as /Music.',
      });
      return;
    }
    if (!key) {
      setTestFeedback({
        ok: false,
        message: 'Generate the publisher key first, then install it on the server.',
      });
      return;
    }
    setTesting(true);
    try {
      const response = await apiSend<SftpTestResponse>(
        'POST',
        '/api/settings/sftp/test',
        formPayload(),
      );
      if (response.ok && response.info) {
        setTestFeedback({
          ok: true,
          message: 'SFTP connection verified',
          detail: testDetail(response.info),
        });
        resource.reload();
      } else {
        setTestFeedback({
          ok: false,
          message: response.error?.message ?? 'The SFTP connection could not be verified.',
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
    if (!key) {
      setSaveError('Generate the publisher key first.');
      return;
    }
    if (parsePort(port) === null) {
      setSaveError('The SFTP port must be a number between 1 and 65535.');
      return;
    }
    setSaving(true);
    try {
      await apiSend<SftpSettings>('PUT', '/api/settings/sftp', formPayload());
      setSaved(true);
      setTestFeedback(null);
      setConfirmRemove(false);
      resource.reload();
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
      await apiSend('DELETE', '/api/settings/sftp');
      setConfirmRemove(false);
      setSaved(false);
      setTestFeedback(null);
      setGeneratedKey(null);
      setKeyMessage(null);
      resource.reload();
    } catch (error) {
      setRemoveError(errorMessage(error));
    } finally {
      setRemoving(false);
    }
  }

  const tagLabel = savedConfig ? 'Configured' : 'Not configured';

  return (
    <section class="panel settings-panel settings-panel--muted" aria-labelledby="sftp-settings-title">
      <header class="settings-panel__head">
        <div class="settings-panel__icon settings-panel__icon--soft" aria-hidden="true">
          <HardDrive size={21} strokeWidth={1.7} />
        </div>
        <div class="settings-panel__heading">
          <h2 id="sftp-settings-title">SFTP publishing</h2>
          <p>
            Move verified albums into the music directory Navidrome already scans. This login is
            separate from Navidrome and uses its own key.
          </p>
        </div>
        <span class={`tag ${savedConfig ? 'tag--keychain' : 'tag--quiet'}`}>{tagLabel}</span>
      </header>

      {resource.status === 'error' && !resource.data && resource.error ? (
        <ErrorState error={resource.error} onRetry={resource.reload} />
      ) : !hydrated ? (
        <div class="settings-skeleton" role="status" aria-live="polite">
          <Skeleton className="skeleton--line skeleton--line-short" />
          <Skeleton className="skeleton--input" />
          <div class="settings-skeleton__row">
            <Skeleton className="skeleton--input" />
            <Skeleton className="skeleton--input" />
          </div>
          <Skeleton className="skeleton--button" />
          <span class="sr-only">Loading SFTP settings</span>
        </div>
      ) : (
        <>
          <div class="publisher-key">
            <div class="publisher-key__head">
              <span class="publisher-key__icon" aria-hidden="true">
                <KeyRound size={17} strokeWidth={1.8} />
              </span>
              <div class="publisher-key__title">
                <strong>Publisher key</strong>
                <span>Ed25519 · private half stays in macOS Keychain</span>
              </div>
              {key ? (
                <span class="publisher-key__fpr" title={key.fingerprint}>
                  <Fingerprint size={14} strokeWidth={1.8} aria-hidden="true" />
                  <code>{key.fingerprint.replace(/^SHA256:/, '').slice(0, 16)}…</code>
                </span>
              ) : null}
            </div>

            {key ? (
              <>
                <div class="publisher-key__public">
                  <code aria-label="SFTP public key">{key.publicKey}</code>
                  <button class="copy-button" type="button" onClick={() => void copyPublicKey()}>
                    {copied ? (
                      <Check size={14} strokeWidth={2.1} aria-hidden="true" />
                    ) : (
                      <Copy size={14} strokeWidth={1.8} aria-hidden="true" />
                    )}
                    {copied ? 'Copied' : 'Copy'}
                  </button>
                </div>
                <p class="publisher-key__help">
                  Install this line once in the server account's <code>authorized_keys</code>. The
                  private key is never shown, never returned to this page and never written to the
                  database.
                </p>
                <div class="publisher-key__actions">
                  {!confirmRegen ? (
                    <button
                      class="text-button"
                      type="button"
                      onClick={() => {
                        setConfirmRegen(true);
                        setKeyError(null);
                        setKeyMessage(null);
                      }}
                    >
                      <RefreshCw size={14} strokeWidth={1.8} aria-hidden="true" />
                      Replace publisher key
                    </button>
                  ) : (
                    <div class="publisher-key__confirm" role="alertdialog" aria-label="Replace publisher key">
                      <p>
                        Replace the key? The server will reject Shhhhify until the new public line
                        is installed there.
                      </p>
                      <div class="confirm-remove__actions">
                        <button
                          class="btn btn--danger btn--small"
                          type="button"
                          onClick={() => void handleGenerateKey()}
                          disabled={generating}
                        >
                          {generating ? (
                            <Loader2 class="spin" size={15} aria-hidden="true" />
                          ) : (
                            <RefreshCw size={15} aria-hidden="true" />
                          )}
                          {generating ? 'Generating…' : 'Replace key'}
                        </button>
                        <button
                          class="btn btn--ghost btn--small"
                          type="button"
                          onClick={() => setConfirmRegen(false)}
                          disabled={generating}
                        >
                          Cancel
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </>
            ) : (
              <div class="publisher-key__empty">
                <p>
                  Generate a key dedicated to publishing. Its public half is what gets installed on
                  the server; its private half is stored in macOS Keychain.
                </p>
                <button
                  class="btn btn--ghost"
                  type="button"
                  onClick={() => void handleGenerateKey()}
                  disabled={generating}
                >
                  {generating ? (
                    <Loader2 class="spin" size={16} strokeWidth={1.9} aria-hidden="true" />
                  ) : (
                    <KeyRound size={16} strokeWidth={1.9} aria-hidden="true" />
                  )}
                  {generating ? 'Generating…' : 'Generate publisher key'}
                </button>
              </div>
            )}

            {keyMessage ? (
              <div class="form-feedback form-feedback--ok" role="status">
                <CheckCircle2 size={18} strokeWidth={1.9} aria-hidden="true" />
                <div>
                  <strong>Publisher key ready</strong>
                  <span>{keyMessage}</span>
                </div>
              </div>
            ) : null}
            {keyError ? (
              <div class="form-feedback form-feedback--error" role="alert">
                <AlertCircle size={18} strokeWidth={1.9} aria-hidden="true" />
                <div>
                  <strong>Key action failed</strong>
                  <span>{keyError}</span>
                </div>
              </div>
            ) : null}
          </div>

          <form class="connection-form" onSubmit={handleSave} noValidate>
            <div class="field-row field-row--host">
              <div class="field">
                <label for="sftp-host">Host</label>
                <input
                  id="sftp-host"
                  name="sftp-host"
                  type="text"
                  placeholder="your-server or 100.x.y.z"
                  value={host}
                  onInput={(event) => {
                    setHost((event.currentTarget as HTMLInputElement).value);
                    touched();
                  }}
                  autoComplete="off"
                  spellcheck={false}
                  disabled={saving}
                />
              </div>
              <div class="field">
                <label for="sftp-port">Port</label>
                <input
                  id="sftp-port"
                  name="sftp-port"
                  type="text"
                  inputMode="numeric"
                  placeholder="22"
                  value={port}
                  onInput={(event) => {
                    setPort((event.currentTarget as HTMLInputElement).value);
                    touched();
                  }}
                  autoComplete="off"
                  disabled={saving}
                />
              </div>
              <div class="field">
                <label for="sftp-username">Username</label>
                <input
                  id="sftp-username"
                  name="sftp-username"
                  type="text"
                  placeholder="navidrome-sftp"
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
            </div>

            <div class="field-row">
              <div class="field">
                <label for="sftp-library">Music folder</label>
                <input
                  id="sftp-library"
                  name="sftp-library"
                  type="text"
                  placeholder="/Music"
                  value={libraryPath}
                  onInput={(event) => {
                    setLibraryPath((event.currentTarget as HTMLInputElement).value);
                    touched();
                  }}
                  autoComplete="off"
                  spellcheck={false}
                  disabled={saving}
                />
                <p class="field__help">Inside the SFTP account's view, not the host's full path.</p>
              </div>
              <div class="field">
                <label for="sftp-staging">Staging folder</label>
                <input
                  id="sftp-staging"
                  name="sftp-staging"
                  type="text"
                  placeholder="/.music-incoming"
                  value={stagingPath}
                  onInput={(event) => {
                    setStagingPath((event.currentTarget as HTMLInputElement).value);
                    touched();
                  }}
                  autoComplete="off"
                  spellcheck={false}
                  disabled={saving}
                />
                <p class="field__help">Outside the music folder, so incomplete albums are never scanned.</p>
              </div>
            </div>

            {resource.data?.hostKeyFingerprint && savedConfig ? (
              <p class="host-key-note">
                <Fingerprint size={14} strokeWidth={1.8} aria-hidden="true" />
                Trusted host key <code>{resource.data.hostKeyFingerprint}</code>
              </p>
            ) : null}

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
                  <strong>SFTP connection not saved</strong>
                  <span>{saveError}</span>
                </div>
              </div>
            ) : null}

            {saved ? (
              <div class="form-feedback form-feedback--ok" role="status">
                <CheckCircle2 size={19} strokeWidth={1.9} aria-hidden="true" />
                <div>
                  <strong>SFTP connection saved</strong>
                  <span>Shhhhify will publish with this account once uploads are enabled.</span>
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
                  <HardDrive size={16} strokeWidth={1.9} aria-hidden="true" />
                )}
                {testing ? 'Testing…' : 'Test SFTP connection'}
              </button>
              <button class="btn btn--primary" type="submit" disabled={saving || testing}>
                {saving ? (
                  <Loader2 class="spin" size={16} strokeWidth={1.9} aria-hidden="true" />
                ) : (
                  <Check size={16} strokeWidth={2.1} aria-hidden="true" />
                )}
                {saving ? 'Saving…' : 'Save SFTP settings'}
              </button>
            </div>
          </form>

          <footer class="settings-panel__foot">
            <div class="keychain-note">
              <span class="keychain-note__icon" aria-hidden="true">
                <ShieldCheck size={17} strokeWidth={1.8} />
              </span>
              <p>
                <strong>Atomic by construction.</strong> Files are verified in staging first; only a
                complete album is moved into <code>/Music</code>. Existing albums stay read-only to
                the publishing account.
              </p>
            </div>

            {savedConfig ? (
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
                    Remove SFTP connection
                  </button>
                ) : (
                  <div class="confirm-remove" role="alertdialog" aria-label="Remove SFTP connection">
                    <p>
                      Remove the saved SFTP connection and trusted host key? The publisher key stays
                      in Keychain and the server is not changed.
                    </p>
                    <div class="confirm-remove__actions">
                      <button
                        class="btn btn--danger btn--small"
                        type="button"
                        onClick={() => void handleRemove()}
                        disabled={removing}
                      >
                        {removing ? (
                          <Loader2 class="spin" size={15} aria-hidden="true" />
                        ) : (
                          <Trash2 size={15} aria-hidden="true" />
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
        </>
      )}
    </section>
  );
}
