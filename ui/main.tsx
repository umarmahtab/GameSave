import React, { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './style.css';

type Game = { id: string; name: string; exe: string; saves: string };
type Save = { id: string; time: string; kind: string; label: string; count: number };
type View = { settings: { root: string | null; games: Game[] }; ready: boolean; running: string[]; issues: Record<string, string> };
type Modal =
  | { type: 'add' | 'checkpoint' }
  | { type: 'restore'; save: Save }
  | { type: 'delete'; folder: string }
  | { type: 'remove'; folder: string; game: Game };
type Bridge = { core: { invoke<T>(command: string, args?: object): Promise<T> }; event: {
  listen(event: string, action: () => void): Promise<() => void>;
} };
const bridge = (window as Window & { __TAURI__: Bridge }).__TAURI__;
const invoke = <T,>(command: string, args?: object) => bridge.core.invoke<T>(command, args);
const date = (time: string) => new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(time));
const kinds: Record<string, string> = { automatic: 'Automatic backup', before_restore: 'Before restore', manual: 'Manual backup', checkpoint: 'Named checkpoint' };

const icons = {
  refresh: 'M20 4v5h-5M4 20v-5h5M4.5 9a8 8 0 0 1 13.25-2.75L20 9M4 15l2.25 2.75A8 8 0 0 0 19.5 15',
  settings: 'M10 3h4l.5 2.6 1.7.9 2.6-.9 2 3.5-2 1.7v2.4l2 1.7-2 3.5-2.6-.9-1.7.9L14 21h-4l-.5-2.6-1.7-.9-2.6.9-2-3.5 2-1.7v-2.4l-2-1.7 2-3.5 2.6.9 1.7-.9z',
  enter: 'M9 4H4v5m11-5h5v5M4 15v5h5m11-5v5h-5',
  exit: 'M4 9h5V4m11 5h-5V4M9 20v-5H4m11 5v-5h5',
  minimize: 'M6 15h12',
  maximize: 'M6 6h12v12H6z',
  close: 'm6 6 12 12M18 6 6 18',
  link: 'M8 16 17 7M8 7h9v9',
};

function Icon({ name }: { name: keyof typeof icons }) {
  return <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round">
    {name === 'settings' && <circle cx="12" cy="12" r="3" />}
    <path d={icons[name]} />
  </svg>;
}

function Portal() {
  return <div className="portal-scene" aria-hidden="true">
    <div className="portal-grid" />
    <div className="portal-orbit" />
    <div className="portal-pedestal" />
    <div className="portal-crystal"><div /></div>
    <b className="pixel pixel-one" /><b className="pixel pixel-two" /><b className="pixel pixel-three" />
  </div>;
}

function App() {
  const [view, setView] = useState<View>();
  const [selected, setSelected] = useState('');
  const [timelines, setTimelines] = useState<Record<string, Save[]>>({});
  const [modal, setModal] = useState<Modal>();
  const [draft, setDraft] = useState({ name: '', exe: '', saves: '' });
  const [label, setLabel] = useState('');
  const [status, setStatus] = useState('');
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [checkpointsOnly, setCheckpointsOnly] = useState(false);
  const [page, setPage] = useState<'library' | 'settings'>('library');
  const [fullscreen, setFullscreen] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const operation = useRef(false);
  const selection = useRef(selected);
  selection.current = selected;
  const game = view?.settings.games.find(item => item.id === selected);
  const saves = timelines[selected] ?? [];
  const checkpoints = saves.filter(save => save.kind === 'checkpoint');
  const visibleSaves = checkpointsOnly ? checkpoints : saves;
  const running = !!view?.running.includes(selected);
  const location = view?.settings.root;
  const needsFolder = !view?.ready;
  const dialog = useRef<HTMLDialogElement>(null);
  const request = useRef(0);

  async function refresh() {
    const sequence = ++request.current;
    const state = await invoke<View>('view');
    if (sequence !== request.current) return;
    setView(state);
    const id = state.settings.games.some(game => game.id === selection.current)
      ? selection.current
      : state.settings.games[0]?.id ?? '';
    if (id !== selection.current) {
      selection.current = id;
      setSelected(id);
    }
    if (id && state.ready) {
      const entries = await invoke<Save[]>('timeline', { game: id });
      if (sequence === request.current) setTimelines(previous => ({ ...previous, [id]: entries }));
    }
  }

  useEffect(() => {
    const refreshQuietly = () => void refresh().catch(reason => setError(String(reason)));
    refreshQuietly();
    const listeners = bridge ? [
      bridge.event.listen('library-changed', refreshQuietly),
      bridge.event.listen('checkpoint', () => {
        if (operation.current) return;
        void invoke<View>('view').then(state => {
          const id = state.running.length === 1 ? state.running[0] : selection.current || state.settings.games[0]?.id;
          if (id) {
            setSelected(id);
            setPage('library');
            setLabel('');
            setError('');
            setModal({ type: 'checkpoint' });
          }
        }).catch(reason => setError(String(reason)));
      })
    ] : [];
    const timer = window.setInterval(refreshQuietly, 6000);
    return () => { window.clearInterval(timer); for (const listener of listeners) void listener.then(unlisten => unlisten()); };
  }, []);

  useEffect(() => { if (selected) void refresh().catch(reason => setError(String(reason))); }, [selected]);
  useEffect(() => {
    if (modal && !dialog.current?.open) dialog.current?.showModal();
    if (!modal && dialog.current?.open) dialog.current.close();
  }, [modal]);
  useEffect(() => {
    const keydown = (event: KeyboardEvent) => {
      if (event.repeat || (event.key !== 'F11' && (event.key !== 'Escape' || modal || !fullscreen))) return;
      event.preventDefault();
      void windowAction(event.key === 'F11' ? 'fullscreen' : 'exit-fullscreen');
    };
    window.addEventListener('keydown', keydown);
    return () => window.removeEventListener('keydown', keydown);
  }, [fullscreen, modal]);

  async function windowAction(action: string) {
    try { setFullscreen(await invoke<boolean>('window_action', { action })); }
    catch (reason) { setError(String(reason)); }
  }

  async function run(work: () => Promise<void>) {
    if (operation.current) return;
    operation.current = true;
    setBusy(true);
    setError('');
    setStatus('');
    try { await work(); await refresh(); }
    catch (reason) { setError(String(reason)); }
    finally { setBusy(false); operation.current = false; }
  }

  const chooseRoot = () => run(async () => {
    const folder = await invoke<string | null>('pick', { executable: false });
    if (folder) await invoke('set_root', { folder });
  });
  const refreshFolder = () => run(async () => {
    setRefreshing(true);
    try {
      await refresh();
      setStatus('Backup folder rechecked.');
    } finally { setRefreshing(false); }
  });
  const openAdd = () => {
    setDraft({ name: '', exe: '', saves: '' });
    setError('');
    setPage('library');
    setModal({ type: 'add' });
  };
  const pickExe = () => run(async () => {
    const exe = await invoke<string | null>('pick', { executable: true });
    if (!exe) return;
    const match = await invoke<[string, string] | null>('suggest', { exe });
    setDraft(previous => ({
      name: previous.name || match?.[0] || exe.split(/[\\/]/).at(-1)?.replace(/\.exe$/i, '') || '',
      exe, saves: previous.saves || match?.[1] || ''
    }));
  });
  const pickSaves = () => run(async () => {
    const saves = await invoke<string | null>('pick', { executable: false });
    if (saves) setDraft(previous => ({ ...previous, saves }));
  });
  const backUp = () => run(async () => {
    await invoke('capture', { game: selected, label: null });
    setStatus('Backup created and verified.');
  });
  const submit = () => run(async () => {
    if (!modal) return;
    if (modal.type === 'add') {
      const id = await invoke<string>('add', draft);
      selection.current = id;
      setSelected(id);
      setStatus('Game added. The first backup will run when the game is closed.');
    } else if (modal.type === 'checkpoint') {
      await invoke('capture', { game: selected, label });
      setStatus('Checkpoint created and verified.');
    } else if (modal.type === 'restore') {
      await invoke('restore', { game: selected, snapshot: modal.save.id });
      setStatus('Backup restored.');
    } else if (modal.type === 'remove') {
      try {
        const count = await invoke<number>('remove_game', { game: modal.game.id, folder: modal.folder });
        const remaining = view?.settings.games.filter(item => item.id !== modal.game.id) ?? [];
        if (selection.current === modal.game.id) {
          selection.current = remaining[0]?.id ?? '';
          setSelected(selection.current);
        }
        setTimelines(previous => {
          const next = { ...previous };
          delete next[modal.game.id];
          return next;
        });
        setCheckpointsOnly(false);
        setStatus(`Removed ${modal.game.name} and deleted ${count} ${count === 1 ? 'backup' : 'backups'}.`);
      } catch (reason) {
        await refresh().catch(() => {});
        throw reason;
      }
    } else {
      try {
        const count = await invoke<number>('delete_backups', { folder: modal.folder, confirmation: label });
        setTimelines({});
        setStatus(count ? `Deleted ${count} ${count === 1 ? 'backup' : 'backups'}.` : 'No backups found in this folder.');
      } catch (reason) {
        await refresh().catch(() => {});
        throw reason;
      }
    }
    setModal(undefined);
  });

  return <div className="shell">
    {!fullscreen && <div className="window-grip" aria-hidden="true" data-tauri-drag-region />}
    <div className="window-controls" aria-label="Window controls">
      <button aria-label={fullscreen ? 'Exit fullscreen' : 'Fullscreen'} title={fullscreen ? 'Exit fullscreen (Esc)' : 'Fullscreen (F11)'} onClick={() => void windowAction('fullscreen')}><Icon name={fullscreen ? 'exit' : 'enter'} /></button>
      {!fullscreen && <>
        <button aria-label="Minimize" title="Minimize" onClick={() => void windowAction('minimize')}><Icon name="minimize" /></button>
        <button aria-label="Maximize or restore window" title="Maximize or restore window" onClick={() => void windowAction('maximize')}><Icon name="maximize" /></button>
        <button className="hide-window" aria-label="Close to tray" title="Close to tray" onClick={() => void windowAction('hide')}><Icon name="close" /></button>
      </>}
    </div>
    <aside>
      <div className="brand" data-tauri-drag-region><img className="mark" src={new URL('./gm.svg', import.meta.url).href} alt="" />Game<span className="brand-accent">Save</span></div>
      <div className="heading"><h2>Game library</h2><span>{view?.settings.games.length ?? 0}</span></div>
      <nav aria-label="Tracked games">
        {view?.settings.games.map(item => <button key={item.id} title={item.name} className={item.id === selected && page === 'library' ? 'game active' : 'game'} aria-current={item.id === selected && page === 'library' ? 'true' : undefined} onClick={() => { setPage('library'); setSelected(item.id); setCheckpointsOnly(false); setStatus(''); setError(''); }}>
          <span className="initial" aria-hidden="true">{item.name.slice(0, 2).toUpperCase()}</span>
          <span>{item.name}</span>{view.running.includes(item.id) && <i title="Running" />}
        </button>)}
      </nav>
      <button className="add" disabled={busy || !view?.ready} onClick={openAdd}>＋ Add game</button>
      <div className="sidebar-footer">
        <button className="settings-nav" aria-current={page === 'settings' ? 'page' : undefined} onClick={() => { setPage(page === 'settings' ? 'library' : 'settings'); setError(''); setStatus(''); }}><Icon name="settings" />{page === 'settings' ? 'Back to library' : 'Settings'}</button>
        <div className="storage">
          <div className="storage-title"><i className={view?.ready ? 'on' : ''} />Backup folder<button className={refreshing ? 'refresh spinning' : 'refresh'} disabled={busy || !location} aria-label="Refresh backup folder" title="Refresh backup folder" onClick={refreshFolder}><Icon name="refresh" /></button></div>
          <button className="path" title={location ?? 'Choose backup folder'} onClick={chooseRoot} disabled={busy}>{location ?? 'Choose location'}</button>
        </div>
      </div>
    </aside>
    <main>
      {!modal && (error || status) && <p className={error ? 'notice issue' : 'notice'} role="status">{error || status}</p>}
      {location && !view?.ready && <p className="notice issue" role="status">Waiting for the backup drive or folder.</p>}
      {page === 'settings' ? <div className="settings-page">
        <h1>Settings</h1>
        <section className="settings-card">
          <h2>Backup storage</h2>
          <p className="settings-path">{location ?? 'Choose a backup folder to start.'}</p>
          <div className="actions">
            <button onClick={chooseRoot} disabled={busy}>Choose folder</button>
            <button onClick={refreshFolder} disabled={busy || !location}><Icon name="refresh" />Refresh</button>
            <button onClick={() => run(() => invoke('open_root'))} disabled={busy || !view?.ready}>Open folder</button>
          </div>
        </section>
        <section className="settings-card">
          <h2>Display</h2>
          <button className="settings-action" onClick={() => void windowAction('fullscreen')}><Icon name={fullscreen ? 'exit' : 'enter'} />{fullscreen ? 'Exit fullscreen' : 'Enter fullscreen'} <kbd>F11</kbd></button>
        </section>
        <section className="settings-card">
          <h2>About GameSave <small>1.0</small></h2>
          <p>Built by Umar Mahtab.</p>
          <div className="actions">
            <button disabled={busy} onClick={() => run(() => invoke('open_profile', { profile: 'github' }))}>GitHub <Icon name="link" /></button>
            <button disabled={busy} onClick={() => run(() => invoke('open_profile', { profile: 'linkedin' }))}>LinkedIn <Icon name="link" /></button>
          </div>
        </section>
        <section className="settings-card danger-zone">
          <h2>Delete all backups</h2>
          <p>Permanently remove GameSave backups and named checkpoints in the current backup folder. Your original game saves stay where they are.</p>
          <button className="danger settings-action" disabled={busy || !view?.ready || !location || !view.settings.games.length} onClick={() => {
            if (location) { setLabel(''); setError(''); setModal({ type: 'delete', folder: location }); }
          }}>Delete all backups</button>
        </section>
      </div> : game ? <>
        <header className="hero">
          <Portal />
          <div className="hero-copy">
            <span className="game-status"><i className={running || saves.length ? 'on' : ''} />{running ? 'In game' : saves.length ? 'Backed up' : 'First backup pending'}</span>
            <h1>{game.name}</h1>
            {saves[0] && <p>Last verified {date(saves[0].time)}</p>}
            <div className="actions">
              <button className="primary" disabled={busy || !view.ready} onClick={backUp}>Back up now</button>
              <button disabled={busy || !view.ready} onClick={() => { setLabel(''); setError(''); setModal({ type: 'checkpoint' }); }}>Create checkpoint</button>
            </div>
          </div>
        </header>
        {view.issues[selected] && <p className="notice issue">{view.issues[selected]}</p>}
        <section aria-label="Backup timeline">
          <div className="timeline-head">
            <h2>Timeline</h2>
            <div className="timeline-actions">
              <button className="folder" disabled={busy} onClick={() => run(() => invoke('open_game_folder', { game: game.id, original: true }))}>Original saves ↗</button>
              <button className="folder" disabled={busy || !view.ready} onClick={() => run(() => invoke('open_game_folder', { game: game.id, original: false }))}>Game backups ↗</button>
              <button className="folder remove-game" disabled={busy || !view.ready || !location} title={view.ready ? 'Stop tracking this game and delete its backups' : 'Reconnect the backup folder to remove this game'} onClick={() => {
                if (location) { setError(''); setModal({ type: 'remove', folder: location, game }); }
              }}>Remove game</button>
            </div>
          </div>
          <div className="filters" role="group" aria-label="Filter timeline">
            <button aria-pressed={!checkpointsOnly} onClick={() => setCheckpointsOnly(false)}>All backups <span>{saves.length}</span></button>
            <button aria-pressed={checkpointsOnly} onClick={() => setCheckpointsOnly(true)}>Checkpoints <span>{checkpoints.length}</span></button>
          </div>
          {visibleSaves.length === 0 && <p className="empty-timeline">{checkpointsOnly ? 'Create a named checkpoint to see it here.' : 'Verified backups will appear here.'}</p>}
          <ol>{visibleSaves.map(save => <li key={save.id}>
            <span className={'timeline-icon ' + (save.kind === 'checkpoint' ? 'pin' : '')} aria-hidden="true">{save.kind === 'checkpoint' ? '◆' : '✓'}</span>
            <div className="row-copy"><strong>{save.label || kinds[save.kind]}</strong><span>{date(save.time)} · {save.count} {save.count === 1 ? 'file' : 'files'}</span></div>
            <button disabled={busy || running || !view.ready} onClick={() => { setError(''); setModal({ type: 'restore', save }); }}>Restore</button>
          </li>)}</ol>
        </section>
      </> : <div className="hero empty">
        <div className="empty-art"><Portal /></div>
        <h1>{view ? needsFolder ? 'Choose a backup folder' : 'Add your first game' : 'Opening your library…'}</h1>
        <p>{needsFolder ? 'Pick where GameSave should keep your verified save copies.' : 'Select a game and its save folder to start keeping a local history.'}</p>
        {view && <button className="primary" disabled={busy} onClick={needsFolder ? chooseRoot : openAdd}>{needsFolder ? 'Choose backup folder' : 'Add game'}</button>}
      </div>}
    </main>
    <dialog ref={dialog} onCancel={event => { event.preventDefault(); if (!busy) setModal(undefined); }}>
      {modal && <form onSubmit={event => { event.preventDefault(); void submit(); }}>
        <h2>{modal.type === 'add' ? 'Add game' : modal.type === 'checkpoint' ? 'Create checkpoint' : modal.type === 'delete' ? 'Delete all backups?' : modal.type === 'remove' ? 'Remove game?' : 'Restore backup'}</h2>
        {modal.type === 'add' ? <>
          <label>Game executable<div className="picker"><input value={draft.exe} readOnly placeholder="Choose the game’s .exe" /><button type="button" disabled={busy} onClick={pickExe}>Browse</button></div></label>
          <label>Game name<input value={draft.name} onChange={event => setDraft({ ...draft, name: event.target.value })} maxLength={100} required /></label>
          <label>Original save folder<div className="picker"><input value={draft.saves} readOnly placeholder="Choose this game's own save folder" /><button type="button" disabled={busy} onClick={pickSaves}>Browse</button></div></label>
          <p className="settings-path">GameSave creates a separate folder for this game's copies in your backup library.</p>
        </> : modal.type === 'checkpoint' ? <label>Checkpoint name<input autoFocus value={label} onChange={event => setLabel(event.target.value)} placeholder="Before installing mods" maxLength={100} required /></label> : modal.type === 'remove' ? <>
          <p>GameSave will stop tracking <strong>{modal.game.name}</strong> and permanently delete its backups and checkpoints from the folder below. Your original game saves stay in place.</p>
          <p className="settings-path">{modal.folder}</p>
        </> : modal.type === 'delete' ? <>
          <p>This permanently deletes backups for your tracked games from the folder below. GameSave keeps your originals and resumes automatic backups when games close.</p>
          <p className="settings-path">{modal.folder}</p>
          <label>Type DELETE to confirm<input autoFocus autoComplete="off" value={label} onChange={event => setLabel(event.target.value)} /></label>
        </> :
          <p>Restore {game?.name} to the backup from {date(modal.save.time)}? GameSave will first preserve your current save files if the save folder exists.</p>}
        {error && <p className="notice issue" role="alert">{error}</p>}
        <footer><button type="button" autoFocus={modal.type === 'remove'} disabled={busy} onClick={() => { setError(''); setModal(undefined); }}>Cancel</button>
          <button className={modal.type === 'delete' || modal.type === 'remove' ? 'danger' : 'primary'} disabled={busy || (modal.type === 'add' && (!draft.exe || !draft.saves || !draft.name.trim())) || (modal.type === 'checkpoint' && !label.trim()) || (modal.type === 'delete' && label !== 'DELETE')}>{busy ? 'Working…' : modal.type === 'add' ? 'Track game' : modal.type === 'checkpoint' ? 'Save checkpoint' : modal.type === 'delete' ? 'Delete backups' : modal.type === 'remove' ? 'Remove and delete backups' : 'Restore'}</button>
        </footer>
      </form>}
    </dialog>
  </div>;
}

document.addEventListener('contextmenu', event => {
  const target = event.target;
  if (target instanceof Element && target.closest('input, textarea, [contenteditable="true"]')) return;
  event.preventDefault();
});

createRoot(document.getElementById('root')!).render(<App />);

